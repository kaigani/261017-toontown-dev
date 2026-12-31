//! The sound commands that edit and read placements without decoding audio (07 §15.2; M8 C8.1a, design note 2
//! `reviews/M8-design-sound-kernel.md`): `sound.placement.*` but `add`, `sound.range.*`, `sound.envelope.*`,
//! `sound.fade.apply`, `sound.element.streamed.set`, the per-user switches and `sound.settings.get`,
//! `sound.recent.list`, the editor's `sound.editor.*`, and the event `sound.element.changed`.
//!
//! Every edit reads and writes through [`Placements`], so while the sound element editor is open on an element its
//! edits act on the editor's working copy and are committed by `sound.editor.close {commit: true}` (07 §15.1).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_audio::timing::{MAX_FRAMES, Span};
use tt_model::entities::element::ElementType;
use tt_model::id::Id;
use tt_model::types::ObjectType;
use tt_registry::{CommandError, command};

use super::common::{NoParams, event_not_invocable};
use super::sound_model::{
    self as sm, MAX_ENVELOPE_POINTS, MAX_LOOPS, OnOverlap, Placements, find_placement, fps, id_of, out_of_range,
    placement_json, set_span, sound_element, span_of,
};
use super::timing::err;
use crate::audio::{PLAYBACK_SETTING, SCRUBBING_SETTING, WAVEFORMS_SETTING};
use crate::cx::{Cx, Effect, SettingsChange};

// ----- shared parameter shapes -------------------------------------------------------------------------------------------

/// `"natural"`: the stop frame at the natural end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Natural {
    /// The natural end (07 §1.2).
    Natural,
}

/// A stop frame or `"natural"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum StopParam {
    /// A frame.
    Frame(i64),
    /// The natural end.
    Named(Natural),
}

/// `{placementId}`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PlacementParams {
    /// The placement.
    placement_id: String,
}

/// `{}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Empty {}

/// The asset's duration when its file has been read; `None` for a missing asset (its placements keep their timing and
/// may be shortened, never lengthened past what they hold, 07 §9.8).
fn duration_of(cx: &Cx, asset: &str) -> Option<f64> {
    cx.session().audio.assets.get(asset).map(|i| i.duration)
}

/// The largest out-point a placement may take: the asset's duration, or for a missing asset its present out-point.
fn out_bound(cx: &Cx, p: &Value) -> f64 {
    duration_of(cx, &sm::asset_of(p)).unwrap_or_else(|| span_of(p).out_point)
}

/// A frame parameter as a scene frame.
fn frame_param(v: i64, pointer: &str) -> Result<u32, CommandError> {
    u32::try_from(v).ok().filter(|f| (1..=MAX_FRAMES).contains(f)).ok_or_else(|| {
        out_of_range(
            pointer,
            format!("frame {v} is outside 1-{MAX_FRAMES}"),
            json!({ "minimum": 1, "maximum": MAX_FRAMES }),
        )
    })
}

/// The first frame of the next placement after index `i`, minus one (the stop frame's upper bound by neighbour).
fn before_next(list: &[Value], i: usize) -> u32 {
    list.get(i + 1).map_or(MAX_FRAMES, |n| span_of(n).start.saturating_sub(1))
}

/// A new id for a placement.
fn new_placement_id(cx: &mut Cx) -> Result<String, CommandError> {
    Ok(cx.new_id(ObjectType::SoundPlacement)?.as_str().to_owned())
}

/// Ids for pieces made inside a helper that cannot borrow the context.
fn reserve_ids(cx: &mut Cx, n: usize) -> Result<Vec<String>, CommandError> {
    (0..n).map(|_| new_placement_id(cx)).collect()
}

/// A supplier of reserved ids.
fn supplier(ids: Vec<String>) -> impl FnMut() -> Result<String, CommandError> {
    let mut it = ids.into_iter();
    move || it.next().ok_or_else(|| super::timing::internal("ran out of reserved placement ids"))
}

/// The placements of the element a placement belongs to, checked editable, and the placement's index.
fn open_placement(cx: &Cx, r: &str, pointer: &str) -> Result<(Placements, usize), CommandError> {
    let (element, id) = find_placement(cx, r, pointer)?;
    sm::editable(cx.document()?, &element)?;
    let ps = Placements::read(cx, &element)?;
    let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(r, pointer))?;
    Ok((ps, i))
}

/// The timing rules of 07 line 76 when in, out or loops change: the stop frame follows the natural end if it was there,
/// else is clamped to it, then to the frame before the next placement. Answers the new span and whether it was
/// clamped.
fn retime(
    old: &Span,
    next: Span,
    explicit_stop: Option<StopParam>,
    limit: u32,
    fps: f64,
) -> Result<(Span, bool), CommandError> {
    let natural = next.natural_end(fps).ok_or_else(|| {
        out_of_range(
            "/outPoint",
            format!("the placement would pass the last frame {MAX_FRAMES}"),
            json!({ "maximum": MAX_FRAMES }),
        )
    })?;
    let cap = natural.min(limit);
    let (stop, clamped) = match explicit_stop {
        Some(StopParam::Named(Natural::Natural)) => (cap, natural > limit),
        Some(StopParam::Frame(v)) => {
            let f = frame_param(v, "/stopFrame")?;
            if f < next.start || f > cap {
                return Err(out_of_range(
                    "/stopFrame",
                    format!("the stop frame must lie in {}-{cap}", next.start),
                    json!({ "minimum": next.start, "maximum": cap }),
                ));
            }
            (f, false)
        }
        None => {
            let old_natural = old.natural_end(fps);
            let want = if old_natural == Some(old.stop) { natural } else { old.stop.min(natural) };
            (want.min(limit), want > limit || (old_natural != Some(old.stop) && old.stop > natural))
        }
    };
    if stop < next.start {
        return Err(sm::overlap(&[]));
    }
    Ok((Span { stop, ..next }, clamped))
}

/// Checks in and out points (07 §1.2: `0 <= in < out <= duration`).
fn check_points(in_point: f64, out_point: f64, bound: f64) -> Result<(), CommandError> {
    if !in_point.is_finite() || in_point < 0.0 {
        return Err(out_of_range("/inPoint", "the in-point must be 0 or more", json!({ "minimum": 0 })));
    }
    if !out_point.is_finite() || out_point > bound + 1e-9 {
        return Err(out_of_range(
            "/outPoint",
            format!("the out-point must not pass the sound's {bound:.3} s"),
            json!({ "maximum": bound }),
        ));
    }
    if in_point >= out_point {
        return Err(out_of_range(
            "/inPoint",
            "the in-point must come before the out-point",
            json!({ "exclusiveMaximum": out_point }),
        ));
    }
    Ok(())
}

// ----- prechecks (availability = handlers; ruling O-24) --------------------------------------------------------------------

/// The sound element a sound command's parameters name (`placementId`, the editor's copy first, or `elementId`);
/// `None` when they name none, which the handler refuses as a parameter.
fn named_element(cx: &Cx, v: &Value) -> Option<Id> {
    if let Some(r) = v.get("placementId").and_then(Value::as_str) {
        return find_placement(cx, r, "/placementId").ok().map(|(e, _)| e);
    }
    let r = v.get("elementId").and_then(Value::as_str)?;
    sound_element(cx, r, "/elementId").ok()
}

/// The sound edits' precheck: a locked sound element plays but cannot be edited (07 line 252).
///
/// # Errors
/// `element.locked`.
pub(crate) fn precheck_editable(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    match named_element(cx, v) {
        Some(e) => sm::editable(cx.document()?, &e),
        None => Ok(()),
    }
}

/// `sound.editor.open`'s precheck: Edit Sound is enabled only when a sound element is selected (07 line 370). An element
/// of another type is refused here, as the handler refuses it, so the GUI's references (the main menu's Edit Sound
/// completed with the current element, the palette's) show it disabled; an element that does not exist stays the
/// handler's (a caller's parameter).
///
/// # Errors
/// `sound.notSoundElement`.
pub(crate) fn precheck_editor_open(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Some(r) = v.get("elementId").and_then(Value::as_str) else { return Ok(()) };
    match sound_element(cx, r, "/elementId") {
        Err(e) if e.code == "sound.notSoundElement" => Err(e),
        _ => Ok(()),
    }
}

/// `sound.editorDirty` (SI-288): an asks-user refusal (ruling H-9). Edit Sound stays enabled while the editor holds
/// edits of another element (availability reads no precheck for it); the handler refuses, and the window asks Commit,
/// Discard or Cancel before it opens the editor again (`desktop/src/soundEditor/soundFlows.ts`).
fn editor_dirty(element: &str) -> CommandError {
    err(
        "sound.editorDirty",
        "the sound element editor holds edits of another element: close it first (commit or discard)",
        json!({ "elementId": element, "needs_confirmation": { "reason": "sound.editorDirty" } }),
    )
}

