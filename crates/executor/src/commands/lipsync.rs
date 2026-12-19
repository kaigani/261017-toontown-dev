//! The lip-sync commands that need no detection (07 §10.2-§10.10, §15.2; M8 C8.2a, design note 4
//! `reviews/M8-design-lipsync-kernel.md`): `lipsync.track.get`, `.track.set`, `.track.clear`, `lipsync.mouth.set`,
//! `lipsync.mapping.get`, `.mapping.set`, `.mapping.mouth.set`, `lipsync.apply`, the events `lipsync.track.changed`
//! and `lipsync.track.stale`, and the derivation of those events and `sound.element.changed` from each commit's
//! changes ([`changed_events`]).
//!
//! A track is a placement's `mouthTrack` (10 §4.14): one letter per placement frame, the manual ranges, the labels,
//! the source and the timing it was produced for. Track edits read and write through [`Placements`], so while the
//! sound element editor is open on an element they edit its working copy (07 §10.10: the editor's mouth buttons).

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use tt_model::change::{PatchOp, diff_json};
use tt_model::document::{Document, EntryKey};
use tt_model::entities::drawing::MouthShape;
use tt_model::entities::element::ElementType;
use tt_model::{Id, ObjectType};
use tt_registry::{CommandError, command};

use super::common::{Empty, NoParams, event_not_invocable, invalid};
use super::sound_model::{self as sm, Placements, asset_of, find_placement, fps, id_of, sound_element, span_of};
use super::timing::{Budget, CellChange, Changes, Column, bank_of_element, bank_order, emit_cells, err, internal};
use crate::cx::Cx;

// ----- shapes --------------------------------------------------------------------------------------------------------------

/// The eight shapes in mapping order (07 §10.1: A-G, then X).
const SHAPES: [MouthShape; 8] = [
    MouthShape::A,
    MouthShape::B,
    MouthShape::C,
    MouthShape::D,
    MouthShape::E,
    MouthShape::F,
    MouthShape::G,
    MouthShape::X,
];

/// The rest shape's slot.
const REST: usize = 7;

/// A shape's letter.
fn letter(s: MouthShape) -> char {
    match s {
        MouthShape::A => 'A',
        MouthShape::B => 'B',
        MouthShape::C => 'C',
        MouthShape::D => 'D',
        MouthShape::E => 'E',
        MouthShape::F => 'F',
        MouthShape::G => 'G',
        MouthShape::X => 'X',
    }
}

/// A letter's shape.
fn shape_of(c: char) -> Option<MouthShape> {
    SHAPES.iter().copied().find(|s| letter(*s) == c)
}

/// A shape's slot in [`SHAPES`].
fn slot(s: MouthShape) -> usize {
    SHAPES.iter().position(|x| *x == s).unwrap_or(REST)
}

fn yes() -> bool {
    true
}

/// A field that is present (`Some`), with `null` kept as `Some(None)`.
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

// ----- errors --------------------------------------------------------------------------------------------------------------

/// `lipsync.noTrack`.
fn no_track(message: impl Into<String>, details: Value) -> CommandError {
    err("lipsync.noTrack", message, details)
        .hint("detect a track with lipsync.detect, or write one with lipsync.track.set")
}

/// `lipsync.notDrawingElement` or, when the scene holds no drawing element at all, `lipsync.noDrawingElement`.
fn not_drawing(doc: &Document, sound: &Id, r: &str, pointer: &str) -> CommandError {
    let any = doc.scene_of(sound).and_then(|s| doc.scene(s)).is_some_and(|sc| {
        sc.column_order().iter().any(|e| doc.element(e).is_some_and(|x| *x.element_type() == ElementType::Drawing))
    });
    if any {
        err(
            "lipsync.notDrawingElement",
            format!("`{r}` is not a drawing element of the sound's scene"),
            json!({ "pointer": pointer, "ref": r }),
        )
    } else {
        err(
            "lipsync.noDrawingElement",
            "the scene has no drawing element to apply lip-sync to (07 §10.8)",
            json!({ "pointer": pointer, "ref": r }),
        )
    }
}

/// `drawing.notFound` for a mapping value.
fn no_drawing(v: &str, element: &Id, pointer: &str) -> CommandError {
    err(
        "drawing.notFound",
        format!("the mouth element's drawing bank has no drawing `{v}`"),
        json!({ "pointer": pointer, "drawing": v, "elementId": element.as_str() }),
    )
    .hint("name a drawing of the element (its ID, path or name), or null for an empty cell (SI-291)")
}

// ----- tracks --------------------------------------------------------------------------------------------------------------

/// A placement's track object, when it has one.
fn track(p: &Value) -> Option<&Value> {
    p.get("mouthTrack").filter(|t| t.is_object())
}

/// The letters of a track, exactly `len` of them (`X` past the stored ones).
fn letters(t: &Value, len: usize) -> Vec<char> {
    let mut v: Vec<char> = t.get("mouths").and_then(Value::as_str).unwrap_or_default().chars().take(len).collect();
    v.resize(len, 'X');
    v
}

/// The manual flag of each of `len` placement frames.
fn manual_flags(t: &Value, len: usize) -> Vec<bool> {
    let mut flags = vec![false; len];
    for r in t.get("manual").and_then(Value::as_array).into_iter().flatten() {
        let num = |k: &str| r.get(k).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
        let (Some(from), Some(to)) = (num("from"), num("to")) else { continue };
        for f in from.max(1)..=to.min(len) {
            flags[f - 1] = true;
        }
    }
    flags
}

