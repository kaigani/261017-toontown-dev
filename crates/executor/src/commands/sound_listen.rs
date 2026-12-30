//! What an agent reads instead of listening (07 §15.1, §15.3; design note 2 §5): `sound.waveform.get` and
//! `sound.silence.list`. Placements, elements and the scene are read through the one renderer at 48 kHz (design note
//! 1 §5: playback, scrubbing and these reads share it); the scene's mix is read before the limiter, so a clip shows as
//! a peak above 0 dBFS (SI-286). An asset is read from its decoded source by time buckets. The numbers come from the
//! decoded samples, never from the peaks cache, so an answer does not depend on whether the cache exists.

use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_audio::envelope::EnvPoint;
use tt_audio::mixer::{MIX_RATE, Mix, Voice, render_raw};
use tt_audio::silence::{self, Stats, WINDOW_SECONDS};
use tt_audio::source::Source;
use tt_model::entities::element::ElementType;
use tt_model::id::Id;
use tt_registry::{CommandError, command};

use super::sound_asset::{loaded_now, loaded_or_start};
use super::sound_model::{self as sm, Placements, find_placement, fps, sound_element, span_of};
use super::timing::{err, internal};
use crate::cx::Cx;

/// Most records one answer holds (design note 2 §5).
pub(crate) const MAX_RECORDS: usize = 100_000;
/// Mix samples rendered at a time.
const BLOCK: usize = 48_000;
/// `silent` below this RMS level (the default threshold of `sound.silence.list`).
const SILENT_DB: f64 = -40.0;

/// What a read covers.
enum Target {
    /// Placements (one, an element's, or a scene's audible ones), rendered at 48 kHz; the default frame range.
    Mix(Mix, u32, u32),
    /// An asset's decoded source.
    Asset(Arc<dyn Source>),
}

/// A placement as a voice, with its decoded source; `None` when the source is not ready (`wait: false`) or missing.
fn voice(cx: &mut Cx, p: &Value, wait: bool) -> Result<Option<Voice>, CommandError> {
    let asset = sm::asset_of(p);
    let loaded = if wait { Some(loaded_now(cx, &asset)?) } else { loaded_or_start(cx, &asset) };
    let Some(loaded) = loaded else { return Ok(None) };
    let s = span_of(p);
    let envelope = p
        .get("envelope")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|e| EnvPoint {
            time: e.get("time").and_then(Value::as_f64).unwrap_or(0.0),
            left: e.get("left").and_then(Value::as_f64).unwrap_or(1.0),
            right: e.get("right").and_then(Value::as_f64).unwrap_or(1.0),
        })
        .collect();
    Ok(Some(Voice {
        start_frame: s.start,
        stop_frame: s.stop,
        in_point: s.in_point,
        out_point: s.out_point,
        loops: s.loops,
        volume: p.get("volume").and_then(Value::as_f64).unwrap_or(0.0),
        envelope,
        source: loaded.source,
    }))
}

/// The voices of placements; `None` when one is not ready (`wait: false`). A missing asset's placement is left out of
/// an element or scene read (with the warning `sound.assetMissing`) and refuses a placement read.
fn voices(cx: &mut Cx, list: &[Value], wait: bool, single: bool) -> Result<Option<Vec<Voice>>, CommandError> {
    let mut out = Vec::new();
    let mut missing = Vec::new();
    for p in list {
        match voice(cx, p, wait) {
            Ok(Some(v)) => out.push(v),
            Ok(None) => return Ok(None),
            Err(e) if !single && e.code == "sound.assetMissing" => missing.push(sm::asset_of(p)),
            Err(e) => return Err(e),
        }
    }
    if !missing.is_empty() {
        missing.sort();
        missing.dedup();
        cx.warn("sound.assetMissing", "placements of missing sounds are silent in this read", missing);
    }
    Ok(Some(out))
}