/// The editor commands' precheck: the editor is open.
///
/// # Errors
/// `sound.editorNotOpen`.
pub(crate) fn precheck_editor(cx: &Cx, _v: &Value) -> Result<(), CommandError> {
    cx.session().audio.editor.as_ref().map(|_| ()).ok_or_else(editor_not_open)
}

/// `sound.editor.close`'s precheck: the editor is open, and a commit of edits needs its element editable.
///
/// # Errors
/// `sound.editorNotOpen`; `element.locked`.
pub(crate) fn precheck_editor_close(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    precheck_editor(cx, v)?;
    let commit = v.get("commit").and_then(Value::as_bool).unwrap_or(false);
    let Some(ed) = cx.session().audio.editor.as_ref().filter(|e| commit && e.dirty) else { return Ok(()) };
    let doc = cx.document()?;
    match Id::parse(&ed.element) {
        Ok(e) if doc.element(&e).is_some_and(|x| *x.element_type() == ElementType::Sound) => sm::editable(doc, &e),
        _ => Err(sm::not_sound(&ed.element, "/commit")),
    }
}

// ----- queries -----------------------------------------------------------------------------------------------------------

/// `sound.placement.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListParams {
    /// One sound element.
    #[serde(default)]
    element_id: Option<String>,
    /// Every sound element of a scene (default the current scene).
    #[serde(default)]
    scene_id: Option<String>,
}

/// `{placements, streamed?}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ListResult {
    /// 07 §15.4 `Placement`s, by element in column order, then by start frame.
    placements: Vec<Value>,
    /// With `elementId`: the element's streamed flag (07 §9.2's Streamed field; the editor's copy while it is open).
    #[serde(skip_serializing_if = "Option::is_none")]
    streamed: Option<bool>,
}

#[command(
    id = "sound.placement.list",
    kind = query,
    label = "List sound placements",
    scopes = [read],
    needs_project,
    example(title = "Every placement of the current scene", params = "{}"),
    example(title = "The placements of Dialogue", params = r#"{"elementId": "scene:\"Intro\"/element:\"Dialogue\""}"#),
    gui = "The sound element editor reads its element's placements and streamed flag (M8 C8.1b, design note 6)",
)]
pub(crate) fn sound_placement_list(cx: &mut Cx, p: ListParams) -> Result<ListResult, CommandError> {
    let doc = cx.document()?.clone();
    let rate = fps(&doc);
    let elements: Vec<Id> = match p.element_id.as_deref() {
        Some(r) => vec![sound_element(cx, r, "/elementId")?],
        None => {
            let scene = super::timing::scene_id(cx, p.scene_id.as_deref())?;
            let sc = doc.scene(&scene).ok_or_else(|| super::timing::internal("the scene does not exist"))?;
            sc.column_order()
                .iter()
                .filter(|e| doc.element(e).is_some_and(|x| *x.element_type() == ElementType::Sound))
                .cloned()
                .collect()
        }
    };
    let mut placements = Vec::new();
    let mut streamed = None;
    for e in &elements {
        let ps = Placements::read(cx, e)?;
        for pl in &ps.list {
            placements.push(placement_json(cx, e, pl, rate));
        }
        if p.element_id.is_some() {
            streamed = Some(ps.streamed);
        }
    }
    Ok(ListResult { placements, streamed })
}

#[command(
    id = "sound.placement.get",
    kind = query,
    label = "Get a sound placement",
    scopes = [read],
    needs_project,
    example(title = "The first placement of Dialogue", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1"}"#),
    agent_only = "07 §15.3: an agent's read of one placement's timing, level and envelope",
)]
pub(crate) fn sound_placement_get(cx: &mut Cx, p: PlacementParams) -> Result<Value, CommandError> {
    let (element, id) = find_placement(cx, &p.placement_id, "/placementId")?;
    let ps = Placements::read(cx, &element)?;
    let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(&p.placement_id, "/placementId"))?;
    let rate = fps(cx.document()?);
    Ok(placement_json(cx, &element, &ps.list[i], rate))
}

// ----- move, trim, set, split, remove ------------------------------------------------------------------------------------

/// `onOverlap` of `sound.placement.move`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum MoveOverlap {
    /// Refuse (default).
    #[default]
    Reject,
    /// Stop at the neighbour.
    Clamp,
    /// Insert and move later placements.
    InsertShift,
}

/// `sound.placement.move` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct MoveParams {
    /// The placement.
    placement_id: String,
    /// New start frame.
    #[schemars(range(min = 1))]
    start_frame: i64,
    /// What a move onto another placement does.
    #[serde(default)]
    on_overlap: MoveOverlap,
}

/// `{startFrame, stopFrame}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FramesResult {
    start_frame: u32,
    stop_frame: u32,
}

#[command(
    id = "sound.placement.move",
    precheck = precheck_editable,
    kind = action,
    label = "Move sound",
    scopes = [edit],
    undo = "Move Sound",
    needs_project,
    example(title = "Start the first placement of Dialogue at frame 13", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "startFrame": 13}"#),
    gui = "Timeline: drag a sound bar; the sound element editor: drag a placement or its start handle (M8 C8.1b)",
)]
pub(crate) fn sound_placement_move(cx: &mut Cx, p: MoveParams) -> Result<FramesResult, CommandError> {
    let start = frame_param(p.start_frame, "/startFrame")?;
    let (ps, i) = open_placement(cx, &p.placement_id, "/placementId")?;
    let mode = match p.on_overlap {
        MoveOverlap::Reject => OnOverlap::Reject,
        MoveOverlap::Clamp => OnOverlap::Clamp,
        MoveOverlap::InsertShift => OnOverlap::InsertShift,
    };
    let mut others = ps.list.clone();
    let mut moving = others.remove(i);
    let old = span_of(&moving);
    let stop = start.checked_add(old.length() - 1).filter(|s| *s <= MAX_FRAMES).ok_or_else(|| {
        out_of_range(
            "/startFrame",
            format!("the placement would pass frame {MAX_FRAMES}"),
            json!({ "maximum": MAX_FRAMES - (old.length() - 1) }),
        )
    })?;
    set_span(&mut moving, &Span { start, stop, ..old });
    let rate = fps(cx.document()?);
    let ids = reserve_ids(cx, 2)?;
    let (list, span) = sm::place(others, moving, mode, rate, &mut supplier(ids))?;
    Placements { list, ..ps }.write(cx)?;
    Ok(FramesResult { start_frame: span.start, stop_frame: span.stop })
}

/// `sound.placement.trim` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TrimParams {
    /// The placement.
    placement_id: String,
    /// In-point (source seconds).
    #[serde(default)]
    #[schemars(range(min = 0.0))]
    in_point: Option<f64>,
    /// Out-point (source seconds, at most the sound's duration).
    #[serde(default)]
    out_point: Option<f64>,
    /// Truncate at a frame, or `"natural"`.
    #[serde(default)]
    stop_frame: Option<StopParam>,
}

/// `{inPoint, outPoint, startFrame, stopFrame, naturalEndFrame, clamped}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrimResult {
    in_point: f64,
    out_point: f64,
    start_frame: u32,
    stop_frame: u32,
    natural_end_frame: u32,
    /// The stop frame was clamped to the natural end or to the next placement.
    clamped: bool,
}

#[command(
    id = "sound.placement.trim",
    precheck = precheck_editable,
    kind = action,
    label = "Trim sound",
    scopes = [edit],
    undo = "Trim Sound",
    needs_project,
    example(title = "Skip the first quarter second of Dialogue's first placement", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "inPoint": 0.25}"#),
    example(title = "Cut it after frame 6", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "stopFrame": 6}"#),
    gui = "Timeline: drag a sound bar's end; the sound element editor: in, out and stop handles and fields (M8 C8.1b)",
)]
pub(crate) fn sound_placement_trim(cx: &mut Cx, p: TrimParams) -> Result<TrimResult, CommandError> {
    let (mut ps, i) = open_placement(cx, &p.placement_id, "/placementId")?;
    let rate = fps(cx.document()?);
    let old = span_of(&ps.list[i]);
    let in_point = p.in_point.unwrap_or(old.in_point);
    let out_point = p.out_point.unwrap_or(old.out_point);
    check_points(in_point, out_point, out_bound(cx, &ps.list[i]))?;
    let limit = before_next(&ps.list, i);
    let (span, clamped) = retime(&old, Span { in_point, out_point, ..old }, p.stop_frame, limit, rate)?;
    set_span(&mut ps.list[i], &span);
    let natural = span.natural_end(rate).unwrap_or(span.stop);
    ps.write(cx)?;
    Ok(TrimResult {
        in_point,
        out_point,
        start_frame: span.start,
        stop_frame: span.stop,
        natural_end_frame: natural,
        clamped,
    })
}

