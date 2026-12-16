//! Motion recording (05 §14; M6 C6.2a, design note 7; rulings F-34, F-64, F-65): `anim.record.options.get` / `.set`
//! (the options per user with the view settings, F-64) and `anim.record.run`, 05 §14.4 exactly: the samples resampled at
//! the capture rate, the values per recorded frame (translate, rotate with the angle unwrapped, scale by the pivot
//! distance ratio), the smoothing window, the recorded channel's keys from the start frame replaced by one key per
//! frame (motion keyframes with straight segments, 1-D keys with the `linear` easing; F-65), the node's range extended
//! (and snap last keyframe), the exposures auto-extended, the current frame at the last recorded frame; one undo step and
//! `anim.record.completed`. [`recorded`] (steps 1-3) is the one resampling the Record tool's dots read too (F-34).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_model::Id;
use tt_registry::{CommandError, command};

use super::anim_common::{
    ChannelEdit, data_of, emit_changed, eval_error, evaluator, frame_of, key_frame, node_id, transformable, unsupported,
};
use super::timing::{Budget, Changes, as_u32, err};
use crate::cx::Cx;
use crate::drawing::RecordOptions;

// ----- the options ------------------------------------------------------------------------------------------------------

#[command(
    id = "anim.record.options.get",
    kind = query,
    label = "Motion-recording options",
    scopes = [read],
    example(title = "The motion recording options", params = r#"{}"#),
    gui = "Motion recording options panel (05 §14.1-§14.2; window M6 C6.2b)",
)]
pub(crate) fn anim_record_options_get(cx: &mut Cx, _: super::common::NoParams) -> Result<RecordOptions, CommandError> {
    Ok(cx.ui().drawing().recording)
}

/// `anim.record.options.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct OptionsParams {
    /// Frames per second of real time = the scene's frame rate × this (0.1-10).
    #[serde(default)]
    capture_speed: Option<f64>,
    /// Smoothing of the recorded values (0-100).
    #[serde(default)]
    smoothness: Option<i64>,
    /// Extend the animated drawings' exposures over the recorded frames.
    #[serde(default)]
    auto_extend_exposure: Option<bool>,
}

/// `{options}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct OptionsResult {
    options: RecordOptions,
}

/// Options with the given values checked against 05 §14.2's ranges and put over `base`.
fn merged(
    base: RecordOptions,
    capture_speed: Option<f64>,
    smoothness: Option<i64>,
    auto_extend: Option<bool>,
) -> Result<RecordOptions, CommandError> {
    let mut o = base;
    if let Some(c) = capture_speed {
        let (lo, hi) = RecordOptions::CAPTURE_SPEED;
        if !(c.is_finite() && (lo..=hi).contains(&c)) {
            return Err(err(
                "arg.invalid",
                format!("capture speed {c} is outside {lo}-{hi}"),
                json!({ "pointer": "/captureSpeed", "allowed": { "minimum": lo, "maximum": hi } }),
            ));
        }
        o.capture_speed = c;
    }
    if let Some(s) = smoothness {
        let (lo, hi) = RecordOptions::SMOOTHNESS;
        o.smoothness = u32::try_from(s).ok().filter(|v| (lo..=hi).contains(v)).ok_or_else(|| {
            err(
                "arg.invalid",
                format!("smoothness {s} is outside {lo}-{hi}"),
                json!({ "pointer": "/smoothness", "allowed": { "minimum": lo, "maximum": hi } }),
            )
        })?;
    }
    if let Some(a) = auto_extend {
        o.auto_extend_exposure = a;
    }
    Ok(o)
}

#[command(
    id = "anim.record.options.set",
    kind = ui,
    label = "Motion-recording options (persisted user settings)",
    scopes = [ui],
    example(title = "Record at double speed with light smoothing", params = r#"{"captureSpeed": 2, "smoothness": 20}"#),
    gui = "Motion recording options panel (05 §14.2; window M6 C6.2b)",
)]
pub(crate) fn anim_record_options_set(cx: &mut Cx, p: OptionsParams) -> Result<OptionsResult, CommandError> {
    let before = cx.ui().drawing().recording;
    let o = merged(before, p.capture_speed, p.smoothness, p.auto_extend_exposure)?;
    cx.ui_mut().drawing_mut().recording = o;
    // A preference of this area changed (A line 541; the options panel follows it, M6 C6.2b): once, and not for no
    // change, as the display options announce theirs.
    if o != before {
        cx.emit("anim.display.changed", json!({ "option": "recording", "value": o }));
    }
    Ok(OptionsResult { options: o })
}