/// Merged, sorted 1-based ranges of the set flags.
fn manual_ranges(flags: &[bool]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, on) in flags.iter().chain(std::iter::once(&false)).enumerate() {
        match (*on, start) {
            (true, None) => start = Some(i + 1),
            (false, Some(s)) => {
                out.push(json!({ "from": s, "to": i }));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// A new track for a placement: every frame `X`, set explicitly, produced for the placement's timing now.
fn new_track(p: &Value, rate: f64) -> Value {
    let s = span_of(p);
    let len = usize::try_from(s.length()).unwrap_or(0);
    json!({
        "mouths": "X".repeat(len), "manual": [], "source": "explicit",
        "producedFor": {"assetId": asset_of(p), "inPoint": s.in_point, "outPoint": s.out_point, "loops": s.loops,
                        "stopFrame": s.stop, "frameRate": rate},
    })
}

/// Writes letters into a track from the placement-relative index `at`, marking them manual when asked.
fn write_letters(t: &mut Value, len: usize, at: usize, new: &[char], mark: bool) {
    let mut m = letters(t, len);
    let mut flags = manual_flags(t, len);
    for (k, c) in new.iter().enumerate() {
        if let Some(slot) = m.get_mut(at + k) {
            *slot = *c;
            if mark {
                flags[at + k] = true;
            }
        }
    }
    if let Some(o) = t.as_object_mut() {
        o.insert("mouths".into(), json!(m.into_iter().collect::<String>()));
        o.insert("manual".into(), Value::Array(manual_ranges(&flags)));
    }
}

/// 07 §15.4's `LipTrack` of a placement, clipped to the scene frames `from..=to`; `None` when it has no track or the
/// clip leaves none of it.
fn lip_track(p: &Value, rate: f64, from: u32, to: u32, string: bool, segments: bool) -> Option<Value> {
    let t = track(p)?;
    let s = span_of(p);
    let (a, b) = (s.start.max(from), s.stop.min(to));
    if a > b {
        return None;
    }
    let len = usize::try_from(s.length()).unwrap_or(0);
    let m = letters(t, len);
    let manual = manual_flags(t, len);
    let labels = t.get("labels").and_then(Value::as_object);
    let at = |f: u32| usize::try_from(f - s.start).unwrap_or(0);
    let mut out = Map::new();
    out.insert("placementId".into(), json!(id_of(p)));
    out.insert("fps".into(), json!(rate));
    out.insert("startFrame".into(), json!(a));
    out.insert("source".into(), t.get("source").cloned().unwrap_or(json!("explicit")));
    out.insert("stale".into(), json!(sm::track_stale(p, rate)));
    if string {
        out.insert("mouths".into(), json!((a..=b).map(|f| m[at(f)]).collect::<String>()));
    } else {
        let frames: Vec<Value> = (a..=b)
            .map(|f| {
                let i = at(f);
                let label = labels.and_then(|l| l.get(&(i + 1).to_string())).cloned().unwrap_or(Value::Null);
                json!({ "frame": f, "mouth": m[i].to_string(), "manual": manual[i], "label": label })
            })
            .collect();
        out.insert("frames".into(), Value::Array(frames));
    }
    if segments {
        // 10 §4.14 stores no segments: only a detection's job result carries them (SI-292).
        out.insert("segments".into(), json!([]));
    }
    Some(Value::Object(out))
}

/// A frame parameter (1 or more).
fn frame_of(v: i64, pointer: &str) -> Result<u32, CommandError> {
    u32::try_from(v).ok().filter(|f| *f >= 1).ok_or_else(|| invalid(pointer, format!("frame {v} is before frame 1")))
}

/// The clip of `startFrame?`/`endFrame?`.
fn clip(start: Option<i64>, end: Option<i64>) -> Result<(u32, u32), CommandError> {
    let a = start.map(|v| frame_of(v, "/startFrame")).transpose()?.unwrap_or(1);
    let b = end.map(|v| frame_of(v, "/endFrame")).transpose()?.unwrap_or(u32::MAX);
    if b < a {
        return Err(invalid("/endFrame", "the end frame comes before the start frame"));
    }
    Ok((a, b))
}

/// The placements a `placementId?`/`elementId?` pair names, and the indices named (the placement, else every
/// placement of the element, else of the current element when it is a sound element).
fn named(cx: &Cx, placement: Option<&str>, element: Option<&str>) -> Result<(Placements, Vec<usize>), CommandError> {
    match (placement, element) {
        (Some(r), _) => {
            let (e, id) = find_placement(cx, r, "/placementId")?;
            let ps = Placements::read(cx, &e)?;
            let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(r, "/placementId"))?;
            Ok((ps, vec![i]))
        }
        (None, Some(r)) => {
            let e = sound_element(cx, r, "/elementId")?;
            let ps = Placements::read(cx, &e)?;
            let all = (0..ps.list.len()).collect();
            Ok((ps, all))
        }
        (None, None) => {
            let e = sound_element(cx, "@current", "/elementId").map_err(|_| {
                invalid(
                    "/elementId",
                    "no sound element is current: name a placement (placementId) or a sound element (elementId)",
                )
            })?;
            let ps = Placements::read(cx, &e)?;
            let all = (0..ps.list.len()).collect();
            Ok((ps, all))
        }
    }
}

/// The stored mappings of a sound element (10 §4.14 `lipSyncMappings`).
fn stored_mappings(doc: &Document, sound: &Id) -> Result<Vec<Value>, CommandError> {
    let j = doc.entry_raw_json(&EntryKey::Element(sound.clone())).map_err(internal)?;
    Ok(j.get("lipSyncMappings").and_then(Value::as_array).cloned().unwrap_or_default())
}

/// The patch of a sound element's placements and/or mappings.
fn sound_ops(
    doc: &Document,
    sound: &Id,
    placements: Option<&[Value]>,
    mappings: Option<&[Value]>,
) -> Result<Vec<PatchOp>, CommandError> {
    let before = doc.entry_raw_json(&EntryKey::Element(sound.clone())).map_err(internal)?;
    let mut after = before.clone();
    if let Some(o) = after.as_object_mut() {
        if let Some(p) = placements {
            o.insert("placements".into(), Value::Array(p.to_vec()));
        }
        if let Some(m) = mappings {
            o.insert("lipSyncMappings".into(), Value::Array(m.to_vec()));
        }
    }
    Ok(diff_json(&before, &after, "", ObjectType::Element))
}

/// Writes edited tracks back: to the editor's working copy while it is open on the element (no re-apply: the cells
/// follow when the editor commits, design note 4 §1), else to the document, re-applying the edited placements to every
/// stored mapping of the element that has `autoReapply` (07 §10.9), in the same step.
fn commit_tracks(cx: &mut Cx, ps: Placements, edited: &[String]) -> Result<(), CommandError> {
    if ps.in_editor {
        return ps.write(cx);
    }
    let doc = cx.document()?.clone();
    let mut changes = Changes::default();
    let mut out: Vec<CellChange> = Vec::new();
    reapply(cx, &doc, &ps, edited, &mut changes, &mut out)?;
    changes.push(EntryKey::Element(ps.element.clone()), sound_ops(&doc, &ps.element, Some(&ps.list), None)?);
    changes.stage(cx)?;
    emit_cells(cx, &out)
}

/// The auto re-apply after a track edit: policy `replace`, unmapped shapes empty, the stored mapping.
fn reapply(
    cx: &mut Cx,
    doc: &Document,
    ps: &Placements,
    edited: &[String],
    changes: &mut Changes,
    out: &mut Vec<CellChange>,
) -> Result<(), CommandError> {
    if edited.is_empty() {
        return Ok(());
    }
    let chosen: Vec<usize> = (0..ps.list.len()).filter(|i| edited.contains(&id_of(&ps.list[*i]))).collect();
    let frames = track_frames(&ps.list, &chosen, (1, u32::MAX));
    if frames.is_empty() {
        return Ok(());
    }
    for m in stored_mappings(doc, &ps.element)? {
        if m.get("autoReapply").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let Some(d) = m.get("drawingElementId").and_then(Value::as_str).and_then(|s| Id::parse(s).ok()) else {
            continue;
        };
        if doc.element(&d).is_none_or(|e| *e.element_type() != ElementType::Drawing) {
            continue;
        }
        let map = entry_ids(&m);
        let mut budget = Budget::new("lipsync auto re-apply");
        let mut col = Column::read(doc, &d, &mut budget)?;
        budget.spend(frames.len())?;
        let plan = plan(&mut col, &frames, &map, Overwrite::Replace, Unmapped::Empty);
        super::timing::write_cells(cx, &col, &plan.after, changes, out)?;
    }
    Ok(())
}

// ----- track.get -----------------------------------------------------------------------------------------------------------

/// `format` of `lipsync.track.get`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TrackFormat {
    /// One record per frame (`frames`).
    #[default]
    List,
    /// The letters as one string (`mouths`), from the clipped start frame.
    String,
}

/// `lipsync.track.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TrackGetParams {
    /// One placement.
    #[serde(default)]
    placement_id: Option<String>,
    /// Every placement of a sound element that has a track.
    #[serde(default)]
    element_id: Option<String>,
    /// First scene frame.
    #[serde(default)]
    #[schemars(range(min = 1))]
    start_frame: Option<i64>,
    /// Last scene frame.
    #[serde(default)]
    #[schemars(range(min = 1))]
    end_frame: Option<i64>,
    /// Add `segments` (always empty outside a detection's job result: none are stored, SI-292).
    #[serde(default)]
    include_segments: bool,
    /// `list` or `string`.
    #[serde(default)]
    format: TrackFormat,
}