/// `sound.placement.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SetParams {
    /// The placement.
    placement_id: String,
    /// Repetitions of the kept segment.
    #[serde(default)]
    #[schemars(range(min = 1))]
    loops: Option<i64>,
    /// Gain -50…+50 (gain = 1 + v/100, D2).
    #[serde(default)]
    #[schemars(range(min = -50, max = 50))]
    volume: Option<i64>,
    /// In-point (source seconds).
    #[serde(default)]
    in_point: Option<f64>,
    /// Out-point (source seconds).
    #[serde(default)]
    out_point: Option<f64>,
    /// New start frame (length kept; refused on overlap).
    #[serde(default)]
    start_frame: Option<i64>,
    /// Stop frame, or `"natural"`.
    #[serde(default)]
    stop_frame: Option<StopParam>,
}

#[command(
    id = "sound.placement.set",
    precheck = precheck_editable,
    kind = action,
    label = "Set sound",
    scopes = [edit],
    undo = "Set Sound",
    needs_project,
    example(title = "Loop Dialogue's first placement twice at a lower level", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "loops": 2, "volume": -20}"#),
    gui = "The sound element editor's fields: start and stop frame, in and out time, loop count, volume (M8 C8.1b)",
)]
pub(crate) fn sound_placement_set(cx: &mut Cx, p: SetParams) -> Result<Value, CommandError> {
    let (mut ps, i) = open_placement(cx, &p.placement_id, "/placementId")?;
    let rate = fps(cx.document()?);
    let old = span_of(&ps.list[i]);
    // The placement is found again by its id after a move re-sorts the list (C81A-R1S-06).
    let moving_id = id_of(&ps.list[i]);
    let loops = match p.loops {
        Some(v) => u32::try_from(v).ok().filter(|l| (1..=MAX_LOOPS).contains(l)).ok_or_else(|| {
            out_of_range("/loops", format!("loops lie in 1-{MAX_LOOPS}"), json!({ "minimum": 1, "maximum": MAX_LOOPS }))
        })?,
        None => old.loops,
    };
    if let Some(v) = p.volume
        && !(-50..=50).contains(&v)
    {
        return Err(out_of_range("/volume", "volume lies in -50 to 50", json!({ "minimum": -50, "maximum": 50 })));
    }
    let in_point = p.in_point.unwrap_or(old.in_point);
    let out_point = p.out_point.unwrap_or(old.out_point);
    check_points(in_point, out_point, out_bound(cx, &ps.list[i]))?;
    // A new start moves the placement first (length kept), then the timing rules apply at the new place.
    let mut base = old;
    if let Some(v) = p.start_frame {
        let start = frame_param(v, "/startFrame")?;
        let stop = start.checked_add(old.length() - 1).filter(|s| *s <= MAX_FRAMES).ok_or_else(|| {
            out_of_range(
                "/startFrame",
                format!("the placement would pass frame {MAX_FRAMES}"),
                json!({ "maximum": MAX_FRAMES }),
            )
        })?;
        base = Span { start, stop, ..old };
        let mut others = ps.list.clone();
        let mut moving = others.remove(i);
        set_span(&mut moving, &base);
        let (list, _) = sm::place(others, moving, OnOverlap::Reject, rate, &mut supplier(Vec::new()))?;
        ps.list = list;
    }
    let i = ps.index_of(&moving_id).ok_or_else(|| sm::no_placement(&p.placement_id, "/placementId"))?;
    let limit = before_next(&ps.list, i);
    let (span, _) = retime(&base, Span { in_point, out_point, loops, ..base }, p.stop_frame, limit, rate)?;
    set_span(&mut ps.list[i], &span);
    if let Some(v) = p.volume
        && let Some(m) = ps.list[i].as_object_mut()
    {
        m.insert("volume".into(), json!(v));
    }
    let element = ps.element.clone();
    let after = ps.list[i].clone();
    ps.write(cx)?;
    Ok(placement_json(cx, &element, &after, rate))
}

/// `sound.placement.split` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SplitParams {
    /// The placement.
    placement_id: String,
    /// The first frame of the second part.
    frame: i64,
}

/// `{firstPlacementId, secondPlacementId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SplitResult {
    first_placement_id: String,
    second_placement_id: String,
    /// A third placement when the cut falls inside one of several loops (SI-287).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    also_created: Vec<String>,
}

#[command(
    id = "sound.placement.split",
    precheck = precheck_editable,
    kind = action,
    label = "Split sound",
    scopes = [edit],
    undo = "Split Sound",
    needs_project,
    example(title = "Split Dialogue's first placement at frame 5", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "frame": 5}"#),
    gui = "Timeline cell context menu: Sound › Split Sound (04 §11.12; M5 binding)",
)]
pub(crate) fn sound_placement_split(cx: &mut Cx, p: SplitParams) -> Result<SplitResult, CommandError> {
    let at = frame_param(p.frame, "/frame")?;
    let (mut ps, i) = open_placement(cx, &p.placement_id, "/placementId")?;
    let rate = fps(cx.document()?);
    let ids = reserve_ids(cx, 2)?;
    let (head, tails) = sm::split_value(&ps.list[i], at, rate, &mut supplier(ids))?;
    let first = id_of(&head);
    let mut tail_ids: Vec<String> = tails.iter().map(id_of).collect();
    ps.list.splice(i..=i, std::iter::once(head).chain(tails));
    ps.write(cx)?;
    let second = tail_ids.remove(0);
    Ok(SplitResult { first_placement_id: first, second_placement_id: second, also_created: tail_ids })
}

#[command(
    id = "sound.placement.remove",
    precheck = precheck_editable,
    kind = action,
    label = "Remove sound",
    scopes = [edit],
    undo = "Remove Sound",
    needs_project,
    example(title = "Remove Dialogue's first placement", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1"}"#),
    gui = "Timeline: Delete with a sound bar selected; Exposure Sheet sound cell: Delete Sound; the sound element editor: Delete (M8 C8.1b)",
)]
pub(crate) fn sound_placement_remove(cx: &mut Cx, p: PlacementParams) -> Result<Empty, CommandError> {
    let (mut ps, i) = open_placement(cx, &p.placement_id, "/placementId")?;
    ps.list.remove(i);
    ps.write(cx)?;
    Ok(Empty {})
}

// ----- frame ranges --------------------------------------------------------------------------------------------------------

/// `sound.range.delete` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RangeDeleteParams {
    /// The sound element.
    element_id: String,
    /// First frame emptied.
    start_frame: i64,
    /// Last frame emptied.
    end_frame: i64,
    /// Move later placements earlier by the range's length.
    #[serde(default)]
    close_gap: bool,
}

/// `{removedPlacementIds, createdPlacementIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RangeDeleteResult {
    removed_placement_ids: Vec<String>,
    created_placement_ids: Vec<String>,
}

/// What [`delete_range`] answers: the placements to store, the ids removed and the ids created.
pub(crate) type RangeDeleted = (Vec<Value>, Vec<String>, Vec<String>);

/// Empties frames `[a, b]` of a list of placements (07 line 282): a placement inside goes, one that crosses keeps the
/// part before (same id) and gets new placements for the part after, playing the same audio at the same frames; with
/// `close_gap`, everything after `b` moves earlier by the range's length.
pub(crate) fn delete_range(
    list: Vec<Value>,
    a: u32,
    b: u32,
    close_gap: bool,
    rate: f64,
    ids: &mut dyn FnMut() -> Result<String, CommandError>,
) -> Result<RangeDeleted, CommandError> {
    let (mut removed, mut created, mut out) = (Vec::new(), Vec::new(), Vec::new());
    for pl in list {
        let s = span_of(&pl);
        if s.stop < a || s.start > b {
            out.push(pl);
            continue;
        }
        let mut kept_head = false;
        if s.start < a {
            let mut head = pl.clone();
            let len = usize::try_from(a - s.start).unwrap_or(0);
            if let Some(m) = head.as_object_mut() {
                m.insert("stopFrame".into(), json!(a - 1));
            }
            if let Some(t) = head.get_mut("mouthTrack").filter(|t| t.is_object()) {
                sm::resize_track(t, len);
            }
            out.push(head);
            kept_head = true;
        }
        if s.stop > b {
            let (_, tails) = sm::split_value(&pl, b + 1, rate, ids)?;
            created.extend(tails.iter().map(id_of));
            out.extend(tails);
        }
        if !kept_head {
            removed.push(id_of(&pl));
        }
    }
    if close_gap {
        let n = b - a + 1;
        for pl in &mut out {
            let s = span_of(pl);
            if s.start > b {
                set_span(pl, &Span { start: s.start - n, stop: s.stop - n, ..s });
            }
        }
    }
    out.sort_by_key(|p| span_of(p).start);
    Ok((out, removed, created))
}