/// The sound elements of a scene that are heard (D11: hidden ones, not shown in the scene, and disabled ones, switched
/// off in the Exposure Sheet, are muted; locked are heard), in column order.
fn audible(cx: &Cx, scene: &Id) -> Result<Vec<Id>, CommandError> {
    let doc = cx.document()?;
    let sc = doc.scene(scene).ok_or_else(|| internal("the scene does not exist"))?;
    Ok(sc
        .column_order()
        .iter()
        .filter(|e| {
            doc.element(e).is_some_and(|x| {
                *x.element_type() == ElementType::Sound
                    && *x.visible_in_scene()
                    && *x.visible_in_xsheet() != Some(false)
            })
        })
        .cloned()
        .collect())
}

/// The frames a list of placements covers.
fn extent(list: &[Value]) -> (u32, u32) {
    let first = list.iter().map(|p| span_of(p).start).min().unwrap_or(1);
    let last = list.iter().map(|p| span_of(p).stop).max().unwrap_or(1);
    (first, last.max(first))
}

/// One read's target parameters.
struct Which<'a> {
    placement: Option<&'a str>,
    element: Option<&'a str>,
    scene: Option<&'a str>,
    asset: Option<&'a str>,
}

/// Resolves the target; `None` when a source is not ready (`wait: false`).
fn target(cx: &mut Cx, w: &Which<'_>, wait: bool) -> Result<Option<Target>, CommandError> {
    let given = [w.placement, w.element, w.scene, w.asset].iter().filter(|x| x.is_some()).count();
    if given > 1 {
        return Err(err(
            tt_registry::codes::ARG_INVALID,
            "give one of placementId, elementId, sceneId and assetId",
            json!({ "pointer": "" }),
        ));
    }
    let rate = fps(cx.document()?);
    if let Some(r) = w.asset {
        let id = cx.resolve_as(r, tt_model::types::ObjectType::Asset)?;
        let loaded = if wait { Some(loaded_now(cx, &id)?) } else { loaded_or_start(cx, &id) };
        return Ok(loaded.map(|l| Target::Asset(l.source)));
    }
    let (list, single) = if let Some(r) = w.placement {
        let (element, id) = find_placement(cx, r, "/placementId")?;
        let ps = Placements::read(cx, &element)?;
        let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(r, "/placementId"))?;
        (vec![ps.list[i].clone()], true)
    } else if let Some(r) = w.element {
        let e = sound_element(cx, r, "/elementId")?;
        (Placements::read(cx, &e)?.list, false)
    } else {
        let scene = super::timing::scene_id(cx, w.scene)?;
        let mut all = Vec::new();
        for e in audible(cx, &scene)? {
            all.extend(Placements::read(cx, &e)?.list);
        }
        let doc = cx.document()?;
        let len = doc.scene(&scene).map_or(1, |s| doc.scene_length(s));
        let Some(vs) = voices(cx, &all, wait, false)? else { return Ok(None) };
        let last = u32::try_from(len).unwrap_or(u32::MAX).max(1);
        return Ok(Some(Target::Mix(Mix { fps: rate, voices: vs }, 1, last)));
    };
    let (first, last) = extent(&list);
    let Some(vs) = voices(cx, &list, wait, single)? else { return Ok(None) };
    Ok(Some(Target::Mix(Mix { fps: rate, voices: vs }, first, last)))
}

/// The mix samples of scene frame `f` (1-based).
fn frame_samples(f: u32, fps: f64) -> (u64, u64) {
    let r = f64::from(MIX_RATE);
    ((f64::from(f - 1) / fps * r).floor() as u64, (f64::from(f) / fps * r).floor() as u64)
}

/// Blocks rendered or read between two looks at the call's budget and its caller's cancellation (G-31).
const CHECK_EVERY: u64 = 64;