// ----- the algorithm (05 §14.4 steps 1-3) --------------------------------------------------------------------------------

/// What a recording captures (05 §14.3 item 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RecordKind {
    /// A drag from inside the box: the position.
    Translate,
    /// The rotation handle or zone: the rotation.
    Rotate,
    /// A box handle: the scale.
    Scale,
}

/// The scale handle a recording drags (05 §14.3 item 2: a corner scales both axes, a side one).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ScaleHandle {
    /// Both axes.
    #[default]
    Corner,
    /// X only.
    Horizontal,
    /// Y only.
    Vertical,
}

/// One pointer sample: seconds from the press, and the point in the target's parent space.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Sample {
    t: f64,
    x: f64,
    y: f64,
}

/// The start of a recording: the recorded channels' values at the start frame and the pivots (parent space).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Start {
    pub position: [f64; 2],
    pub rotation: f64,
    pub scale: [f64; 2],
    pub rotation_pivot: [f64; 2],
    pub scale_pivot: [f64; 2],
}

/// The most frames one recording writes (the frame range, 1-100,000).
const MAX_RECORDED: usize = 100_000;

/// The last frame of a scene (10 §5).
const MAX_FRAME: u32 = 100_000;

fn samples_invalid(reason: &str) -> CommandError {
    err("anim.samplesInvalid", format!("the sample list is not usable: {reason}"), json!({ "reason": reason }))
}

/// 05 §14.4 step 1: the pointer positions at k ÷ `rate` (k = 0 … N, N = floor(t_last × rate)), linearly interpolated.
///
/// # Errors
/// `anim.samplesInvalid`: no sample, a first time other than 0, times decreasing, a value not finite, too many frames.
pub(crate) fn resampled(samples: &[(f64, f64, f64)], rate: f64) -> Result<Vec<[f64; 2]>, CommandError> {
    let Some(first) = samples.first() else { return Err(samples_invalid("no sample")) };
    if first.0 != 0.0 {
        return Err(samples_invalid("the first sample is not at t = 0"));
    }
    if samples.iter().any(|s| !(s.0.is_finite() && s.1.is_finite() && s.2.is_finite())) {
        return Err(samples_invalid("a value is not finite"));
    }
    if samples.windows(2).any(|w| w[1].0 < w[0].0) {
        return Err(samples_invalid("the times decrease"));
    }
    let last = samples.last().map_or(0.0, |s| s.0);
    let n = (last * rate).floor();
    if !(n.is_finite() && n >= 0.0 && n < MAX_RECORDED as f64) {
        return Err(samples_invalid("more frames than a scene holds"));
    }
    let n = n as usize;
    let mut out = Vec::with_capacity(n + 1);
    let mut i = 0;
    for k in 0..=n {
        let t = k as f64 / rate;
        while i + 1 < samples.len() && samples[i + 1].0 < t {
            i += 1;
        }
        let a = samples[i];
        let b = samples.get(i + 1).copied().unwrap_or(a);
        let u = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
        out.push([a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u]);
    }
    Ok(out)
}