#[command(
    id = "sound.range.delete",
    precheck = precheck_editable,
    kind = action,
    label = "Delete sound frames",
    scopes = [edit],
    undo = "Delete Sound Frames",
    needs_project,
    example(title = "Empty frames 3 to 4 of Dialogue", params = r#"{"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "startFrame": 3, "endFrame": 4}"#),
    agent_only = "07 §15.1: the explicit-target form; the window's Delete on a sound column's cells sends edit.delete, which empties the frames by the same rule (M8 C8.1b)",
)]
pub(crate) fn sound_range_delete(cx: &mut Cx, p: RangeDeleteParams) -> Result<RangeDeleteResult, CommandError> {
    let a = frame_param(p.start_frame, "/startFrame")?;
    let b = frame_param(p.end_frame, "/endFrame")?;
    if b < a {
        return Err(out_of_range("/endFrame", "the end frame is before the start frame", json!({ "minimum": a })));
    }
    let element = sound_element(cx, &p.element_id, "/elementId")?;
    let (removed, created) = empty_frames(cx, &element, a, b, p.close_gap)?;
    Ok(RangeDeleteResult { removed_placement_ids: removed, created_placement_ids: created })
}

/// Empties frames `a..=b` of a sound element (07 §7.2's Delete: a placement crossing the range is split around it),
/// closing the gap when asked: `sound.range.delete` and the cell selection's Delete on a sound column (`edit.delete`,
/// M8 C8.1b) both use it. The removed and the created placements.
///
/// # Errors
/// `element.locked` and the placement writes' errors.
pub(crate) fn empty_frames(
    cx: &mut Cx,
    element: &Id,
    a: u32,
    b: u32,
    close_gap: bool,
) -> Result<(Vec<String>, Vec<String>), CommandError> {
    sm::editable(cx.document()?, element)?;
    let ps = Placements::read(cx, element)?;
    let crossing = ps
        .list
        .iter()
        .filter(|v| {
            let s = span_of(v);
            s.start <= b && s.stop > b
        })
        .count();
    let rate = fps(cx.document()?);
    let ids = reserve_ids(cx, crossing * 2)?;
    let (list, removed, created) = delete_range(ps.list.clone(), a, b, close_gap, rate, &mut supplier(ids))?;
    Placements { list, ..ps }.write(cx)?;
    Ok((removed, created))
}

/// `mode` of `sound.range.select`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RangeMode {
    /// The whole placement.
    #[default]
    Whole,
    /// From its start to the frame.
    FromStart,
    /// From the frame to its stop.
    ToEnd,
}

/// The frames a sound clip extent selects (07 §7.2; one rule for `sound.range.select` and `cell.select`'s sound
/// extents): the whole placement, its start to `frame`, or `frame` to its stop; `frame` is clamped into the placement.
pub(crate) fn clip_extent(s: &Span, mode: RangeMode, frame: u32) -> (u32, u32) {
    let f = frame.clamp(s.start, s.stop);
    match mode {
        RangeMode::Whole => (s.start, s.stop),
        RangeMode::FromStart => (s.start, f),
        RangeMode::ToEnd => (f, s.stop),
    }
}

/// The placement of a sound element under a frame.
pub(crate) fn placement_at(cx: &Cx, element: &Id, frame: u32) -> Result<Option<Span>, CommandError> {
    let ps = Placements::read(cx, element)?;
    Ok(ps.list.iter().map(span_of).find(|s| s.start <= frame && frame <= s.stop))
}

/// `sound.range.select` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RangeSelectParams {
    /// The placement.
    placement_id: String,
    /// Whole, from start, to end.
    #[serde(default)]
    mode: RangeMode,
    /// The frame (default the current frame).
    #[serde(default)]
    frame: Option<i64>,
}

/// `{elementId, startFrame, endFrame}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RangeSelectResult {
    element_id: String,
    start_frame: u32,
    end_frame: u32,
}

#[command(
    id = "sound.range.select",
    kind = ui,
    label = "Select sound frames",
    scopes = [ui],
    needs_project,
    example(title = "Select the whole first placement of Dialogue", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1"}"#),
    gui = "Exposure Sheet sound cell context menu: Select Whole Sound, Select to Sound Start, Select to Sound End (M8 C8.1b)",
)]
pub(crate) fn sound_range_select(cx: &mut Cx, p: RangeSelectParams) -> Result<RangeSelectResult, CommandError> {
    let (element, id) = find_placement(cx, &p.placement_id, "/placementId")?;
    let ps = Placements::read(cx, &element)?;
    let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(&p.placement_id, "/placementId"))?;
    let frame = match p.frame {
        Some(v) => frame_param(v, "/frame")?,
        None => cx.app().frame,
    };
    let (a, b) = clip_extent(&span_of(&ps.list[i]), p.mode, frame);
    super::cell::select_cells(cx, std::slice::from_ref(&element), a as usize, b as usize, false)?;
    Ok(RangeSelectResult { element_id: element.as_str().to_owned(), start_frame: a, end_frame: b })
}

// ----- envelope and fades ------------------------------------------------------------------------------------------------

/// One envelope point as given: `level` sets both channels, `left` and `right` override it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PointIn {
    /// Source time (seconds).
    time: f64,
    /// Both channels' level 0-1.
    #[serde(default)]
    level: Option<f64>,
    /// Left level 0-1.
    #[serde(default)]
    left: Option<f64>,
    /// Right level 0-1.
    #[serde(default)]
    right: Option<f64>,
}

/// One envelope point (07 §9.5).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub(crate) struct Point {
    /// Source time (seconds).
    time: f64,
    /// Left level 0-1.
    left: f64,
    /// Right level 0-1.
    right: f64,
}

/// `{points}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PointsResult {
    points: Vec<Point>,
}

fn points_of(p: &Value) -> Vec<Point> {
    p.get("envelope")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|v| Point {
                    time: v.get("time").and_then(Value::as_f64).unwrap_or(0.0),
                    left: v.get("left").and_then(Value::as_f64).unwrap_or(1.0),
                    right: v.get("right").and_then(Value::as_f64).unwrap_or(1.0),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn store_points(p: &mut Value, points: &[Point]) {
    if let Some(m) = p.as_object_mut() {
        m.insert(
            "envelope".into(),
            Value::Array(points.iter().map(|q| json!({ "time": q.time, "left": q.left, "right": q.right })).collect()),
        );
    }
}

/// The envelope's levels at a source time: linear between points, held before the first and after the last, unity
/// without points (07 line 448).
pub(crate) fn levels_at(points: &[Point], t: f64) -> (f64, f64) {
    let Some(first) = points.first() else { return (1.0, 1.0) };
    if t <= first.time {
        return (first.left, first.right);
    }
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.time {
            let span = b.time - a.time;
            let u = if span > 0.0 { (t - a.time) / span } else { 1.0 };
            return (a.left + (b.left - a.left) * u, a.right + (b.right - a.right) * u);
        }
    }
    points.last().map_or((1.0, 1.0), |l| (l.left, l.right))
}

fn level(v: Option<f64>, pointer: &str) -> Result<Option<f64>, CommandError> {
    match v {
        Some(x) if !x.is_finite() || !(0.0..=1.0).contains(&x) => {
            Err(out_of_range(pointer, "levels lie in 0 to 1", json!({ "minimum": 0, "maximum": 1 })))
        }
        other => Ok(other),
    }
}

/// A point from its parameters, the omitted levels taken from `base`.
fn point_in(q: &PointIn, base: (f64, f64), duration: f64, pointer: &str) -> Result<Point, CommandError> {
    if !q.time.is_finite() || q.time < 0.0 || q.time > duration + 1e-9 {
        return Err(out_of_range(
            &format!("{pointer}/time"),
            format!("envelope times lie within the sound's 0-{duration:.3} s"),
            json!({ "minimum": 0, "maximum": duration }),
        ));
    }
    let l = level(q.level, &format!("{pointer}/level"))?;
    let left = level(q.left, &format!("{pointer}/left"))?.or(l).unwrap_or(base.0);
    let right = level(q.right, &format!("{pointer}/right"))?.or(l).unwrap_or(base.1);
    Ok(Point { time: q.time, left, right })
}

/// The envelope's time bound: the asset's duration, or the placement's out-point for a missing asset.
fn envelope_bound(cx: &Cx, p: &Value) -> f64 {
    out_bound(cx, p).max(span_of(p).out_point)
}

#[command(
    id = "sound.envelope.get",
    kind = query,
    label = "Get a sound envelope",
    scopes = [read],
    needs_project,
    example(title = "Dialogue's first placement's envelope", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1"}"#),
    agent_only = "07 §15.3: an agent's read of the envelope the sound element editor draws",
)]
pub(crate) fn sound_envelope_get(cx: &mut Cx, p: PlacementParams) -> Result<PointsResult, CommandError> {
    let (element, id) = find_placement(cx, &p.placement_id, "/placementId")?;
    let ps = Placements::read(cx, &element)?;
    let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(&p.placement_id, "/placementId"))?;
    Ok(PointsResult { points: points_of(&ps.list[i]) })
}