/// Statistics of consecutive sample ranges of a mix, rendered in blocks: `(mix, left, right)` per range.
///
/// # Errors
/// `command.timeout` when the call's budget passes or its caller cancels it (it runs off the document thread).
fn mix_stats(mix: &Mix, ranges: &[(u64, u64)]) -> Result<Vec<(Stats, Stats, Stats)>, CommandError> {
    let mut out = Vec::with_capacity(ranges.len());
    let (Some(first), Some(last)) = (ranges.first(), ranges.last()) else { return Ok(out) };
    let (from, to) = (first.0, last.1);
    let mut buf = vec![0.0_f32; 2 * BLOCK];
    let mut at = from;
    let mut current = (Stats::default(), Stats::default(), Stats::default());
    let mut r = 0;
    let mut blocks = 0_u64;
    while at < to && r < ranges.len() {
        blocks += 1;
        if blocks.is_multiple_of(CHECK_EVERY) {
            super::render::observe_cancel()?;
        }
        let n = usize::try_from((to - at).min(BLOCK as u64)).unwrap_or(BLOCK);
        let block = &mut buf[..2 * n];
        render_raw(mix, at, block);
        for (i, [l, rr]) in block.as_chunks::<2>().0.iter().enumerate() {
            let s = at + i as u64;
            while r < ranges.len() && s >= ranges[r].1 {
                out.push(std::mem::take(&mut current));
                r += 1;
            }
            if r >= ranges.len() {
                break;
            }
            if s >= ranges[r].0 {
                current.0.add((l + rr) * 0.5);
                current.1.add(*l);
                current.2.add(*rr);
            }
        }
        at += n as u64;
    }
    while out.len() < ranges.len() {
        out.push(std::mem::take(&mut current));
    }
    Ok(out)
}

/// Source frames read at once (a bucket of an hour is read in pieces, never whole).
const READ_FRAMES: u64 = 65_536;

/// Statistics of source frame ranges of a decoded sound.
///
/// # Errors
/// As [`mix_stats`].
fn source_stats(src: &dyn Source, ranges: &[(u64, u64)]) -> Result<Vec<(Stats, Stats, Stats)>, CommandError> {
    let c = usize::from(src.channels().max(1));
    let mut buf = Vec::new();
    let mut reads = 0_u64;
    let mut out = Vec::with_capacity(ranges.len());
    for &(a, b) in ranges {
        let mut st = (Stats::default(), Stats::default(), Stats::default());
        let mut at = a;
        while at < b {
            reads += 1;
            if reads.is_multiple_of(CHECK_EVERY) {
                super::render::observe_cancel()?;
            }
            let n = usize::try_from((b - at).min(READ_FRAMES)).unwrap_or(0);
            buf.resize(n * c, 0.0);
            src.read(i64::try_from(at).unwrap_or(i64::MAX), &mut buf);
            for frame in buf.chunks_exact(c) {
                let (l, r) = (frame[0], *frame.get(1).unwrap_or(&frame[0]));
                st.0.add(if c == 2 { (l + r) * 0.5 } else { l });
                st.1.add(l);
                st.2.add(r);
            }
            at += n as u64;
        }
        out.push(st);
    }
    Ok(out)
}

/// One record's level members.
fn levels(s: &Stats) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    m.insert("min".into(), json!(s.min));
    m.insert("max".into(), json!(s.max));
    m.insert("rms".into(), json!(s.rms()));
    m.insert("peakDb".into(), json!(s.peak_db()));
    m.insert("rmsDb".into(), json!(s.rms_db()));
    m.insert("silent".into(), json!(s.rms_db() < SILENT_DB));
    m
}

// ----- sound.waveform.get --------------------------------------------------------------------------------------------------

/// `channels` of `sound.waveform.get`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Channels {
    /// One record of both channels together.
    #[default]
    Mix,
    /// `left` and `right` records.
    Separate,
}

fn one() -> i64 {
    1
}

fn bucket_default() -> f64 {
    0.04
}

fn yes() -> bool {
    true
}

/// `sound.waveform.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct WaveformParams {
    /// One placement.
    #[serde(default)]
    placement_id: Option<String>,
    /// One sound element's placements.
    #[serde(default)]
    element_id: Option<String>,
    /// A scene's mix (before the limiter; default when no target is given: the current scene).
    #[serde(default)]
    scene_id: Option<String>,
    /// An asset, by time bucket.
    #[serde(default)]
    asset_id: Option<String>,
    /// First frame (default: the target's first).
    #[serde(default)]
    start_frame: Option<i64>,
    /// Last frame (default: the target's last).
    #[serde(default)]
    end_frame: Option<i64>,
    /// Records per frame (1-32).
    #[serde(default = "one")]
    #[schemars(range(min = 1, max = 32))]
    buckets_per_frame: i64,
    /// Seconds per record of an asset.
    #[serde(default = "bucket_default")]
    bucket_seconds: f64,
    /// Both channels together or each.
    #[serde(default)]
    channels: Channels,
    /// Wait for a sound being decoded (`false`: `{status: "pending"}`).
    #[serde(default = "yes")]
    wait: bool,
}