/// `{tracks}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct TracksResult {
    /// 07 §15.4 `LipTrack`s by start frame (`mouths` in place of `frames` for `format: "string"`).
    tracks: Vec<Value>,
}

#[command(
    id = "lipsync.track.get",
    kind = query,
    label = "Get lip-sync tracks",
    scopes = [read],
    needs_project,
    example(title = "The track of Dialogue's first placement", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1"}"#),
    example(title = "Dialogue's tracks as letters", params = r#"{"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "format": "string"}"#),
    agent_only = "07 §15.3: an agent's read of the mouths the Exposure Sheet's lip-sync mode and the sound element editor draw",
)]
pub(crate) fn lipsync_track_get(cx: &mut Cx, p: TrackGetParams) -> Result<TracksResult, CommandError> {
    let (a, b) = clip(p.start_frame, p.end_frame)?;
    let (ps, chosen) = named(cx, p.placement_id.as_deref(), p.element_id.as_deref())?;
    let rate = fps(cx.document()?);
    let with_track: Vec<usize> = chosen.into_iter().filter(|i| track(&ps.list[*i]).is_some()).collect();
    if with_track.is_empty() {
        return Err(no_track(
            "no lip-sync track: detect or write one first",
            json!({ "placementId": p.placement_id, "elementId": ps.element.as_str() }),
        ));
    }
    let string = p.format == TrackFormat::String;
    let tracks =
        with_track.iter().filter_map(|i| lip_track(&ps.list[*i], rate, a, b, string, p.include_segments)).collect();
    Ok(TracksResult { tracks })
}

// ----- track.set -----------------------------------------------------------------------------------------------------------

/// Mouths as a string of letters or a list of shapes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum MouthsParam {
    /// `"AABBX..."`.
    Letters(String),
    /// `["A", "A", "B", ...]`.
    Shapes(Vec<MouthShape>),
}

/// `lipsync.track.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TrackSetParams {
    /// The placement.
    placement_id: String,
    /// The scene frame of the first letter (default the placement's start).
    #[serde(default)]
    #[schemars(range(min = 1))]
    start_frame: Option<i64>,
    /// One letter (A-G, X) per frame.
    mouths: MouthsParam,
    /// Mark the written frames manual (re-detection keeps them on request).
    #[serde(default = "yes")]
    mark_manual: bool,
}

/// `{framesWritten, track}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrackSetResult {
    frames_written: usize,
    /// The placement's whole `LipTrack`.
    track: Value,
}

/// The letters of a `mouths` parameter, at most `max` of them.
fn parse_mouths(m: &MouthsParam, max: usize) -> Result<Vec<char>, CommandError> {
    let too_long = |n: usize| {
        err(
            "arg.invalid",
            format!("{n} letters do not fit the placement's {max} frames"),
            json!({ "pointer": "/mouths", "allowed": { "maxLength": max } }),
        )
    };
    let out: Vec<char> = match m {
        MouthsParam::Letters(s) => {
            if s.len() > max {
                return Err(too_long(s.len()));
            }
            let mut v = Vec::with_capacity(s.len());
            for (i, c) in s.chars().enumerate() {
                if shape_of(c).is_none() {
                    return Err(invalid("/mouths", format!("letter {} (`{c}`) is not a mouth shape A-G or X", i + 1)));
                }
                v.push(c);
            }
            v
        }
        MouthsParam::Shapes(v) => {
            if v.len() > max {
                return Err(too_long(v.len()));
            }
            v.iter().map(|s| letter(*s)).collect()
        }
    };
    if out.is_empty() {
        return Err(invalid("/mouths", "give at least one mouth"));
    }
    Ok(out)
}

#[command(
    id = "lipsync.track.set",
    precheck = super::sound::precheck_editable,
    kind = action,
    label = "Set a lip-sync track",
    scopes = [edit],
    undo = "Set Lip-sync Track",
    needs_project,
    example(title = "Write four mouths from Dialogue's frame 2", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "startFrame": 2, "mouths": "ABCD"}"#),
    agent_only = "07 §15.3: an agent writes a whole or partial track; the window edits mouths one at a time (lipsync.mouth.set)",
)]
pub(crate) fn lipsync_track_set(cx: &mut Cx, p: TrackSetParams) -> Result<TrackSetResult, CommandError> {
    let (element, id) = find_placement(cx, &p.placement_id, "/placementId")?;
    sm::editable(cx.document()?, &element)?;
    let mut ps = Placements::read(cx, &element)?;
    let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(&p.placement_id, "/placementId"))?;
    let rate = fps(cx.document()?);
    let s = span_of(&ps.list[i]);
    let len = usize::try_from(s.length()).unwrap_or(0);
    let new = parse_mouths(&p.mouths, len)?;
    let start = p.start_frame.map(|v| frame_of(v, "/startFrame")).transpose()?.unwrap_or(s.start);
    let n = u32::try_from(new.len()).unwrap_or(u32::MAX);
    if start < s.start || start.saturating_add(n - 1) > s.stop {
        return Err(err(
            "arg.invalid",
            format!("the mouths must lie in the placement's frames {}-{}", s.start, s.stop),
            json!({ "pointer": "/startFrame", "allowed": { "startFrame": s.start, "stopFrame": s.stop } }),
        ));
    }
    let mut t = track(&ps.list[i]).cloned().unwrap_or_else(|| new_track(&ps.list[i], rate));
    write_letters(&mut t, len, usize::try_from(start - s.start).unwrap_or(0), &new, p.mark_manual);
    if let Some(o) = ps.list[i].as_object_mut() {
        o.insert("mouthTrack".into(), t);
    }
    let answer = lip_track(&ps.list[i], rate, 1, u32::MAX, false, false).unwrap_or(Value::Null);
    commit_tracks(cx, ps, &[id])?;
    Ok(TrackSetResult { frames_written: new.len(), track: answer })
}

// ----- track.clear ---------------------------------------------------------------------------------------------------------

/// `lipsync.track.clear` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TrackClearParams {
    /// One placement.
    #[serde(default)]
    placement_id: Option<String>,
    /// Every placement of a sound element (default the current element).
    #[serde(default)]
    element_id: Option<String>,
}

/// `lipsync.track.clear`'s precheck: the handler's checks (a current sound element when none is named; a locked one).
///
/// # Errors
/// `arg.invalid`, `element.locked`, and the reference refusals.
pub(crate) fn precheck_clear(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<TrackClearParams>(v.clone()) else { return Ok(()) };
    let (ps, _) = named(cx, p.placement_id.as_deref(), p.element_id.as_deref())?;
    sm::editable(cx.document()?, &ps.element)
}