/// `sound.envelope.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct EnvelopeSetParams {
    /// The placement.
    placement_id: String,
    /// The points (any order; stored sorted by time).
    points: Vec<PointIn>,
}

/// Edits one placement's envelope and stores it.
fn edit_envelope(
    cx: &mut Cx,
    placement: &str,
    f: impl FnOnce(&mut Vec<Point>, f64) -> Result<(), CommandError>,
) -> Result<Vec<Point>, CommandError> {
    let (mut ps, i) = open_placement(cx, placement, "/placementId")?;
    let bound = envelope_bound(cx, &ps.list[i]);
    let mut points = points_of(&ps.list[i]);
    f(&mut points, bound)?;
    if points.len() > MAX_ENVELOPE_POINTS {
        return Err(out_of_range(
            "/points",
            format!("an envelope holds at most {MAX_ENVELOPE_POINTS} points"),
            json!({ "maximum": MAX_ENVELOPE_POINTS }),
        ));
    }
    points.sort_by(|a, b| a.time.total_cmp(&b.time));
    store_points(&mut ps.list[i], &points);
    ps.write(cx)?;
    Ok(points)
}

#[command(
    id = "sound.envelope.set",
    precheck = precheck_editable,
    kind = action,
    label = "Set sound envelope",
    scopes = [edit],
    undo = "Edit Envelope",
    needs_project,
    example(title = "Fade Dialogue's first placement in over half a second", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "points": [{"time": 0, "level": 0}, {"time": 0.5, "level": 1}]}"#),
    agent_only = "07 §15.1: the whole envelope in one call; a person edits it point by point (sound.envelope.point.*)",
)]
pub(crate) fn sound_envelope_set(cx: &mut Cx, p: EnvelopeSetParams) -> Result<PointsResult, CommandError> {
    if p.points.len() > MAX_ENVELOPE_POINTS {
        return Err(out_of_range(
            "/points",
            format!("an envelope holds at most {MAX_ENVELOPE_POINTS} points"),
            json!({ "maximum": MAX_ENVELOPE_POINTS }),
        ));
    }
    let points = edit_envelope(cx, &p.placement_id, |pts, bound| {
        let mut next = Vec::with_capacity(p.points.len());
        for (k, q) in p.points.iter().enumerate() {
            next.push(point_in(q, (1.0, 1.0), bound, &format!("/points/{k}"))?);
        }
        *pts = next;
        Ok(())
    })?;
    Ok(PointsResult { points })
}

/// `sound.envelope.point.add` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PointAddParams {
    /// The placement.
    placement_id: String,
    /// Source time (seconds).
    time: f64,
    /// Both channels (default: the envelope's value there).
    #[serde(default)]
    level: Option<f64>,
    /// Left level.
    #[serde(default)]
    left: Option<f64>,
    /// Right level.
    #[serde(default)]
    right: Option<f64>,
}

/// `{index, points}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PointAddResult {
    index: usize,
    points: Vec<Point>,
}

#[command(
    id = "sound.envelope.point.add",
    precheck = precheck_editable,
    kind = action,
    label = "Add envelope point",
    scopes = [edit],
    undo = "Add Envelope Point",
    needs_project,
    example(title = "Add a point at one second", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "time": 1, "level": 0.5}"#),
    gui = "The sound element editor: click on the envelope line (M8 C8.1b)",
)]
pub(crate) fn sound_envelope_point_add(cx: &mut Cx, p: PointAddParams) -> Result<PointAddResult, CommandError> {
    let q = PointIn { time: p.time, level: p.level, left: p.left, right: p.right };
    let mut added = None;
    let points = edit_envelope(cx, &p.placement_id, |pts, bound| {
        let base = levels_at(pts, q.time);
        let point = point_in(&q, base, bound, "")?;
        pts.push(point);
        added = Some(point);
        Ok(())
    })?;
    // The new point's place among equal times: the last of them (it was pushed last and the sort is stable).
    let index = added.and_then(|a| points.iter().rposition(|x| *x == a)).unwrap_or(points.len().saturating_sub(1));
    Ok(PointAddResult { index, points })
}

/// `sound.envelope.point.move` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PointMoveParams {
    /// The placement.
    placement_id: String,
    /// The point's index (0-based, by time).
    index: i64,
    /// New time (clamped between the neighbours).
    #[serde(default)]
    time: Option<f64>,
    /// Both channels.
    #[serde(default)]
    level: Option<f64>,
    /// Left level.
    #[serde(default)]
    left: Option<f64>,
    /// Right level.
    #[serde(default)]
    right: Option<f64>,
}

fn point_index(index: i64, len: usize) -> Result<usize, CommandError> {
    usize::try_from(index).ok().filter(|i| *i < len).ok_or_else(|| {
        out_of_range(
            "/index",
            format!("the envelope has {len} points"),
            json!({ "minimum": 0, "maximum": len.saturating_sub(1) }),
        )
    })
}

#[command(
    id = "sound.envelope.point.move",
    precheck = precheck_editable,
    kind = action,
    label = "Move envelope point",
    scopes = [edit],
    undo = "Move Envelope Point",
    needs_project,
    example(title = "Lower the first point to a quarter", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "index": 0, "level": 0.25}"#),
    gui = "The sound element editor: drag an envelope point (M8 C8.1b)",
)]
pub(crate) fn sound_envelope_point_move(cx: &mut Cx, p: PointMoveParams) -> Result<PointsResult, CommandError> {
    let points = edit_envelope(cx, &p.placement_id, |pts, bound| {
        let i = point_index(p.index, pts.len())?;
        let lo = if i == 0 { 0.0 } else { pts[i - 1].time };
        let hi = pts.get(i + 1).map_or(bound, |n| n.time);
        let mut q = pts[i];
        if let Some(t) = p.time {
            if !t.is_finite() {
                return Err(out_of_range(
                    "/time",
                    "a time is a number of seconds",
                    json!({ "minimum": lo, "maximum": hi }),
                ));
            }
            q.time = t.clamp(lo, hi);
        }
        let l = level(p.level.map(|v| v.clamp(0.0, 1.0)), "/level")?;
        q.left = level(p.left.map(|v| v.clamp(0.0, 1.0)), "/left")?.or(l).unwrap_or(q.left);
        q.right = level(p.right.map(|v| v.clamp(0.0, 1.0)), "/right")?.or(l).unwrap_or(q.right);
        pts[i] = q;
        Ok(())
    })?;
    Ok(PointsResult { points })
}

/// `sound.envelope.point.remove` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PointRemoveParams {
    /// The placement.
    placement_id: String,
    /// The point's index.
    index: i64,
}

#[command(
    id = "sound.envelope.point.remove",
    precheck = precheck_editable,
    kind = action,
    label = "Remove envelope point",
    scopes = [edit],
    undo = "Remove Envelope Point",
    needs_project,
    example(title = "Remove the first point", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "index": 0}"#),
    gui = "The sound element editor: drag a point out of the panel, or select it and press Delete (M8 C8.1b)",
)]
pub(crate) fn sound_envelope_point_remove(cx: &mut Cx, p: PointRemoveParams) -> Result<PointsResult, CommandError> {
    let points = edit_envelope(cx, &p.placement_id, |pts, _| {
        let i = point_index(p.index, pts.len())?;
        pts.remove(i);
        Ok(())
    })?;
    Ok(PointsResult { points })
}

#[command(
    id = "sound.envelope.clear",
    precheck = precheck_editable,
    kind = action,
    label = "Remove envelope",
    scopes = [edit],
    undo = "Remove Envelope",
    needs_project,
    example(title = "Unity gain again", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1"}"#),
    gui = "The sound element editor's waveform context menu: Remove Envelope (M8 C8.1b)",
)]
pub(crate) fn sound_envelope_clear(cx: &mut Cx, p: PlacementParams) -> Result<Empty, CommandError> {
    edit_envelope(cx, &p.placement_id, |pts, _| {
        pts.clear();
        Ok(())
    })?;
    Ok(Empty {})
}

/// The fade presets (07 §9.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FadeType {
    /// Fade in.
    In,
    /// Fade out.
    Out,
    /// Both.
    InOut,
}

/// `sound.fade.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FadeParams {
    /// The placement.
    placement_id: String,
    /// In, out, or both.
    #[serde(rename = "type")]
    kind: FadeType,
    /// Fade-in length (seconds).
    #[serde(default = "half")]
    in_duration: f64,
    /// Fade-out length (seconds).
    #[serde(default = "half")]
    out_duration: f64,
}

fn half() -> f64 {
    0.5
}