/// 05 §14.4 steps 2 and 3: the recorded values per frame (`[x, y]` for translate, `[rotation, 0]` for rotate,
/// `[scale x, scale y]` for scale), smoothed over the half-window round(smoothness ÷ 10).
///
/// # Errors
/// `anim.samplesInvalid` as [`resampled`], or a scale whose press lies on the pivot.
pub(crate) fn recorded(
    samples: &[(f64, f64, f64)],
    rate: f64,
    kind: RecordKind,
    handle: ScaleHandle,
    start: Start,
    smoothness: u32,
) -> Result<Vec<[f64; 2]>, CommandError> {
    let p = resampled(samples, rate)?;
    let p0 = p[0];
    let values: Vec<[f64; 2]> = match kind {
        RecordKind::Translate => {
            p.iter().map(|q| [start.position[0] + q[0] - p0[0], start.position[1] + q[1] - p0[1]]).collect()
        }
        RecordKind::Rotate => {
            let c = start.rotation_pivot;
            let raw: Vec<f64> = p.iter().map(|q| (q[1] - c[1]).atan2(q[0] - c[0])).collect();
            // The angle unwrapped so that it accumulates beyond ±180°.
            let mut acc = raw[0];
            let mut out = Vec::with_capacity(raw.len());
            for (k, a) in raw.iter().enumerate() {
                if k > 0 {
                    let mut d = a - raw[k - 1];
                    while d > std::f64::consts::PI {
                        d -= std::f64::consts::TAU;
                    }
                    while d <= -std::f64::consts::PI {
                        d += std::f64::consts::TAU;
                    }
                    acc += d;
                }
                out.push([start.rotation + (acc - raw[0]).to_degrees(), 0.0]);
            }
            out
        }
        RecordKind::Scale => {
            let c = start.scale_pivot;
            let dist = |q: [f64; 2]| match handle {
                ScaleHandle::Corner => (q[0] - c[0]).hypot(q[1] - c[1]),
                ScaleHandle::Horizontal => (q[0] - c[0]).abs(),
                ScaleHandle::Vertical => (q[1] - c[1]).abs(),
            };
            let d0 = dist(p0);
            if d0 <= 0.0 {
                return Err(samples_invalid("the press lies on the scale pivot"));
            }
            let keep = |v: f64, sign: f64| if v.abs() < 0.001 { 0.001 * sign } else { v };
            p.iter()
                .map(|q| {
                    let f = dist(*q) / d0;
                    let [sx, sy] = start.scale;
                    match handle {
                        ScaleHandle::Corner => [keep(sx * f, sx.signum()), keep(sy * f, sy.signum())],
                        ScaleHandle::Horizontal => [keep(sx * f, sx.signum()), sy],
                        ScaleHandle::Vertical => [sx, keep(sy * f, sy.signum())],
                    }
                })
                .collect()
        }
    };
    // Step 3: each value but the first and the last is the mean of its window, clipped to the recorded range.
    let h = (f64::from(smoothness) / 10.0).round() as usize;
    let n = values.len();
    if h == 0 || n < 3 {
        return Ok(values);
    }
    let mut out = values.clone();
    for (k, v) in out.iter_mut().enumerate().take(n - 1).skip(1) {
        let (a, b) = (k.saturating_sub(h), (k + h).min(n - 1));
        let len = (b - a + 1) as f64;
        let sum = values[a..=b].iter().fold([0.0, 0.0], |s, x| [s[0] + x[0], s[1] + x[1]]);
        *v = [sum[0] / len, sum[1] / len];
    }
    Ok(out)
}

// ----- anim.record.run ---------------------------------------------------------------------------------------------------

/// `anim.record.run` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RunParams {
    /// The node.
    node_id: String,
    /// What the recording captures.
    kind: RecordKind,
    /// The scale handle (for `scale`).
    #[serde(default)]
    handle: ScaleHandle,
    /// The first recorded frame; default: the current frame.
    #[serde(default)]
    start_frame: Option<i64>,
    /// The pointer samples: `t` seconds from the press, `x`/`y` in the node's parent space.
    #[schemars(length(max = 100_000))]
    samples: Vec<Sample>,
    /// Overrides the stored capture speed (0.1-10).
    #[serde(default)]
    capture_speed: Option<f64>,
    /// Overrides the stored smoothness (0-100).
    #[serde(default)]
    smoothness: Option<i64>,
    /// Overrides the stored auto-extend exposure option.
    #[serde(default)]
    auto_extend_exposure: Option<bool>,
}

/// `anim.record.run` result.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunResult {
    first_frame: f64,
    last_frame: f64,
    key_count: f64,
    channels: Vec<String>,
}

/// The channels a recording writes.
fn channels_of(kind: RecordKind, handle: ScaleHandle) -> &'static [&'static str] {
    match (kind, handle) {
        (RecordKind::Translate, _) => &["position"],
        (RecordKind::Rotate, _) => &["rotation"],
        (RecordKind::Scale, ScaleHandle::Corner) => &["scale.x", "scale.y"],
        (RecordKind::Scale, ScaleHandle::Horizontal) => &["scale.x"],
        (RecordKind::Scale, ScaleHandle::Vertical) => &["scale.y"],
    }
}