#[command(
    id = "lipsync.track.clear",
    precheck = precheck_clear,
    kind = action,
    label = "Clear lip-sync",
    scopes = [edit],
    undo = "Clear Lip-sync",
    needs_project,
    example(title = "Clear Dialogue's tracks", params = r#"{"elementId": "scene:\"Intro\"/element:\"Dialogue\""}"#),
    gui = "The lip-sync panel: Clear; the Exposure Sheet's lip-sync column header menu (M8 C8.2b)",
)]
pub(crate) fn lipsync_track_clear(cx: &mut Cx, p: TrackClearParams) -> Result<Empty, CommandError> {
    let (mut ps, chosen) = named(cx, p.placement_id.as_deref(), p.element_id.as_deref())?;
    sm::editable(cx.document()?, &ps.element)?;
    let mut any = false;
    for i in chosen {
        if track(&ps.list[i]).is_some()
            && let Some(o) = ps.list[i].as_object_mut()
        {
            o.insert("mouthTrack".into(), Value::Null);
            any = true;
        }
    }
    if any {
        commit_tracks(cx, ps, &[])?;
    }
    Ok(Empty {})
}

// ----- mouth.set -----------------------------------------------------------------------------------------------------------

/// `lipsync.mouth.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct MouthSetParams {
    /// The sound element.
    element_id: String,
    /// First scene frame.
    #[schemars(range(min = 1))]
    start_frame: i64,
    /// Last scene frame (default the start frame).
    #[serde(default)]
    #[schemars(range(min = 1))]
    end_frame: Option<i64>,
    /// The shape.
    mouth: MouthShape,
}

/// `{framesWritten}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FramesWritten {
    frames_written: usize,
}

/// The placements of a `lipsync.mouth.set` and the frames to write, checked: the element is editable and some frame of
/// the range lies in a placement with a track.
fn mouth_targets(cx: &Cx, p: &MouthSetParams) -> Result<(Placements, Vec<usize>, u32, u32), CommandError> {
    let a = frame_of(p.start_frame, "/startFrame")?;
    let b = p.end_frame.map(|v| frame_of(v, "/endFrame")).transpose()?.unwrap_or(a);
    if b < a {
        return Err(invalid("/endFrame", "the end frame comes before the start frame"));
    }
    let element = sound_element(cx, &p.element_id, "/elementId")?;
    sm::editable(cx.document()?, &element)?;
    let ps = Placements::read(cx, &element)?;
    let hit: Vec<usize> = (0..ps.list.len())
        .filter(|i| {
            let s = span_of(&ps.list[*i]);
            track(&ps.list[*i]).is_some() && s.start <= b && s.stop >= a
        })
        .collect();
    if hit.is_empty() {
        return Err(no_track(
            format!("no placement with a lip-sync track covers frames {a}-{b}"),
            json!({ "elementId": element.as_str(), "startFrame": a, "endFrame": b }),
        ));
    }
    Ok((ps, hit, a, b))
}

/// `lipsync.mouth.set`'s precheck: the handler's own checks (a locked element; no track in the range).
///
/// # Errors
/// `element.locked`, `lipsync.noTrack`.
pub(crate) fn precheck_mouth_set(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<MouthSetParams>(v.clone()) else { return Ok(()) };
    match mouth_targets(cx, &p) {
        Err(e) if e.code == "element.locked" || e.code == "lipsync.noTrack" => Err(e),
        _ => Ok(()),
    }
}

#[command(
    id = "lipsync.mouth.set",
    precheck = precheck_mouth_set,
    kind = action,
    label = "Set mouth",
    scopes = [edit],
    undo = "Set Mouth",
    needs_project,
    example(title = "Mouth E on Dialogue's frames 3 to 4", params = r#"{"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "startFrame": 3, "endFrame": 4, "mouth": "E"}"#),
    gui = "The Exposure Sheet's lip-sync mode: select frames, then a mouth A-X; the sound element editor's mouth buttons (M8 C8.2b)",
)]
pub(crate) fn lipsync_mouth_set(cx: &mut Cx, p: MouthSetParams) -> Result<FramesWritten, CommandError> {
    let (mut ps, hit, a, b) = mouth_targets(cx, &p)?;
    let c = letter(p.mouth);
    let mut written = 0usize;
    let mut edited = Vec::new();
    for i in hit {
        let s = span_of(&ps.list[i]);
        let (from, to) = (s.start.max(a), s.stop.min(b));
        let len = usize::try_from(s.length()).unwrap_or(0);
        let n = usize::try_from(to - from + 1).unwrap_or(0);
        if let Some(t) = ps.list[i].get_mut("mouthTrack") {
            write_letters(t, len, usize::try_from(from - s.start).unwrap_or(0), &vec![c; n], true);
        }
        written += n;
        edited.push(id_of(&ps.list[i]));
    }
    commit_tracks(cx, ps, &edited)?;
    Ok(FramesWritten { frames_written: written })
}

// ----- mapping -------------------------------------------------------------------------------------------------------------

/// How a shape's drawing was found (07 §10.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Rule {
    /// The stored mapping of the pair.
    Stored,
    /// A drawing named the letter.
    Name,
    /// A drawing whose mouth-shape property is the shape.
    Property,
    /// The n-th drawing in drawing order.
    Order,
    /// Unmapped.
    None,
}

/// A mapping resolved for a (sound, drawing element) pair.
#[derive(Debug, Clone)]
struct Resolved {
    ids: [Option<Id>; 8],
    rules: [Rule; 8],
    auto_reapply: bool,
}

/// The drawing ids of a stored entry.
fn entry_ids(m: &Value) -> [Option<Id>; 8] {
    SHAPES
        .map(|s| m.pointer(&format!("/mapping/{}", letter(s))).and_then(Value::as_str).and_then(|v| Id::parse(v).ok()))
}

/// The stored entry of a pair.
fn entry_of<'a>(mappings: &'a [Value], drawing_element: &Id) -> Option<&'a Value> {
    mappings.iter().find(|m| m.get("drawingElementId").and_then(Value::as_str) == Some(drawing_element.as_str()))
}

/// 07 §10.8's resolution: the stored entry (every shape, `null` a shape left empty on purpose), else per shape a drawing
/// named the letter, a drawing tagged with the shape, the n-th drawing; `stored_only` answers the stored entry alone.
fn resolve(doc: &Document, mappings: &[Value], element: &Id, bank: &Id, stored_only: bool) -> Resolved {
    if let Some(m) = entry_of(mappings, element) {
        return Resolved {
            ids: entry_ids(m),
            rules: [Rule::Stored; 8],
            auto_reapply: m.get("autoReapply").and_then(Value::as_bool).unwrap_or(false),
        };
    }
    let mut r = Resolved { ids: Default::default(), rules: [Rule::None; 8], auto_reapply: false };
    if stored_only {
        return r;
    }
    let order = bank_order(doc, bank);
    for (i, s) in SHAPES.iter().enumerate() {
        let l = letter(*s).to_string();
        let found = order
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(&l))
            .map(|(d, _)| (d.clone(), Rule::Name))
            .or_else(|| {
                order
                    .iter()
                    .find(|(d, _)| doc.drawing(d).and_then(|x| *x.mouth_shape()) == Some(*s))
                    .map(|(d, _)| (d.clone(), Rule::Property))
            })
            .or_else(|| order.get(i).map(|(d, _)| (d.clone(), Rule::Order)));
        if let Some((d, rule)) = found {
            r.ids[i] = Some(d);
            r.rules[i] = rule;
        }
    }
    r
}

/// `{A..X: {drawingId?, drawingName?, rule}}`.
fn mapping_json(doc: &Document, ids: &[Option<Id>; 8], rules: &[Rule; 8]) -> Value {
    let mut out = Map::new();
    for (i, s) in SHAPES.iter().enumerate() {
        let mut e = Map::new();
        if let Some(d) = &ids[i] {
            e.insert("drawingId".into(), json!(d.as_str()));
            if let Some(x) = doc.drawing(d) {
                e.insert("drawingName".into(), json!(x.name()));
            }
        }
        e.insert("rule".into(), json!(rules[i]));
        out.insert(letter(*s).to_string(), Value::Object(e));
    }
    Value::Object(out)
}