/// Replaces the points inside `[a, b]` by the two given.
fn ramp(points: &mut Vec<Point>, a: Point, b: Point) {
    points.retain(|q| q.time < a.time || q.time > b.time);
    points.push(a);
    points.push(b);
    points.sort_by(|x, y| x.time.total_cmp(&y.time));
}

/// Applies a fade preset to a placement's envelope (07 line 456-461): durations clamped to the kept segment (each to
/// half of it for in and out).
pub(crate) fn fade(points: &mut Vec<Point>, kind: FadeType, s: &Span, din: f64, dout: f64) {
    let l = s.segment();
    let cap = if kind == FadeType::InOut { l / 2.0 } else { l };
    let din = din.min(cap);
    let dout = dout.min(cap);
    if matches!(kind, FadeType::In | FadeType::InOut) {
        let a = Point { time: s.in_point, left: 0.0, right: 0.0 };
        let b = Point { time: s.in_point + din, left: 1.0, right: 1.0 };
        ramp(points, a, b);
    }
    if matches!(kind, FadeType::Out | FadeType::InOut) {
        let a = Point { time: s.out_point - dout, left: 1.0, right: 1.0 };
        let b = Point { time: s.out_point, left: 0.0, right: 0.0 };
        ramp(points, a, b);
    }
}

#[command(
    id = "sound.fade.apply",
    precheck = precheck_editable,
    kind = action,
    label = "Apply fade",
    scopes = [edit],
    undo = "Apply Fade",
    needs_project,
    example(title = "Fade in and out by half a second", params = r#"{"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "type": "inOut"}"#),
    gui = "The sound element editor's waveform context menu: Fade In, Fade Out, Fade In and Out (M8 C8.1b)",
)]
pub(crate) fn sound_fade_apply(cx: &mut Cx, p: FadeParams) -> Result<PointsResult, CommandError> {
    for (v, pointer) in [(p.in_duration, "/inDuration"), (p.out_duration, "/outDuration")] {
        if !v.is_finite() || v <= 0.0 {
            return Err(out_of_range(pointer, "a fade lasts more than 0 seconds", json!({ "exclusiveMinimum": 0 })));
        }
    }
    let (element, id) = find_placement(cx, &p.placement_id, "/placementId")?;
    let ps = Placements::read(cx, &element)?;
    let i = ps.index_of(&id).ok_or_else(|| sm::no_placement(&p.placement_id, "/placementId"))?;
    let s = span_of(&ps.list[i]);
    let points = edit_envelope(cx, &p.placement_id, |pts, _| {
        fade(pts, p.kind, &s, p.in_duration, p.out_duration);
        Ok(())
    })?;
    Ok(PointsResult { points })
}

// ----- the element's streamed flag ---------------------------------------------------------------------------------------

/// `sound.element.streamed.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StreamedParams {
    /// The sound element.
    element_id: String,
    /// Streamed or not.
    enabled: bool,
}

/// `{enabled}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct EnabledResult {
    enabled: bool,
}

#[command(
    id = "sound.element.streamed.set",
    precheck = precheck_editable,
    kind = toggle,
    label = "Streamed sound",
    scopes = [edit],
    undo = "Set Streamed",
    needs_project,
    example(title = "Mark Dialogue for streamed export", params = r#"{"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "enabled": true}"#),
    gui = "The sound element editor: Streamed (M8 C8.1b)",
)]
pub(crate) fn sound_element_streamed_set(cx: &mut Cx, p: StreamedParams) -> Result<EnabledResult, CommandError> {
    let element = sound_element(cx, &p.element_id, "/elementId")?;
    sm::editable(cx.document()?, &element)?;
    let ps = Placements::read(cx, &element)?;
    Placements { streamed: p.enabled, ..ps }.write(cx)?;
    Ok(EnabledResult { enabled: p.enabled })
}

// ----- per-user switches -------------------------------------------------------------------------------------------------

/// `{enabled}` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnabledParams {
    /// On or off.
    enabled: bool,
}

/// Saves a switch for the next run.
fn remember(cx: &mut Cx, key: &str, on: bool) {
    cx.defer(Effect::Settings(SettingsChange::LastUsed(key.to_owned(), json!(on))));
}

/// A Play menu switch changed: the menu's check marks and the window's availability read again (ruling G-47 item 9),
/// as for the other Play menu switches.
fn play_switch_changed(cx: &mut Cx, changed: bool) {
    if changed {
        cx.emit("shell.playbackOptions", json!({}));
    }
}

#[command(
    id = "sound.playback.set",
    kind = toggle,
    label = "Sound playback",
    scopes = [ui],
    needs_project,
    example(title = "Play silently", params = r#"{"enabled": false}"#),
    gui = "Play menu and Timeline ruler context: Sound Playback; the playback toolbar (M8 C8.1b)",
)]
pub(crate) fn sound_playback_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    let changed = cx.session().audio.playback != p.enabled;
    cx.session_mut().audio.playback = p.enabled;
    remember(cx, PLAYBACK_SETTING, p.enabled);
    play_switch_changed(cx, changed);
    Ok(EnabledResult { enabled: p.enabled })
}

/// `{enabled, effective}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ScrubbingResult {
    enabled: bool,
    /// Only while sound playback is on (07 line 314).
    effective: bool,
}

#[command(
    id = "sound.scrubbing.set",
    kind = toggle,
    label = "Sound scrubbing",
    scopes = [ui],
    needs_project,
    example(title = "Hear each frame while scrubbing", params = r#"{"enabled": true}"#),
    gui = "Play menu and Timeline ruler context: Sound Scrubbing (M8 C8.1b)",
)]
pub(crate) fn sound_scrubbing_set(cx: &mut Cx, p: EnabledParams) -> Result<ScrubbingResult, CommandError> {
    let changed = cx.session().audio.scrubbing != p.enabled;
    cx.session_mut().audio.scrubbing = p.enabled;
    remember(cx, SCRUBBING_SETTING, p.enabled);
    play_switch_changed(cx, changed);
    Ok(ScrubbingResult { enabled: p.enabled, effective: cx.session().audio.scrubbing_effective() })
}

/// Sets the waveform switch, the one state of `sound.waveforms.set` and `timeline.soundWaveforms.set` (E-4).
pub(crate) fn set_waveforms(cx: &mut Cx, on: bool) {
    let changed = cx.session().audio.waveforms != on;
    cx.session_mut().audio.waveforms = on;
    remember(cx, WAVEFORMS_SETTING, on);
    // The three sound switches of 07 §8.1 share one notice: the main menu re-reads its marks (View › Sound Waveforms,
    // M8 C8.1b), as for Play › Sound Playback and Sound Scrubbing.
    play_switch_changed(cx, changed);
}

#[command(
    id = "sound.waveforms.set",
    kind = toggle,
    label = "Sound waveforms",
    scopes = [ui],
    example(title = "Solid bars", params = r#"{"enabled": false}"#),
    gui = "View menu: Sound Waveforms; Timeline and Exposure Sheet sound contexts (M8 C8.1b)",
)]
pub(crate) fn sound_waveforms_set(cx: &mut Cx, p: EnabledParams) -> Result<EnabledResult, CommandError> {
    set_waveforms(cx, p.enabled);
    Ok(EnabledResult { enabled: p.enabled })
}

/// `sound.settings.get` result.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsResult {
    playback: bool,
    scrubbing: bool,
    waveforms: bool,
    device_available: bool,
    /// The output device's name, `null` without one.
    output_device: Option<String>,
}

#[command(
    id = "sound.settings.get",
    kind = query,
    label = "Sound settings",
    scopes = [read],
    example(title = "The switches and the device", params = "{}"),
    agent_only = "07 §15.2: an agent's read of the switches the Play menu shows checked and of the output device",
)]
pub(crate) fn sound_settings_get(cx: &mut Cx, _p: NoParams) -> Result<SettingsResult, CommandError> {
    let a = &cx.session().audio;
    Ok(SettingsResult {
        playback: a.playback,
        scrubbing: a.scrubbing,
        waveforms: a.waveforms,
        device_available: a.device.is_some(),
        output_device: a.device.clone(),
    })
}

/// `sound.recent.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecentParams {
    /// How many (1-50).
    #[serde(default = "ten")]
    #[schemars(range(min = 1, max = 50))]
    limit: i64,
}

fn ten() -> i64 {
    10
}

/// `{items}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct RecentResult {
    items: Vec<Value>,
}