/// A frame parameter.
fn frame_param(v: i64, pointer: &str) -> Result<u32, CommandError> {
    u32::try_from(v)
        .ok()
        .filter(|f| *f >= 1)
        .ok_or_else(|| sm::out_of_range(pointer, format!("frame {v} is below 1"), json!({ "minimum": 1 })))
}

/// Too many records: the largest range that fits.
fn too_many(records: usize, per: usize, first: u32) -> CommandError {
    let frames = (MAX_RECORDS / per.max(1)).max(1);
    sm::out_of_range(
        "/endFrame",
        format!("{records} records are more than {MAX_RECORDS}; ask for at most {frames} frames at a time"),
        json!({ "maximumRecords": MAX_RECORDS, "startFrame": first, "endFrame": u64::from(first) + frames as u64 - 1 }),
    )
}

#[command(
    id = "sound.waveform.get",
    kind = query,
    label = "Sound waveform numbers",
    scopes = [read],
    needs_project,
    example(title = "Per-frame peak and RMS of the line", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1"}"#),
    example(title = "The scene's mix, to check for clipping", params = r#"{"sceneId": "scene:\"Intro\"", "channels": "separate"}"#),
    agent_only = "07 §15.3: the agent's substitute for listening; a person sees the waveforms in the Timeline and the sound element editor",
)]
pub(crate) fn sound_waveform_get(cx: &mut Cx, p: WaveformParams) -> Result<Value, CommandError> {
    // Design note 2 §5, G-31: the numbers are computed off the document thread, on a copy of the session, within the
    // call's budget (C81A-R1S-07).
    cx.read_off(move |cx| waveform(cx, &p))
}