/// The stored JSON of an entry.
fn entry_json(element: &Id, ids: &[Option<Id>; 8], auto_reapply: bool) -> Value {
    let mut m = Map::new();
    for (i, s) in SHAPES.iter().enumerate() {
        m.insert(letter(*s).to_string(), ids[i].as_ref().map_or(Value::Null, |d| json!(d.as_str())));
    }
    json!({ "drawingElementId": element.as_str(), "mapping": m, "autoReapply": auto_reapply })
}

/// The mappings with a pair's entry inserted or replaced.
fn upsert(mut mappings: Vec<Value>, entry: Value, element: &Id) -> Vec<Value> {
    match mappings.iter().position(|m| m.get("drawingElementId").and_then(Value::as_str) == Some(element.as_str())) {
        Some(k) => mappings[k] = entry,
        None => mappings.push(entry),
    }
    mappings
}

/// The mouth element of a pair: a drawing element of the sound's scene, and its bank.
fn mouth_element(cx: &Cx, sound: &Id, r: &str, pointer: &str) -> Result<(Id, Id), CommandError> {
    let doc = cx.document()?;
    let id = super::timing::element_id(cx, r, pointer)
        .map_err(|e| if e.code == "ref.wrongType" { not_drawing(doc, sound, r, pointer) } else { e })?;
    let same = doc.scene_of(&id).is_some() && doc.scene_of(&id) == doc.scene_of(sound);
    if !same || doc.element(&id).is_none_or(|e| *e.element_type() != ElementType::Drawing) {
        return Err(not_drawing(doc, sound, r, pointer));
    }
    let bank = bank_of_element(doc, &id)?;
    Ok((id, bank))
}

/// A mapping value: a drawing ID or path of the element's bank, else a drawing name (exact, then case-insensitive).
fn drawing_in(cx: &Cx, bank: &Id, element: &Id, v: &str, pointer: &str) -> Result<Id, CommandError> {
    let doc = cx.document()?;
    if let Ok(key) = cx.resolve_as(v, ObjectType::Drawing)
        && let Ok(d) = Id::parse(&key)
    {
        if doc.bank_of(&d) == Some(bank) {
            return Ok(d);
        }
        return Err(no_drawing(v, element, pointer));
    }
    let order = bank_order(doc, bank);
    order
        .iter()
        .find(|(_, n)| n == v)
        .or_else(|| order.iter().find(|(_, n)| n.eq_ignore_ascii_case(v)))
        .map(|(d, _)| d.clone())
        .ok_or_else(|| no_drawing(v, element, pointer))
}

/// `resolve` of `lipsync.mapping.get`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Resolve {
    /// The stored mapping only.
    Stored,
    /// The stored mapping, else the automatic rules.
    #[default]
    Auto,
}

/// `lipsync.mapping.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct MappingGetParams {
    /// The sound element.
    sound_element_id: String,
    /// The mouth (drawing) element.
    drawing_element_id: String,
    /// `stored` or `auto`.
    #[serde(default)]
    resolve: Resolve,
}

/// `{mapping, complete, autoReapply}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MappingGetResult {
    /// `{A..X: {drawingId?, drawingName?, rule}}`.
    mapping: Value,
    /// Every shape has a drawing.
    complete: bool,
    /// The pair's auto re-apply setting.
    auto_reapply: bool,
}

#[command(
    id = "lipsync.mapping.get",
    kind = query,
    label = "Get the lip-sync mapping",
    scopes = [read],
    needs_project,
    example(title = "Dialogue's mapping onto Bob", params = r#"{"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\""}"#),
    gui = "The lip-sync panel's mapping grid; the modify lip-sync mapping form (M8 C8.2b)",
)]
pub(crate) fn lipsync_mapping_get(cx: &mut Cx, p: MappingGetParams) -> Result<MappingGetResult, CommandError> {
    let sound = sound_element(cx, &p.sound_element_id, "/soundElementId")?;
    let (element, bank) = mouth_element(cx, &sound, &p.drawing_element_id, "/drawingElementId")?;
    let doc = cx.document()?;
    let r = resolve(doc, &stored_mappings(doc, &sound)?, &element, &bank, p.resolve == Resolve::Stored);
    Ok(MappingGetResult {
        mapping: mapping_json(doc, &r.ids, &r.rules),
        complete: r.ids.iter().all(Option::is_some),
        auto_reapply: r.auto_reapply,
    })
}

/// A full or partial mapping: per shape a drawing ID, path or name, or `null` for an empty cell.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct MappingParam {
    /// Shape A.
    #[serde(rename = "A", default, deserialize_with = "present")]
    a: Option<Option<String>>,
    /// Shape B.
    #[serde(rename = "B", default, deserialize_with = "present")]
    b: Option<Option<String>>,
    /// Shape C.
    #[serde(rename = "C", default, deserialize_with = "present")]
    c: Option<Option<String>>,
    /// Shape D.
    #[serde(rename = "D", default, deserialize_with = "present")]
    d: Option<Option<String>>,
    /// Shape E.
    #[serde(rename = "E", default, deserialize_with = "present")]
    e: Option<Option<String>>,
    /// Shape F.
    #[serde(rename = "F", default, deserialize_with = "present")]
    f: Option<Option<String>>,
    /// Shape G.
    #[serde(rename = "G", default, deserialize_with = "present")]
    g: Option<Option<String>>,
    /// Shape X (rest).
    #[serde(rename = "X", default, deserialize_with = "present")]
    x: Option<Option<String>>,
}

impl MappingParam {
    fn slots(&self) -> [&Option<Option<String>>; 8] {
        [&self.a, &self.b, &self.c, &self.d, &self.e, &self.f, &self.g, &self.x]
    }

    /// The resolved mapping with these entries merged on.
    fn merge(
        &self,
        cx: &Cx,
        base: [Option<Id>; 8],
        bank: &Id,
        element: &Id,
        at: &str,
    ) -> Result<[Option<Id>; 8], CommandError> {
        let mut ids = base;
        for (i, v) in self.slots().into_iter().enumerate() {
            let pointer = format!("{at}/{}", letter(SHAPES[i]));
            match v {
                None => {}
                Some(None) => ids[i] = None,
                Some(Some(s)) => ids[i] = Some(drawing_in(cx, bank, element, s, &pointer)?),
            }
        }
        Ok(ids)
    }
}

/// `lipsync.mapping.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct MappingSetParams {
    /// The sound element.
    sound_element_id: String,
    /// The mouth (drawing) element.
    drawing_element_id: String,
    /// The shapes to set; the others keep their resolved drawing.
    mapping: MappingParam,
    /// Re-apply the track after each edit (07 §10.9; default kept, else off).
    #[serde(default)]
    auto_reapply: Option<bool>,
}

/// `{mapping, complete}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MappingSetResult {
    /// The stored mapping in `lipsync.mapping.get`'s shape.
    mapping: Value,
    /// Every shape has a drawing.
    complete: bool,
}