#[command(
    id = "sound.recent.list",
    kind = query,
    label = "Recent sounds",
    scopes = [read],
    example(title = "The last ten", params = "{}"),
    gui = "Exposure Sheet lip-sync cell context menu: Import Sound › recent sounds (M8 C8.2b)",
)]
pub(crate) fn sound_recent_list(cx: &mut Cx, p: RecentParams) -> Result<RecentResult, CommandError> {
    let n = usize::try_from(p.limit).ok().filter(|n| (1..=50).contains(n)).ok_or_else(|| {
        err(
            tt_registry::codes::ARG_INVALID,
            "limit lies in 1-50",
            json!({ "pointer": "/limit", "allowed": { "minimum": 1, "maximum": 50 } }),
        )
    })?;
    let assets: Vec<(String, String)> = cx
        .document()
        .map(|d| {
            d.project()
                .assets()
                .iter()
                .filter_map(|a| a.source_path().clone().map(|s| (s, a.id().as_str().to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let items = cx
        .session()
        .audio
        .recent
        .iter()
        .take(n)
        .map(|r| {
            let asset = assets.iter().find(|(s, _)| *s == r.path).map(|(_, id)| id.clone());
            let mut item = json!({ "path": r.path, "name": r.name });
            if let (Some(a), Some(m)) = (asset, item.as_object_mut()) {
                m.insert("assetId".into(), json!(a));
            }
            item
        })
        .collect();
    Ok(RecentResult { items })
}

// ----- the sound element editor ------------------------------------------------------------------------------------------

/// `sound.editor.open` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct EditorOpenParams {
    /// The sound element.
    element_id: String,
    /// The placement to select.
    #[serde(default)]
    placement_id: Option<String>,
}

/// `{editorId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EditorOpenResult {
    editor_id: String,
}

#[command(
    id = "sound.editor.open",
    precheck = precheck_editor_open,
    kind = ui,
    label = "Edit sound",
    scopes = [ui],
    needs_project,
    example(title = "Edit Dialogue", params = r#"{"elementId": "scene:\"Intro\"/element:\"Dialogue\""}"#),
    gui = "Timeline: double-click a sound bar; sound track and Exposure Sheet header context: Edit Sound; Properties sound panel; Sound tools (M8 C8.1b)",
)]
pub(crate) fn sound_editor_open(cx: &mut Cx, p: EditorOpenParams) -> Result<EditorOpenResult, CommandError> {
    let element = sound_element(cx, &p.element_id, "/elementId")?;
    if let Some(ed) = cx.session().audio.editor.as_ref() {
        if ed.element == element.as_str() {
            let serial = ed.serial;
            if let Some(r) = p.placement_id.as_deref() {
                let (_, id) = find_placement(cx, r, "/placementId")?;
                if let Some(ed) = cx.session_mut().audio.editor.as_mut() {
                    ed.selected = Some(id);
                }
            }
            if !cx.dry_run() {
                editor_notice(cx, Some((element.as_str(), serial)))?;
            }
            return Ok(EditorOpenResult { editor_id: format!("sound-editor-{serial}") });
        }
        if ed.dirty {
            return Err(editor_dirty(&ed.element));
        }
    }
    let selected = match p.placement_id.as_deref() {
        Some(r) => {
            let (owner, id) = find_placement(cx, r, "/placementId")?;
            if owner != element {
                return Err(sm::no_placement(r, "/placementId"));
            }
            Some(id)
        }
        None => None,
    };
    let ps = Placements::read(cx, &element)?;
    let first = ps.list.first().map(|v| span_of(v).start);
    let frame = cx.app().frame;
    let selected = selected.or_else(|| ps.list.first().map(id_of));
    let current = selected
        .as_ref()
        .and_then(|s| ps.list.iter().find(|v| id_of(v) == *s))
        .map_or(first.unwrap_or(frame), |v| span_of(v).start);
    if cx.dry_run() {
        return Ok(EditorOpenResult { editor_id: "sound-editor-0".to_owned() });
    }
    let a = &mut cx.session_mut().audio;
    a.editor_serial += 1;
    let serial = a.editor_serial;
    a.editor = Some(crate::audio::Editor {
        serial,
        element: element.as_str().to_owned(),
        placements: ps.list,
        streamed: ps.streamed,
        dirty: false,
        selected,
        current_frame: current,
        zoom: 50,
        scrubbing: false,
        looping: false,
        pointer: None,
    });
    editor_notice(cx, Some((element.as_str(), serial)))?;
    Ok(EditorOpenResult { editor_id: format!("sound-editor-{serial}") })
}

/// `sound.editor.close` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EditorCloseParams {
    /// Commit the edits as one Edit Sound step, or discard them.
    commit: bool,
}

/// `{committed}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct EditorCloseResult {
    committed: bool,
}

/// `shell.soundEditor` (design note 6 section 1): the editor opened (or switched, or asked for again) on an element, or
/// closed. An open shows and focuses the `soundEditor` panel (01 section 5.2), as the Effect preview's commands show
/// theirs; a close leaves the panel where it is, showing its empty state.
fn editor_notice(cx: &mut Cx, open: Option<(&str, u64)>) -> Result<(), CommandError> {
    if open.is_some() {
        cx.ui_mut().set_panel("soundEditor", Some(true), None, true, None)?;
    }
    let notice = match open {
        Some((element, serial)) => {
            json!({ "open": true, "elementId": element, "editorId": format!("sound-editor-{serial}") })
        }
        None => json!({ "open": false }),
    };
    cx.emit("shell.soundEditor", notice);
    Ok(())
}

/// `shell.soundEditor` again when the open editor's working copy or its own state changed (design note 6 section 1):
/// the window reads the editor afresh, whoever changed it (its own gesture or an agent). The panel is not shown again.
pub(crate) fn editor_changed(cx: &mut Cx) {
    let Some((element, serial)) = cx.session().audio.editor.as_ref().map(|e| (e.element.clone(), e.serial)) else {
        return;
    };
    cx.emit(
        "shell.soundEditor",
        json!({ "open": true, "elementId": element, "editorId": format!("sound-editor-{serial}") }),
    );
}

fn editor_not_open() -> CommandError {
    err("sound.editorNotOpen", "the sound element editor is not open", json!({}))
}

#[command(
    id = "sound.editor.close",
    precheck = precheck_editor_close,
    kind = action,
    label = "Close sound editor",
    scopes = [edit],
    undo = "Edit Sound",
    needs_project,
    example(title = "Discard the editor's edits", params = r#"{"commit": false}"#),
    gui = "The sound element editor: OK and Cancel (M8 C8.1b)",
)]
pub(crate) fn sound_editor_close(cx: &mut Cx, p: EditorCloseParams) -> Result<EditorCloseResult, CommandError> {
    let ed = cx.session().audio.editor.clone().ok_or_else(editor_not_open)?;
    let mut committed = false;
    if p.commit && ed.dirty {
        let element = Id::parse(&ed.element).map_err(super::timing::internal)?;
        let doc = cx.document()?;
        if !doc.element(&element).is_some_and(|e| *e.element_type() == ElementType::Sound) {
            // The element went while the editor was open: its edits cannot be committed; Cancel closes it.
            return Err(sm::not_sound(&ed.element, "/commit"));
        }
        sm::editable(doc, &element)?;
        let read_len = ed.placements.len();
        let mut ps = Placements {
            element: element.clone(),
            list: ed.placements.clone(),
            streamed: ed.streamed,
            in_editor: false,
            read_len,
        };
        ps.settle()?;
        sm::stage_element(cx, &element, ps.list, ps.streamed)?;
        committed = true;
    }
    if !cx.dry_run() {
        cx.session_mut().audio.editor = None;
        editor_notice(cx, None)?;
    }
    Ok(EditorCloseResult { committed })
}

#[command(
    id = "sound.editor.state.get",
    kind = query,
    label = "Sound editor state",
    scopes = [read],
    example(title = "The editor's state", params = "{}"),
    gui = "The sound element editor panel reads its state (M8 C8.1b, design note 6)",
)]
pub(crate) fn sound_editor_state_get(cx: &mut Cx, _p: NoParams) -> Result<Value, CommandError> {
    Ok(editor_answer(cx.session()))
}

/// The editor's state with what its transports play now (`playing`, 07 §9.2 and §9.3; null when neither plays).
fn editor_answer(s: &crate::session::Session) -> Value {
    let Some(ed) = s.audio.editor.as_ref() else {
        return json!({ "open": false, "elementId": null, "selectedPlacementId": null, "currentFrame": null,
                       "zoom": null, "scrubbing": null, "loop": null, "dirty": false, "pointer": null,
                       "pointerFrame": null, "playing": null });
    };
    let mut v = ed.state();
    // The frame the current-sound transport plays from: the pointer's frame in the placement's first loop.
    let fps = s.project.as_ref().map_or(24.0, |p| *p.doc.project().frame_rate());
    let pointer_frame = ed.selected_placement().zip(ed.pointer_shown()).map(|(p, t)| {
        let span = span_of(p);
        let k = ((t - span.in_point).max(0.0) * fps + 1e-9).floor();
        let k = if k.is_finite() && k >= 0.0 { u32::try_from(k as u64).unwrap_or(u32::MAX) } else { 0 };
        span.start.saturating_add(k).clamp(span.start, span.stop.max(span.start))
    });
    if let Some(m) = v.as_object_mut() {
        m.insert("pointerFrame".into(), json!(pointer_frame));
        m.insert("playing".into(), crate::sound_engine::editor_playing(s));
    }
    v
}