/// What the precheck and the handler resolve alike (O-24): the node, its options, the start frame and the frame count.
struct Plan {
    id: Id,
    options: RecordOptions,
    first: u32,
    count: usize,
}

fn plan(cx: &Cx, p: &RunParams) -> Result<Plan, CommandError> {
    let doc = cx.document()?;
    let id = node_id(cx, &p.node_id)?;
    let e = transformable(doc, &id)?;
    let allowed = e.element_type().allowed_channels();
    for c in channels_of(p.kind, p.handle) {
        if !allowed.contains(c) {
            return Err(unsupported(c, e, "not a channel of this node kind"));
        }
    }
    let options = merged(cx.ui().drawing().recording, p.capture_speed, p.smoothness, p.auto_extend_exposure)?;
    let first = match p.start_frame {
        Some(f) => u32::try_from(f).ok().filter(|f| (1..=MAX_FRAME).contains(f)).ok_or_else(|| {
            err(
                "anim.frameInvalid",
                format!("start frame {f} is outside 1-100000"),
                json!({ "pointer": "/startFrame", "frame": f }),
            )
        })?,
        None => cx.app().frame.max(1),
    };
    let rate = *doc.project().frame_rate() * options.capture_speed;
    let samples: Vec<(f64, f64, f64)> = p.samples.iter().map(|s| (s.t, s.x, s.y)).collect();
    let count = resampled(&samples, rate)?.len();
    if u64::from(first) + count as u64 - 1 > u64::from(MAX_FRAME) {
        return Err(err(
            "anim.frameInvalid",
            "the recording would end past frame 100000",
            json!({ "pointer": "/samples", "frame": u64::from(first) + count as u64 - 1 }),
        ));
    }
    Ok(Plan { id, options, first, count })
}

/// `anim.record.run`'s precheck: the handler's resolution (O-24).
pub(crate) fn precheck_run(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<RunParams>(v.clone()) else { return Ok(()) };
    plan(cx, &p).map(|_| ())
}

/// The scene frame a node's range ends at.
fn range_end(data: &tt_anim::node::NodeData) -> f64 {
    data.bar.scene(data.bar.duration)
}

/// A 1-D key with a straight segment (F-65): `linear` easing on an `interpolation` channel, zero handles on a spline.
fn linear_key(cx: &mut Cx, local: u32, value: f64, spline: bool) -> Result<Value, CommandError> {
    let id = cx.new_id(tt_model::ObjectType::Key)?;
    Ok(json!({
        "id": id.as_str(), "type": "key", "rev": 0, "frame": local, "value": value, "constantSegment": false,
        "handles": { "left": { "dt": 0, "dv": 0 }, "right": { "dt": 0, "dv": 0 }, "mode": "smooth" },
        "easing": if spline { Value::Null } else { json!("linear") },
    }))
}