#[command(
    id = "lipsync.mapping.set",
    kind = action,
    label = "Set the lip-sync mapping",
    scopes = [edit],
    undo = "Set Lip-sync Mapping",
    needs_project,
    example(title = "Map Dialogue's A onto Bob's drawing 1 and leave B empty", params = r#"{"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\"", "mapping": {"A": "1", "B": null}}"#),
    gui = "The modify lip-sync mapping form (07 §10.8; M8 C8.2b)",
)]
pub(crate) fn lipsync_mapping_set(cx: &mut Cx, p: MappingSetParams) -> Result<MappingSetResult, CommandError> {
    let sound = sound_element(cx, &p.sound_element_id, "/soundElementId")?;
    let (element, bank) = mouth_element(cx, &sound, &p.drawing_element_id, "/drawingElementId")?;
    let doc = cx.document()?.clone();
    let mappings = stored_mappings(&doc, &sound)?;
    let base = resolve(&doc, &mappings, &element, &bank, false);
    let ids = p.mapping.merge(cx, base.ids, &bank, &element, "/mapping")?;
    let auto = p.auto_reapply.unwrap_or(base.auto_reapply);
    let next = upsert(mappings, entry_json(&element, &ids, auto), &element);
    let ops = sound_ops(&doc, &sound, None, Some(&next))?;
    if !ops.is_empty() {
        cx.patch_entries(vec![(EntryKey::Element(sound), ops)])?;
    }
    Ok(MappingSetResult {
        mapping: mapping_json(&doc, &ids, &[Rule::Stored; 8]),
        complete: ids.iter().all(Option::is_some),
    })
}

/// `step` of `lipsync.mapping.mouth.set`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Step {
    /// The next drawing in drawing order (wrapping).
    Next,
    /// The previous drawing (wrapping).
    Previous,
}

/// `lipsync.mapping.mouth.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct MappingMouthParams {
    /// The sound element.
    sound_element_id: String,
    /// The mouth (drawing) element.
    drawing_element_id: String,
    /// The shape.
    mouth: MouthShape,
    /// A drawing ID, path or name; `null` for an empty cell.
    #[serde(default, deserialize_with = "present")]
    drawing: Option<Option<String>>,
    /// Step through the drawings instead.
    #[serde(default)]
    step: Option<Step>,
}

/// `{mouth, drawingId, drawingName}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MappingMouthResult {
    mouth: MouthShape,
    drawing_id: Option<String>,
    drawing_name: Option<String>,
}

#[command(
    id = "lipsync.mapping.mouth.set",
    kind = action,
    label = "Map a mouth",
    scopes = [edit],
    undo = "Set Lip-sync Mapping",
    needs_project,
    example(title = "Map Dialogue's mouth B onto Bob's next drawing", params = r#"{"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\"", "mouth": "B", "step": "next"}"#),
    gui = "The lip-sync panel's mapping grid: a shape's drawing field and its previous/next arrows (M8 C8.2b)",
)]
pub(crate) fn lipsync_mapping_mouth_set(
    cx: &mut Cx,
    p: MappingMouthParams,
) -> Result<MappingMouthResult, CommandError> {
    let sound = sound_element(cx, &p.sound_element_id, "/soundElementId")?;
    let (element, bank) = mouth_element(cx, &sound, &p.drawing_element_id, "/drawingElementId")?;
    let doc = cx.document()?.clone();
    let mappings = stored_mappings(&doc, &sound)?;
    let base = resolve(&doc, &mappings, &element, &bank, false);
    let k = slot(p.mouth);
    let mut ids = base.ids;
    ids[k] = match (&p.drawing, p.step) {
        (Some(_), Some(_)) => return Err(invalid("/step", "give a drawing or a step, not both")),
        (None, None) => return Err(invalid("/drawing", "give a drawing (or null) or a step")),
        (Some(None), None) => None,
        (Some(Some(v)), None) => Some(drawing_in(cx, &bank, &element, v, "/drawing")?),
        (None, Some(step)) => {
            let order = bank_order(&doc, &bank);
            let n = order.len();
            let at = ids[k].as_ref().and_then(|d| order.iter().position(|(x, _)| x == d));
            let next = match (step, at) {
                _ if n == 0 => None,
                (Step::Next, Some(i)) => Some((i + 1) % n),
                (Step::Next, None) => Some(0),
                (Step::Previous, Some(i)) => Some((i + n - 1) % n),
                (Step::Previous, None) => Some(n - 1),
            };
            next.and_then(|i| order.get(i)).map(|(d, _)| d.clone())
        }
    };
    let next = upsert(mappings, entry_json(&element, &ids, base.auto_reapply), &element);
    let ops = sound_ops(&doc, &sound, None, Some(&next))?;
    if !ops.is_empty() {
        cx.patch_entries(vec![(EntryKey::Element(sound), ops)])?;
    }
    let name = ids[k].as_ref().and_then(|d| doc.drawing(d)).map(|x| x.name().clone());
    Ok(MappingMouthResult {
        mouth: p.mouth,
        drawing_id: ids[k].as_ref().map(|d| d.as_str().to_owned()),
        drawing_name: name,
    })
}

// ----- apply ---------------------------------------------------------------------------------------------------------------

/// `overwrite` of `lipsync.apply` (07 §10.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Overwrite {
    /// Overwrite the cells in the span.
    Replace,
    /// Write only empty cells; report the others.
    EmptyOnly,
    /// Write nothing when a cell it would write is occupied.
    FailIfOccupied,
}

/// `unmapped` of `lipsync.apply`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Unmapped {
    /// An empty cell.
    #[default]
    Empty,
    /// The X drawing (empty when X is unmapped too).
    Rest,
    /// Leave the cell.
    Keep,
}

/// `lipsync.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ApplyParams {
    /// Every placement of a sound element that has a track.
    #[serde(default)]
    sound_element_id: Option<String>,
    /// One placement.
    #[serde(default)]
    placement_id: Option<String>,
    /// The mouth (drawing) element.
    drawing_element_id: String,
    /// What happens to occupied cells.
    overwrite: Overwrite,
    /// Shapes to map differently from the resolved mapping.
    #[serde(default)]
    mapping: Option<MappingParam>,
    /// First scene frame.
    #[serde(default)]
    #[schemars(range(min = 1))]
    start_frame: Option<i64>,
    /// Last scene frame.
    #[serde(default)]
    #[schemars(range(min = 1))]
    end_frame: Option<i64>,
    /// What an unmapped shape writes.
    #[serde(default)]
    unmapped: Unmapped,
    /// Detect a missing track first (the detector is M8 C8.2c: until then a missing track is refused).
    #[serde(default = "yes")]
    detect_if_missing: bool,
    /// Store the mapping used.
    #[serde(default = "yes")]
    store_mapping: bool,
    /// Answer what would be written; change nothing.
    #[serde(default)]
    dry_run: bool,
}

/// `{startFrame, endFrame}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SpanResult {
    start_frame: u32,
    end_frame: u32,
}

/// One run written.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Exposure {
    start_frame: u32,
    length: u32,
    /// The drawing's name; `null` for an empty cell.
    drawing: Option<String>,
}

/// 07 §15.4's `ApplyResult`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApplyResult {
    drawing_element_id: String,
    span: SpanResult,
    exposures: Vec<Exposure>,
    frames_written: usize,
    /// Occupied frames `emptyOnly` left.
    frames_skipped: Vec<u32>,
    /// Occupied frames that refuse `failIfOccupied` (listed by a dry run, which is not refused).
    conflicts: Vec<u32>,
    /// Shapes of the track without a drawing.
    unmapped_mouths: Vec<String>,
    element_extended: bool,
    dry_run: bool,
}