/// `sound.editor.state.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct EditorStateParams {
    /// The editor's current frame.
    #[serde(default)]
    current_frame: Option<i64>,
    /// The selected placement.
    #[serde(default)]
    selected_placement_id: Option<String>,
    /// Zoom 0-100.
    #[serde(default)]
    #[schemars(range(min = 0, max = 100))]
    zoom: Option<i64>,
    /// Scrubbing in the editor.
    #[serde(default)]
    scrubbing: Option<bool>,
    /// The element transport's loop.
    #[serde(default, rename = "loop")]
    looping: Option<bool>,
    /// The current-sound panel's playback pointer: source seconds of the selected placement, from its in-point to its
    /// out-point.
    #[serde(default)]
    pointer: Option<f64>,
}

#[command(
    id = "sound.editor.state.set",
    precheck = precheck_editor,
    kind = ui,
    label = "Set sound editor state",
    scopes = [ui],
    needs_project,
    example(title = "Go to frame 12 in the editor", params = r#"{"currentFrame": 12}"#),
    gui = "The sound element editor: its ruler, placements, zoom, scrubbing and loop controls (M8 C8.1b)",
)]
pub(crate) fn sound_editor_state_set(cx: &mut Cx, p: EditorStateParams) -> Result<Value, CommandError> {
    let ed = cx.session().audio.editor.clone().ok_or_else(editor_not_open)?;
    let current = p.current_frame.map(|v| frame_param(v, "/currentFrame")).transpose()?;
    let zoom = match p.zoom {
        Some(z) => Some(
            u32::try_from(z)
                .ok()
                .filter(|z| *z <= 100)
                .ok_or_else(|| out_of_range("/zoom", "zoom lies in 0-100", json!({ "minimum": 0, "maximum": 100 })))?,
        ),
        None => None,
    };
    if let Some(s) = p.selected_placement_id.as_deref()
        && !ed.placements.iter().any(|v| id_of(v) == s)
    {
        return Err(sm::no_placement(s, "/selectedPlacementId"));
    }
    // The pointer belongs to the placement selected after this call.
    let selected = p.selected_placement_id.clone().or_else(|| ed.selected.clone());
    if let Some(t) = p.pointer {
        let span = selected.as_deref().and_then(|s| ed.placements.iter().find(|v| id_of(v) == s)).map(span_of);
        let Some(span) = span else {
            return Err(err(
                tt_registry::codes::ARG_INVALID,
                "the playback pointer needs a selected placement",
                json!({ "pointer": "/pointer", "reason": "noSelection" }),
            ));
        };
        if !t.is_finite() || t < span.in_point || t > span.out_point {
            return Err(out_of_range(
                "/pointer",
                "the playback pointer lies between the placement's in-point and out-point",
                json!({ "minimum": span.in_point, "maximum": span.out_point }),
            ));
        }
    }
    if cx.dry_run() {
        return Ok(editor_answer(cx.session()));
    }
    let fps = sm::fps(cx.document()?);
    let Some(e) = cx.session_mut().audio.editor.as_mut() else { return Err(editor_not_open()) };
    let moved = current.is_some_and(|f| f != e.current_frame);
    if let Some(f) = current {
        e.current_frame = f;
    }
    if let Some(s) = p.selected_placement_id
        && e.selected.as_deref() != Some(s.as_str())
    {
        e.selected = Some(s);
        e.pointer = None;
    }
    let pointed = p.pointer.is_some_and(|t| e.pointer_shown() != Some(t));
    if let Some(t) = p.pointer {
        e.pointer = Some(t);
    }
    if let Some(z) = zoom {
        e.zoom = z;
    }
    if let Some(s) = p.scrubbing {
        e.scrubbing = s;
    }
    if let Some(l) = p.looping {
        e.looping = l;
    }
    // Continuous scrubbing (07 §8.3, §9.4): the indicator's or the pointer's move plays the audio around it.
    let scrub = if pointed { crate::sound_engine::pointer_scrub(e, fps) } else { None };
    let scrub = scrub.or_else(|| if moved { crate::sound_engine::frame_scrub(e, fps) } else { None });
    if e.scrubbing
        && let Some(sc) = scrub
    {
        cx.session_mut().audio.editor_scrub = Some(sc);
    }
    let state = editor_answer(cx.session());
    editor_changed(cx);
    Ok(state)
}

// ----- events --------------------------------------------------------------------------------------------------------------

/// `sound.element.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ElementChanged {
    element_id: String,
    placement_ids: Vec<String>,
}

#[command(
    id = "sound.element.changed",
    kind = event,
    label = "Sound element changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn sound_element_changed(_cx: &mut Cx, _p: NoParams) -> Result<ElementChanged, CommandError> {
    Err(event_not_invocable("sound.element.changed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(v: &[(f64, f64)]) -> Vec<Point> {
        v.iter().map(|&(t, l)| Point { time: t, left: l, right: l }).collect()
    }

    #[test]
    fn levels_are_linear_between_points_and_held_outside() {
        let p = pts(&[(1.0, 0.0), (2.0, 1.0)]);
        assert_eq!(levels_at(&[], 5.0), (1.0, 1.0));
        assert_eq!(levels_at(&p, 0.0), (0.0, 0.0));
        assert_eq!(levels_at(&p, 1.5), (0.5, 0.5));
        assert_eq!(levels_at(&p, 9.0), (1.0, 1.0));
    }

    #[test]
    fn a_fade_replaces_the_points_inside_its_interval() {
        let s = Span { start: 1, stop: 72, in_point: 0.25, out_point: 3.25, loops: 1 };
        let mut p = pts(&[(0.3, 0.2), (1.0, 0.9), (3.0, 0.4)]);
        fade(&mut p, FadeType::In, &s, 0.5, 0.5);
        assert_eq!(p, pts(&[(0.25, 0.0), (0.75, 1.0), (1.0, 0.9), (3.0, 0.4)]));
        fade(&mut p, FadeType::Out, &s, 0.5, 0.5);
        assert_eq!(p, pts(&[(0.25, 0.0), (0.75, 1.0), (1.0, 0.9), (2.75, 1.0), (3.25, 0.0)]));
        // In and out are each at most half the kept segment; the out ramp's first point replaces the in ramp's last.
        let mut q = Vec::new();
        fade(&mut q, FadeType::InOut, &s, 9.0, 9.0);
        assert_eq!(q, pts(&[(0.25, 0.0), (1.75, 1.0), (3.25, 0.0)]));
    }

    #[test]
    fn a_range_delete_keeps_the_audio_of_both_sides_at_their_frames() {
        let p = |id: &str, a: u32, b: u32| {
            sm::new_placement(
                id,
                "as_1",
                &Span { start: a, stop: b, in_point: 0.0, out_point: f64::from(b - a + 1) / 24.0, loops: 1 },
            )
        };
        let mut n = 0;
        let mut ids = || {
            n += 1;
            Ok(format!("pl_n{n}"))
        };
        let (out, removed, created) =
            delete_range(vec![p("a", 1, 10), p("b", 12, 14), p("c", 20, 30)], 5, 13, false, 24.0, &mut ids)
                .unwrap_or_default();
        let spans: Vec<(String, u32, u32)> =
            out.iter().map(|v| (id_of(v), span_of(v).start, span_of(v).stop)).collect();
        assert_eq!(spans, vec![("a".into(), 1, 4), ("pl_n1".into(), 14, 14), ("c".into(), 20, 30)]);
        assert_eq!(removed, vec!["b".to_owned()]);
        assert_eq!(created, vec!["pl_n1".to_owned()]);
        assert!((span_of(&out[1]).in_point - 2.0 / 24.0).abs() < 1e-12);
        let (closed, _, _) =
            delete_range(vec![p("a", 1, 10), p("c", 20, 30)], 5, 13, true, 24.0, &mut ids).unwrap_or_default();
        assert_eq!(closed.iter().map(|v| span_of(v).start).collect::<Vec<_>>(), vec![1, 11]);
    }

    #[test]
    fn clip_extents_follow_the_frame() {
        let s = Span { start: 10, stop: 20, in_point: 0.0, out_point: 1.0, loops: 1 };
        assert_eq!(clip_extent(&s, RangeMode::Whole, 15), (10, 20));
        assert_eq!(clip_extent(&s, RangeMode::FromStart, 15), (10, 15));
        assert_eq!(clip_extent(&s, RangeMode::ToEnd, 15), (15, 20));
        assert_eq!(clip_extent(&s, RangeMode::ToEnd, 99), (20, 20));
    }
}