fn waveform(cx: &mut Cx, p: &WaveformParams) -> Result<Value, CommandError> {
    let per = usize::try_from(p.buckets_per_frame).ok().filter(|n| (1..=32).contains(n)).ok_or_else(|| {
        sm::out_of_range("/bucketsPerFrame", "bucketsPerFrame lies in 1-32", json!({ "minimum": 1, "maximum": 32 }))
    })?;
    let which = Which {
        placement: p.placement_id.as_deref(),
        element: p.element_id.as_deref(),
        scene: p.scene_id.as_deref(),
        asset: p.asset_id.as_deref(),
    };
    let rate = fps(cx.document()?);
    let Some(target) = target(cx, &which, p.wait)? else { return Ok(json!({ "status": "pending" })) };
    let separate = p.channels == Channels::Separate;
    let record = |stats: &(Stats, Stats, Stats), mut head: serde_json::Map<String, Value>| {
        if separate {
            head.insert("left".into(), Value::Object(levels(&stats.1)));
            head.insert("right".into(), Value::Object(levels(&stats.2)));
            head.insert("silent".into(), json!(stats.1.rms_db() < SILENT_DB && stats.2.rms_db() < SILENT_DB));
        } else {
            head.extend(levels(&stats.0));
        }
        Value::Object(head)
    };
    match target {
        Target::Asset(src) => {
            if !(p.bucket_seconds.is_finite() && p.bucket_seconds >= 0.001) {
                return Err(sm::out_of_range(
                    "/bucketSeconds",
                    "bucketSeconds is at least 0.001",
                    json!({ "minimum": 0.001 }),
                ));
            }
            let sr = f64::from(src.rate());
            let total = src.frames();
            let buckets = ((total as f64 / sr) / p.bucket_seconds).ceil().max(1.0) as u64;
            let first = p.start_frame.map(|v| frame_param(v, "/startFrame")).transpose()?.unwrap_or(1);
            let last = p.end_frame.map(|v| frame_param(v, "/endFrame")).transpose()?.map_or(buckets, u64::from);
            let count = usize::try_from(last.saturating_sub(u64::from(first)) + 1).unwrap_or(usize::MAX);
            if last >= u64::from(first) && count > MAX_RECORDS {
                return Err(too_many(count, 1, first));
            }
            let ranges: Vec<(u64, u64)> = (u64::from(first)..=last)
                .map(|b| {
                    let a = ((b - 1) as f64 * p.bucket_seconds * sr).floor() as u64;
                    let z = (b as f64 * p.bucket_seconds * sr).floor() as u64;
                    (a.min(total), z.min(total))
                })
                .collect();
            let stats = source_stats(src.as_ref(), &ranges)?;
            let frames: Vec<Value> = (u64::from(first)..=last)
                .zip(&stats)
                .map(|(b, st)| {
                    let mut head = serde_json::Map::new();
                    head.insert("frame".into(), json!(b));
                    head.insert("time".into(), json!((b - 1) as f64 * p.bucket_seconds));
                    record(st, head)
                })
                .collect();
            Ok(json!({ "fps": rate, "startFrame": first, "endFrame": last, "bucketSeconds": p.bucket_seconds,
                       "bucketsPerFrame": 1, "channels": if separate { "separate" } else { "mix" }, "frames": frames }))
        }
        Target::Mix(mix, a, b) => {
            let first = p.start_frame.map(|v| frame_param(v, "/startFrame")).transpose()?.unwrap_or(a);
            let last = p.end_frame.map(|v| frame_param(v, "/endFrame")).transpose()?.unwrap_or(b);
            if last < first {
                return Err(sm::out_of_range(
                    "/endFrame",
                    "endFrame is before startFrame",
                    json!({ "minimum": first }),
                ));
            }
            let count = usize::try_from(last - first + 1).unwrap_or(usize::MAX).saturating_mul(per);
            if count > MAX_RECORDS {
                return Err(too_many(count, per, first));
            }
            let mut ranges = Vec::with_capacity(count);
            let mut keys = Vec::with_capacity(count);
            for f in first..=last {
                let (s0, s1) = frame_samples(f, rate);
                let len = s1 - s0;
                for k in 0..per as u64 {
                    ranges.push((s0 + len * k / per as u64, s0 + len * (k + 1) / per as u64));
                    keys.push((f, k));
                }
            }
            let stats = mix_stats(&mix, &ranges)?;
            let frames: Vec<Value> = keys
                .iter()
                .zip(&stats)
                .map(|((f, k), st)| {
                    let mut head = serde_json::Map::new();
                    head.insert("frame".into(), json!(f));
                    if per > 1 {
                        head.insert("bucket".into(), json!(k));
                    }
                    record(st, head)
                })
                .collect();
            let warnings = cx.peek_warnings();
            let mut out = json!({ "fps": rate, "startFrame": first, "endFrame": last, "bucketsPerFrame": per,
                                  "channels": if separate { "separate" } else { "mix" }, "frames": frames });
            if !warnings.is_empty()
                && let Some(m) = out.as_object_mut()
            {
                m.insert("warnings".into(), json!(warnings));
            }
            Ok(out)
        }
    }
}

// ----- sound.silence.list --------------------------------------------------------------------------------------------------

fn minus_forty() -> f64 {
    -40.0
}

fn hundred() -> i64 {
    100
}

/// `sound.silence.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SilenceParams {
    /// One placement.
    #[serde(default)]
    placement_id: Option<String>,
    /// One sound element's placements.
    #[serde(default)]
    element_id: Option<String>,
    /// An asset (source time).
    #[serde(default)]
    asset_id: Option<String>,
    /// Silence below this RMS level (dBFS).
    #[serde(default = "minus_forty")]
    threshold_db: f64,
    /// The shortest silence (milliseconds, 0-60,000).
    #[serde(default = "hundred")]
    #[schemars(range(min = 0, max = 60_000))]
    min_silence_ms: i64,
}

/// `{silences, speech}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SilenceResult {
    silences: Vec<Value>,
    speech: Vec<Value>,
}

#[command(
    id = "sound.silence.list",
    kind = query,
    label = "Silence and speech",
    scopes = [read],
    needs_project,
    example(title = "Pauses in the line", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1"}"#),
    agent_only = "07 §15.3: an agent finds pauses and speech by number; a person sees them in the waveforms",
)]
pub(crate) fn sound_silence_list(cx: &mut Cx, p: SilenceParams) -> Result<SilenceResult, CommandError> {
    // As `sound.waveform.get`: off the document thread (C81A-R1S-07).
    cx.read_off(move |cx| silences(cx, &p))
}