/// The (scene frame, shape) of the chosen placements' tracks inside a clip, ascending.
fn track_frames(list: &[Value], chosen: &[usize], (a, b): (u32, u32)) -> Vec<(u32, MouthShape)> {
    let mut out = Vec::new();
    for i in chosen {
        let p = &list[*i];
        let Some(t) = track(p) else { continue };
        let s = span_of(p);
        let len = usize::try_from(s.length()).unwrap_or(0);
        let m = letters(t, len);
        for f in s.start.max(a)..=s.stop.min(b) {
            let c = m.get(usize::try_from(f - s.start).unwrap_or(0)).copied().unwrap_or('X');
            out.push((f, shape_of(c).unwrap_or(MouthShape::X)));
        }
    }
    out.sort_by_key(|(f, _)| *f);
    out
}

/// What an apply writes.
#[derive(Debug, Default)]
struct Plan {
    after: Vec<Option<u32>>,
    written: usize,
    skipped: Vec<u32>,
    conflicts: Vec<u32>,
    unmapped: BTreeSet<char>,
    runs: Vec<(u32, u32, Option<Id>)>,
}

/// 07 §10.9 over a column: each frame receives the drawing of its mouth, by the policy and the unmapped option.
fn plan(
    col: &mut Column,
    frames: &[(u32, MouthShape)],
    map: &[Option<Id>; 8],
    policy: Overwrite,
    unmapped: Unmapped,
) -> Plan {
    let mut out = Plan { after: col.frames.clone(), ..Plan::default() };
    for (f, s) in frames {
        let target: Option<Id> = match (&map[slot(*s)], unmapped) {
            (Some(d), _) => Some(d.clone()),
            (None, u) => {
                out.unmapped.insert(letter(*s));
                match u {
                    Unmapped::Keep => continue,
                    Unmapped::Empty => None,
                    Unmapped::Rest => map[REST].clone(),
                }
            }
        };
        let i = usize::try_from(*f - 1).unwrap_or(0);
        let occupied = out.after.get(i).copied().flatten().is_some();
        match policy {
            Overwrite::EmptyOnly if occupied => {
                out.skipped.push(*f);
                continue;
            }
            Overwrite::FailIfOccupied if occupied => out.conflicts.push(*f),
            _ => {}
        }
        if out.after.len() <= i {
            out.after.resize(i + 1, None);
        }
        out.after[i] = target.as_ref().map(|d| col.intern(d));
        out.written += 1;
        match out.runs.last_mut() {
            Some((start, len, d)) if *start + *len == *f && *d == target => *len += 1,
            _ => out.runs.push((*f, 1, target)),
        }
    }
    if !out.conflicts.is_empty() {
        out.after.clone_from(&col.frames);
    }
    out
}

/// Everything `lipsync.apply` does but staging: the placements, the mouth element, the mapping, the plan. Shared by
/// the precheck (availability = the handler's refusals, ruling O-24).
struct Prepared {
    sound: Id,
    element: Id,
    col: Column,
    plan: Plan,
    span: (u32, u32),
    ids: [Option<Id>; 8],
    auto_reapply: bool,
    extended: bool,
}

fn prepare_apply(cx: &Cx, p: &ApplyParams) -> Result<Prepared, CommandError> {
    let (a, b) = clip(p.start_frame, p.end_frame)?;
    let (ps, chosen) = match (p.placement_id.as_deref(), p.sound_element_id.as_deref()) {
        (Some(r), _) => {
            let (e, id) = find_placement(cx, r, "/placementId")?;
            let ps = Placements::read(cx, &e)?;
            let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(r, "/placementId"))?;
            (ps, vec![i])
        }
        (None, Some(r)) => {
            let e = sound_element(cx, r, "/soundElementId")?;
            let ps = Placements::read(cx, &e)?;
            let all = (0..ps.list.len()).collect();
            (ps, all)
        }
        (None, None) => {
            return Err(invalid(
                "/soundElementId",
                "name a sound element (soundElementId) or a placement (placementId)",
            ));
        }
    };
    let (element, bank) = mouth_element(cx, &ps.element, &p.drawing_element_id, "/drawingElementId")?;
    let missing = chosen.iter().any(|i| track(&ps.list[*i]).is_none());
    if (p.placement_id.is_some() && missing) || chosen.iter().all(|i| track(&ps.list[*i]).is_none()) {
        return Err(no_track(
            "no lip-sync track to apply: detection is not available yet, write a track with lipsync.track.set",
            json!({ "placementId": p.placement_id, "elementId": ps.element.as_str(),
                    "detectIfMissing": p.detect_if_missing }),
        ));
    }
    let frames = track_frames(&ps.list, &chosen, (a, b));
    let (Some(first), Some(last)) = (frames.first(), frames.last()) else {
        return Err(no_track(
            format!("no frame of the placements' tracks lies in frames {a}-{b}"),
            json!({ "elementId": ps.element.as_str(), "startFrame": a, "endFrame": b }),
        ));
    };
    let span = (first.0, last.0);
    let doc = cx.document()?;
    let mappings = stored_mappings(doc, &ps.element)?;
    let base = resolve(doc, &mappings, &element, &bank, false);
    let ids = match &p.mapping {
        Some(m) => m.merge(cx, base.ids.clone(), &bank, &element, "/mapping")?,
        None => base.ids.clone(),
    };
    let mut budget = Budget::new("lipsync.apply");
    let mut col = Column::read(doc, &element, &mut budget)?;
    budget.spend(frames.len())?;
    let plan = plan(&mut col, &frames, &ids, p.overwrite, p.unmapped);
    if !plan.conflicts.is_empty() && !p.dry_run {
        return Err(err(
            "lipsync.conflict",
            format!("{} frames of the span are occupied (failIfOccupied)", plan.conflicts.len()),
            json!({ "frames": plan.conflicts, "drawingElementId": element.as_str() }),
        ));
    }
    let extended = plan.after.len() > col.frames.len();
    Ok(Prepared { sound: ps.element, element, col, plan, span, ids, auto_reapply: base.auto_reapply, extended })
}

/// `lipsync.apply`'s precheck: the handler's checks.
///
/// # Errors
/// The state refusals of [`prepare_apply`]: `lipsync.noTrack`, `lipsync.conflict`.
pub(crate) fn precheck_apply(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<ApplyParams>(v.clone()) else { return Ok(()) };
    match prepare_apply(cx, &p) {
        Err(e) if e.code == "lipsync.noTrack" || e.code == "lipsync.conflict" => Err(e),
        _ => Ok(()),
    }
}