#[command(
    id = "anim.record.run",
    precheck = precheck_run,
    kind = action,
    label = "Record motion from a sample list (§14.4)",
    scopes = [edit],
    undo = "Record Motion",
    needs_project,
    example(title = "Record Bob moving right over half a second", params = r#"{"nodeId": "scene:\"Intro\"/element:\"Bob\"", "kind": "translate", "startFrame": 30, "samples": [{"t": 0, "x": 0, "y": 0}, {"t": 0.5, "x": 3, "y": 1}]}"#),
    gui = "Motion recording tool: a drag of the selected node (05 §14.3; window M6 C6.2b)",
)]
pub(crate) fn anim_record_run(cx: &mut Cx, p: RunParams) -> Result<RunResult, CommandError> {
    let Plan { id, options, first, count } = plan(cx, &p)?;
    let last = first + as_u32(count) - 1;
    let doc = cx.document()?.clone();
    let mut budget = Budget::new("recording motion");
    let data = data_of(&doc, &id, &mut budget)?;
    let cell_based = doc.element(&id).is_some_and(|e| e.element_type().is_cell_based());
    // Step 4: a bar node's range (a peg's duration) extended over the recorded frames.
    let end = range_end(&data);
    let mut extended = false;
    if f64::from(last) > end && !cell_based {
        let duration = (f64::from(last) - data.bar.start + 1.0).round() as i64;
        super::element::element_timing_set(
            cx,
            serde_json::from_value(json!({ "elementIds": [id.as_str()], "duration": duration, "keyframes": "keep" }))
                .map_err(super::timing::internal)?,
        )?;
        extended = true;
    }
    // Step 5: the drawing exposures (the node's own when it is a drawing, a peg's drawing descendants) extended to the
    // last recorded frame: the last exposed drawing held (04's extension). A last cell that is blank holds no drawing:
    // nothing to extend there.
    if options.auto_extend_exposure {
        let doc = cx.document()?.clone();
        let mut drawings: Vec<Id> = if cell_based { vec![id.clone()] } else { Vec::new() };
        if let Some(s) = doc.scene_of(&id).and_then(|s| doc.scene(s)) {
            drawings.extend(tt_anim::hierarchy::descendants(s.tree(), &id));
        }
        for d in drawings {
            let Some(e) = doc.element(&d) else { continue };
            if !e.element_type().is_cell_based() {
                continue;
            }
            let Some((_, exposed)) = super::element_read::exposed_extent(e) else { continue };
            if exposed < last as usize {
                let r = super::cell::cell_fill_apply(
                    cx,
                    serde_json::from_value(json!({ "elementIds": [d.as_str()], "frame": exposed, "toFrame": last }))
                        .map_err(super::timing::internal)?,
                );
                match r {
                    Ok(_) => extended |= d == id,
                    Err(e) if e.code == "cell.notApplicable" => {}
                    Err(e) => return Err(e),
                }
            }
        }
    }
    // The start values at the start frame, in the range as it now is.
    let doc = cx.document()?.clone();
    let data = data_of(&doc, &id, &mut budget)?;
    let local0 = key_frame(&data, f64::from(first))?;
    let fc = data.bar.cycle_frame(f64::from(local0)).0;
    let travel = data.position_at(f64::from(local0)).position;
    let mut ev = evaluator(&doc, "recording motion");
    let l = ev.local(&id, f64::from(first)).map_err(eval_error)?;
    let start = Start {
        position: [travel[0], travel[1]],
        rotation: data.curve_at("rotation", fc).unwrap_or(0.0),
        scale: [data.curve_at("scale.x", fc).unwrap_or(1.0), data.curve_at("scale.y", fc).unwrap_or(1.0)],
        rotation_pivot: [l.position[0] + l.rotation_pivot[0], l.position[1] + l.rotation_pivot[1]],
        scale_pivot: [l.position[0] + l.scale_pivot[0], l.position[1] + l.scale_pivot[1]],
    };
    let samples: Vec<(f64, f64, f64)> = p.samples.iter().map(|s| (s.t, s.x, s.y)).collect();
    let rate = *doc.project().frame_rate() * options.capture_speed;
    let values = recorded(&samples, rate, p.kind, p.handle, start, options.smoothness)?;
    let mut edit = ChannelEdit::read(&doc, &id)?;
    let channels = channels_of(p.kind, p.handle);
    // The velocity-based channels a recording kept, for the warning (ruling F-68): (name, channel id).
    let mut warned: Vec<(String, String)> = Vec::new();
    match p.kind {
        RecordKind::Translate => {
            let mut points = edit.points();
            // The motion path before the start frame: up to its last keyframe before it (the control points after that
            // keyframe shaped the segment toward the keys replaced).
            let keep = points.iter().rposition(|q| frame_of(q).is_some_and(|f| f < local0)).map_or(0, |i| i + 1);
            points.truncate(keep);
            let z = travel[2];
            for (k, v) in values.iter().enumerate() {
                let local = local0 + as_u32(k);
                let mut q = super::anim_path::point_json(cx, Some(local), [v[0], v[1], z])?;
                q["tension"] = json!(1.0);
                q["continuity"] = json!(0.0);
                q["bias"] = json!(0.0);
                q["constantSegment"] = json!(false);
                points.push(q);
            }
            // 05 §6.5: when the recording extended the node, the new last keyframe holds the one before it.
            let snap = cx.pref(super::anim_display::SNAP_LAST_KEY).and_then(|v| v.as_bool()).unwrap_or(false);
            if extended && snap && values.len() >= 2 {
                let n = points.len();
                let before = points[n - 2]["position"].clone();
                points[n - 1]["position"]["x"] = before["x"].clone();
                points[n - 1]["position"]["y"] = before["y"].clone();
            }
            edit.set_points(cx, points)?;
            // No velocity from the start frame on (F-65): each recorded frame is its own keyframe.
            let velocity = edit.keys("velocity");
            let kept: Vec<Value> =
                velocity.iter().filter(|k| frame_of(k).is_some_and(|f| f < local0)).cloned().collect();
            if kept.len() != velocity.len() {
                edit.set_keys(cx, "velocity", kept)?;
            }
        }
        RecordKind::Rotate | RecordKind::Scale => {
            for (axis, name) in channels.iter().enumerate() {
                let index = match (p.kind, p.handle, axis) {
                    (RecordKind::Rotate, _, _) | (_, ScaleHandle::Horizontal, _) | (_, ScaleHandle::Corner, 0) => 0,
                    _ => 1,
                };
                use tt_model::entities::channel::CurveType;
                let curve = edit.curve_type(name);
                let spline = curve == Some(CurveType::Spline);
                let mut keys: Vec<Value> =
                    edit.keys(name).into_iter().filter(|k| frame_of(k).is_some_and(|f| f < local0)).collect();
                let earlier = !keys.is_empty();
                for (k, v) in values.iter().enumerate() {
                    keys.push(linear_key(cx, local0 + as_u32(k), v[index], spline)?);
                }
                edit.set_keys(cx, name, keys)?;
                // Ruling F-68 (SI-240): a velocity-based channel ignores the keys' easing. With nothing before the start
                // frame it becomes an interpolation channel, so the recorded stretch is linear; with earlier keys it keeps
                // its curve (each recorded frame exact, the velocity's progress between frames; nothing earlier changes
                // shape), and the warning says so (F-69).
                if curve == Some(CurveType::VelocityBased) {
                    if earlier {
                        let channel = edit.channel_json(name).and_then(|c| c["id"].as_str().map(str::to_owned));
                        warned.push(((*name).to_owned(), channel.unwrap_or_default()));
                    } else if let Some(c) = edit.channel_mut(name)? {
                        c["curveType"] = json!(CurveType::Interpolation);
                    }
                }
            }
        }
    }
    let mut changes = Changes::default();
    edit.stage(cx, &mut changes)?;
    changes.stage(cx)?;
    emit_changed(cx, &data, &edit);
    for (name, channel) in warned {
        cx.warn(
            "anim.recordVelocityBased",
            format!(
                "the recorded channel `{name}` keeps its velocity-based curve: exact at each recorded frame, following the                  node's velocity between frames"
            ),
            vec![id.as_str().to_owned(), channel],
        );
    }
    // Step 6: the current frame at the last recorded frame.
    let mut next = cx.app().clone();
    next.frame = last;
    next.repair(&doc);
    *cx.app_mut() = next;
    cx.emit("anim.record.completed", json!({ "nodeId": id.as_str(), "firstFrame": first, "lastFrame": last }));
    Ok(RunResult {
        first_frame: f64::from(first),
        last_frame: f64::from(last),
        key_count: (count * channels.len()) as f64,
        channels: channels.iter().map(|c| (*c).to_owned()).collect(),
    })
}

// ----- anim.record.completed -------------------------------------------------------------------------------------------

/// `anim.record.completed` payload (05 §14; spec A line 592).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecordCompleted {
    /// The recorded node.
    node_id: String,
    /// The first recorded scene frame.
    first_frame: u32,
    /// The last recorded scene frame.
    last_frame: u32,
}

#[command(
    id = "anim.record.completed",
    kind = event,
    label = "Motion recording completed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn anim_record_completed(
    _cx: &mut Cx,
    _p: super::common::NoParams,
) -> Result<RecordCompleted, CommandError> {
    Err(super::common::event_not_invocable("anim.record.completed"))
}