fn silences(cx: &mut Cx, p: &SilenceParams) -> Result<SilenceResult, CommandError> {
    if !(p.threshold_db.is_finite() && (-120.0..=0.0).contains(&p.threshold_db)) {
        return Err(sm::out_of_range(
            "/thresholdDb",
            "thresholdDb lies in -120-0",
            json!({ "minimum": -120, "maximum": 0 }),
        ));
    }
    let min_ms = u32::try_from(p.min_silence_ms).ok().filter(|m| *m <= 60_000).ok_or_else(|| {
        sm::out_of_range("/minSilenceMs", "minSilenceMs lies in 0-60000", json!({ "minimum": 0, "maximum": 60_000 }))
    })?;
    if p.placement_id.is_none() && p.element_id.is_none() && p.asset_id.is_none() {
        return Err(err(
            tt_registry::codes::ARG_INVALID,
            "give one of placementId, elementId and assetId",
            json!({ "pointer": "" }),
        ));
    }
    let which = Which {
        placement: p.placement_id.as_deref(),
        element: p.element_id.as_deref(),
        scene: None,
        asset: p.asset_id.as_deref(),
    };
    let rate = fps(cx.document()?);
    let target = target(cx, &which, true)?.ok_or_else(|| internal("a waited read was not ready"))?;
    // The 10 ms windows, their levels, and the time the first begins at.
    let (levels, t0, t_end): (Vec<f64>, f64, f64) = match &target {
        Target::Asset(src) => {
            let sr = f64::from(src.rate());
            let total = src.frames();
            let w = (sr * WINDOW_SECONDS).max(1.0);
            let n = (total as f64 / w).ceil() as u64;
            let ranges: Vec<(u64, u64)> =
                (0..n).map(|i| (((i as f64) * w) as u64, ((((i + 1) as f64) * w) as u64).min(total))).collect();
            let st = source_stats(src.as_ref(), &ranges)?;
            (st.iter().map(|s| s.0.rms_db()).collect(), 0.0, total as f64 / sr)
        }
        Target::Mix(mix, a, b) => {
            // From the first frame's start to the end of the sound (the last stop frame's end, or the played end).
            let start = f64::from(a - 1) / rate;
            let end = mix
                .voices
                .iter()
                .map(|v| {
                    let begin = f64::from(v.start_frame - 1) / rate;
                    (begin + (v.out_point - v.in_point) * f64::from(v.loops)).min(f64::from(v.stop_frame) / rate)
                })
                .fold(None, |m: Option<f64>, e| Some(m.map_or(e, |m| m.max(e))))
                .unwrap_or(f64::from(*b) / rate)
                .max(start);
            let r = f64::from(MIX_RATE);
            let (s0, s1) = ((start * r).floor() as u64, (end * r).ceil() as u64);
            let w = (r * WINDOW_SECONDS) as u64;
            let ranges: Vec<(u64, u64)> =
                (s0..s1).step_by(usize::try_from(w).unwrap_or(480)).map(|a| (a, (a + w).min(s1))).collect();
            let st = mix_stats(mix, &ranges)?;
            (st.iter().map(|s| s.0.rms_db()).collect(), start, end)
        }
    };
    let min_windows = (f64::from(min_ms) / 1000.0 / WINDOW_SECONDS).ceil() as usize;
    let quiet = silence::silences(&levels, p.threshold_db, min_windows);
    let spoken = silence::speech(levels.len(), &quiet);
    let range = |r: &std::ops::Range<usize>| {
        let a = t0 + r.start as f64 * WINDOW_SECONDS;
        let b = (t0 + r.end as f64 * WINDOW_SECONDS).min(t_end);
        // Frames count from 1 at the read's time 0 (scene time, or source time for an asset).
        let fa = (a * rate + 1e-9).floor() as u64 + 1;
        let fb = ((b * rate - 1e-9).ceil() as u64).max(fa);
        json!({ "startFrame": fa, "endFrame": fb, "startTime": a, "endTime": b })
    };
    Ok(SilenceResult { silences: quiet.iter().map(range).collect(), speech: spoken.iter().map(range).collect() })
}