#[command(
    id = "lipsync.apply",
    precheck = precheck_apply,
    kind = action,
    label = "Apply lip-sync",
    scopes = [edit],
    undo = "Apply Lip-sync",
    needs_project,
    example(title = "Apply Dialogue's track to Bob", params = r#"{"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\"", "overwrite": "replace"}"#),
    example(title = "What applying to empty cells only would write", params = r#"{"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\"", "overwrite": "emptyOnly", "dryRun": true}"#),
    gui = "The lip-sync panel: Apply; the modify lip-sync mapping form's OK (07 §10.7, §10.8; M8 C8.2b)",
)]
pub(crate) fn lipsync_apply(cx: &mut Cx, p: ApplyParams) -> Result<ApplyResult, CommandError> {
    let prep = prepare_apply(cx, &p)?;
    let doc = cx.document()?.clone();
    let exposures = prep
        .plan
        .runs
        .iter()
        .map(|(start, length, d)| Exposure {
            start_frame: *start,
            length: *length,
            drawing: d.as_ref().and_then(|d| doc.drawing(d)).map(|x| x.name().clone()),
        })
        .collect();
    if prep.plan.conflicts.is_empty() {
        let mut changes = Changes::default();
        let mut out: Vec<CellChange> = Vec::new();
        super::timing::write_cells(cx, &prep.col, &prep.plan.after, &mut changes, &mut out)?;
        if p.store_mapping {
            let next = upsert(
                stored_mappings(&doc, &prep.sound)?,
                entry_json(&prep.element, &prep.ids, prep.auto_reapply),
                &prep.element,
            );
            changes.push(EntryKey::Element(prep.sound.clone()), sound_ops(&doc, &prep.sound, None, Some(&next))?);
        }
        changes.stage(cx)?;
        emit_cells(cx, &out)?;
    }
    Ok(ApplyResult {
        drawing_element_id: prep.element.as_str().to_owned(),
        span: SpanResult { start_frame: prep.span.0, end_frame: prep.span.1 },
        exposures,
        frames_written: if prep.plan.conflicts.is_empty() { prep.plan.written } else { 0 },
        frames_skipped: prep.plan.skipped,
        conflicts: prep.plan.conflicts,
        unmapped_mouths: prep.plan.unmapped.iter().map(char::to_string).collect(),
        element_extended: prep.extended,
        dry_run: p.dry_run,
    })
}

// ----- events --------------------------------------------------------------------------------------------------------------

/// `lipsync.track.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrackChanged {
    placement_id: String,
    element_id: String,
    /// The track's source; `null` when it was removed.
    source: Option<String>,
}

#[command(
    id = "lipsync.track.changed",
    kind = event,
    label = "Lip-sync track changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn lipsync_track_changed(_cx: &mut Cx, _p: NoParams) -> Result<TrackChanged, CommandError> {
    Err(event_not_invocable("lipsync.track.changed"))
}

/// `lipsync.track.stale` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrackStale {
    placement_id: String,
}

#[command(
    id = "lipsync.track.stale",
    kind = event,
    label = "Lip-sync track stale",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn lipsync_track_stale(_cx: &mut Cx, _p: NoParams) -> Result<TrackStale, CommandError> {
    Err(event_not_invocable("lipsync.track.stale"))
}

/// A sound element's placements by id, in stored order, and its streamed flag.
fn placements_of(doc: &Document, id: &Id) -> Option<(Vec<(String, Value)>, Value)> {
    let j = doc.entry_raw_json(&EntryKey::Element(id.clone())).ok()?;
    let list = j.get("placements").and_then(Value::as_array)?.iter().map(|p| (id_of(p), p.clone())).collect();
    Some((list, j.get("streamed").cloned().unwrap_or(Value::Null)))
}

/// The track's content an edit changes (the timing snapshot is not content: a move shifts it).
fn track_content(p: &Value) -> Option<(Value, Value, Value, Value)> {
    let t = track(p)?;
    let f = |k: &str| t.get(k).cloned().unwrap_or(Value::Null);
    Some((f("mouths"), f("manual"), f("labels"), f("source")))
}

/// The events a commit's changes derive (design note 4 §4), as `fx.changed` does: for every sound element present
/// before and after whose entry a change touched (every sound element when the frame rate changed),
/// `sound.element.changed` when its placements or streamed flag differ; per placement whose track content differs,
/// `lipsync.track.changed`; per placement whose track was fresh and is stale after, `lipsync.track.stale`. Undo, redo
/// and generic patches commit here too.
pub(crate) fn changed_events(
    changes: &[crate::types::ChangeRecord],
    before: &Document,
    after: &Document,
) -> Vec<(&'static str, Value)> {
    let (rate_b, rate_a) = (fps(before), fps(after));
    let mut elements: Vec<Id> = Vec::new();
    if rate_b.to_bits() == rate_a.to_bits() {
        for c in changes {
            let Some(l) = after.locate(&c.id).or_else(|| before.locate(&c.id)) else { continue };
            if let EntryKey::Element(id) = &l.entry
                && !elements.contains(id)
            {
                elements.push(id.clone());
            }
        }
    } else {
        elements = after.elements().map(|e| e.id().clone()).collect();
    }
    let mut out = Vec::new();
    for id in elements {
        let sound = |d: &Document| d.element(&id).is_some_and(|e| *e.element_type() == ElementType::Sound);
        if !sound(before) || !sound(after) {
            continue;
        }
        let (Some((pb, sb)), Some((pa, sa))) = (placements_of(before, &id), placements_of(after, &id)) else {
            continue;
        };
        let old: BTreeMap<&str, &Value> = pb.iter().map(|(k, v)| (k.as_str(), v)).collect();
        let new: BTreeMap<&str, &Value> = pa.iter().map(|(k, v)| (k.as_str(), v)).collect();
        let mut changed: Vec<String> = Vec::new();
        let mut tracks = Vec::new();
        let mut stale = Vec::new();
        for (k, v) in &pa {
            let was = old.get(k.as_str()).copied();
            if was != Some(v) {
                changed.push(k.clone());
            }
            if was.and_then(track_content) != track_content(v) {
                let source = track(v).and_then(|t| t.get("source")).and_then(Value::as_str).map(str::to_owned);
                tracks.push(json!({ "placementId": k, "elementId": id.as_str(), "source": source }));
            }
            if let Some(w) = was
                && track(w).is_some()
                && !sm::track_stale(w, rate_b)
                && track(v).is_some()
                && sm::track_stale(v, rate_a)
            {
                stale.push(json!({ "placementId": k }));
            }
        }
        for (k, v) in &pb {
            if !new.contains_key(k.as_str()) {
                changed.push(k.clone());
                if track(v).is_some() {
                    tracks.push(json!({ "placementId": k, "elementId": id.as_str(), "source": null }));
                }
            }
        }
        if !changed.is_empty() || sb != sa {
            out.push(("sound.element.changed", json!({ "elementId": id.as_str(), "placementIds": changed })));
        }
        out.extend(tracks.into_iter().map(|t| ("lipsync.track.changed", t)));
        out.extend(stale.into_iter().map(|t| ("lipsync.track.stale", t)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_ranges_merge_and_round_trip() {
        let t = json!({"manual": [{"from": 2, "to": 3}, {"from": 4, "to": 4}, {"from": 7, "to": 9}]});
        let flags = manual_flags(&t, 8);
        assert_eq!(flags, vec![false, true, true, true, false, false, true, true]);
        assert_eq!(manual_ranges(&flags), vec![json!({"from": 2, "to": 4}), json!({"from": 7, "to": 8})]);
    }

    #[test]
    fn letters_write_and_mark() {
        let mut t = json!({"mouths": "XXXX", "manual": []});
        write_letters(&mut t, 6, 1, &['A', 'B'], true);
        assert_eq!(t["mouths"], json!("XABXXX"));
        assert_eq!(t["manual"], json!([{"from": 2, "to": 3}]));
        write_letters(&mut t, 6, 5, &['C', 'D'], false);
        assert_eq!(t["mouths"], json!("XABXXC"), "letters past the track are dropped");
    }

    #[test]
    fn shapes_round_trip() {
        for s in SHAPES {
            assert_eq!(shape_of(letter(s)), Some(s));
            assert_eq!(SHAPES[slot(s)], s);
        }
        assert_eq!(shape_of('H'), None);
    }
}
