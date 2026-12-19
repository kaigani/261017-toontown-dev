//! Cell and exposure commands (04 §13, §17.4; M3 C3.1): `cell.exposure.*`, `cell.fill.apply`, `cell.blank.*`,
//! `cell.range.*`, `cell.label.set`, `cell.drawing.duplicate`, `cell.cycle.create`, `cell.columnate.apply`,
//! `cell.note.set`, `cell.clipboard.*`, `cell.select`, `cell.selection.get` and the `cell.*` events.
//!
//! Every command acts on an explicit target (`elementIds`/`elementId` with `from`/`to` or `frame`) or, when omitted,
//! on the shared cell selection and the current position (04 §17.1 item 2); an explicit target never changes the
//! selection or the current frame. Each invocation is one undo step (04 §13), applied to each element independently,
//! computed with the exposure algebra of [`tt_anim::exposure`] on interned frame arrays, charged to the timing work
//! account and staged through the executor. A failed command changes nothing (04 §17.1 item 11).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::exposure::{self as x, FillError, LoopMode};
use tt_model::Id;
use tt_model::change::PatchOp;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::element::ElementType;
use tt_registry::{CommandError, codes, command};

use super::common::NoParams;
use super::timing::{
    Budget, CellChange, CellTarget, Changes, Column, EXPOSED, LABELLED, NoteEdit, VECTOR, add_drawing, applicable,
    as_u32, bank_of_element, bank_order, cell_refs, cell_target, drawing_id, drawing_name, drawing_not_found, element,
    element_id, emit_bank, emit_cells, err, frame, locked, no_target, notes_in, op, selected_cells, write_cells,
    write_column, write_notes,
};
use crate::app::parse_cell_ref;
use crate::cx::Cx;

fn one() -> u32 {
    1
}

/// `{changed: [{elementId, from, to}]}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangedResult {
    /// The changed frame window of each changed element (unchanged elements are omitted).
    changed: Vec<CellChange>,
}

/// A per-element exposure edit: the column's new frames and how its cells (and their notes) move.
type ColumnEdit<'a> = dyn FnMut(&Column, &mut Budget) -> Result<(Vec<Option<u32>>, NoteEdit), CommandError> + 'a;

/// Runs a per-element exposure edit on every target element and stages it as one step; a sound column takes `sound`
/// when the command moves sound cells (E-67 B), else it is refused as any other type the command does not take.
fn per_element(
    cx: &mut Cx,
    t: &CellTarget,
    command: &str,
    allowed: &[ElementType],
    sound: Option<SoundEdit>,
    budget: &mut Budget,
    f: &mut ColumnEdit<'_>,
) -> Result<Vec<CellChange>, CommandError> {
    let doc = cx.document()?.clone();
    let mut changes = Changes::default();
    let mut out = Vec::new();
    for e in &t.elements {
        if let Some(edit) = sound
            && is_sound(&doc, e)
        {
            budget.spend(1)?;
            sound_write(&doc, e, edit, &mut placement_ids(cx), &mut changes, &mut out)?;
            continue;
        }
        applicable(&doc, e, command, allowed)?;
        let col = Column::read(&doc, e, budget)?;
        let (after, notes) = f(&col, budget)?;
        budget.spend(after.len())?;
        write_cells(cx, &col, &after, &mut changes, &mut out)?;
        write_notes(&doc, e, &notes, &mut changes, &mut out)?;
    }
    changes.stage(cx)?;
    emit_cells(cx, &out)?;
    Ok(out)
}

/// Lengthens or shortens a peg's bar (04 §13.1–§13.2 on a peg).
fn peg_bar(cx: &mut Cx, doc: &Document, id: &Id, delta: i64, changes: &mut Changes) -> Result<(), CommandError> {
    let e = element(doc, id)?;
    let d = i64::from(e.duration().unwrap_or(1));
    let start = i64::from(e.start().unwrap_or(1));
    let nd = (d + delta).max(1);
    super::timing::check_length(usize::try_from(start + nd - 1).unwrap_or(usize::MAX), id)?;
    if nd != d {
        changes.push(EntryKey::Element(id.clone()), vec![op("replace", "/duration", Some(json!(nd)))]);
        cx.emit(
            "element.state.changed",
            json!({ "sceneId": doc.scene_of(id).map(Id::as_str), "elementIds": [id.as_str()], "change": "timing" }),
        );
    }
    Ok(())
}

// ----- cell.exposure.add / .remove / .set ------------------------------------------------------------------------------

/// `cell.exposure.add` / `cell.exposure.remove` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ExposureStepParams {
    /// Target elements (default: the selection, else the current element).
    #[serde(default)]
    element_ids: Option<Vec<String>>,
    /// First frame of the range (default: the selection, else the current frame).
    #[serde(default)]
    from: Option<i64>,
    /// Last frame of the range.
    #[serde(default)]
    to: Option<i64>,
    /// Frames to add or remove per exposure.
    #[serde(default = "one")]
    #[schemars(range(min = 1, max = 9999))]
    frames: u32,
}

fn exposure_step(cx: &mut Cx, p: &ExposureStepParams, add: bool) -> Result<ChangedResult, CommandError> {
    let command = if add { "cell.exposure.add" } else { "cell.exposure.remove" };
    let t = cell_target(cx, p.element_ids.as_deref(), p.from, p.to)?;
    let doc = cx.document()?.clone();
    let mut budget = Budget::new("changing exposures");
    // Pegs: the bar length (04 §13.20).
    let (pegs, cells): (Vec<Id>, Vec<Id>) =
        t.elements.iter().cloned().partition(|e| doc.element(e).is_some_and(|x| *x.element_type() == ElementType::Peg));
    let mut changes = Changes::default();
    let delta = if add { i64::from(p.frames) } else { -i64::from(p.frames) };
    for peg in &pegs {
        budget.spend(1)?;
        peg_bar(cx, &doc, peg, delta, &mut changes)?;
    }
    let mut out = Vec::new();
    let n = p.frames as usize;
    for e in &cells {
        applicable(&doc, e, command, EXPOSED)?;
        let col = Column::read(&doc, e, &mut budget)?;
        let (after, map) = if add {
            budget.spend(col.frames.len() + n * (t.to - t.from + 1))?;
            (x::add_exposure(&col.frames, t.from, t.to, n), x::add_exposure_map(&col.frames, t.from, t.to, n))
        } else {
            (x::remove_exposure(&col.frames, t.from, t.to, n), x::remove_exposure_map(&col.frames, t.from, t.to, n))
        };
        budget.spend(after.len())?;
        write_cells(cx, &col, &after, &mut changes, &mut out)?;
        write_notes(&doc, e, &NoteEdit::moved(map), &mut changes, &mut out)?;
    }
    changes.stage(cx)?;
    emit_cells(cx, &out)?;
    Ok(ChangedResult { changed: out })
}

#[command(
    id = "cell.exposure.add",
    precheck = precheck_exposure_add,
    kind = action,
    label = "Add exposure",
    scopes = [edit],
    undo = "Add Exposure",
    needs_project,
    example(title = "Hold Bob's drawing at frame 1 one frame longer", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 1}"#),
    example(title = "Add two frames to every exposure of frames 1-10", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 10, "frames": 2}"#),
    gui = "Exposure Sheet and Timeline cell context: Add Exposure (M5 C5.2)",
)]
pub(crate) fn cell_exposure_add(cx: &mut Cx, p: ExposureStepParams) -> Result<ChangedResult, CommandError> {
    exposure_step(cx, &p, true)
}

#[command(
    id = "cell.exposure.remove",
    precheck = precheck_exposure_remove,
    kind = action,
    label = "Remove exposure",
    scopes = [edit],
    undo = "Remove Exposure",
    needs_project,
    example(title = "Shorten the exposure at frame 9 by one frame", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 9, "to": 9}"#),
    gui = "Exposure Sheet and Timeline cell context: Remove Exposure (M5 C5.2)",
)]
pub(crate) fn cell_exposure_remove(cx: &mut Cx, p: ExposureStepParams) -> Result<ChangedResult, CommandError> {
    exposure_step(cx, &p, false)
}

/// `cell.exposure.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ExposureSetParams {
    /// Target elements (default: the selection, else the current element).
    #[serde(default)]
    element_ids: Option<Vec<String>>,
    /// First frame of the range.
    #[serde(default)]
    from: Option<i64>,
    /// Last frame of the range.
    #[serde(default)]
    to: Option<i64>,
    /// New length of every exposure intersecting the range (1 = on ones, 2 = on twos, …).
    #[schemars(range(min = 1, max = 9999))]
    length: u32,
}

#[command(
    id = "cell.exposure.set",
    precheck = precheck_exposure_set,
    kind = action,
    label = "Set exposure",
    scopes = [edit],
    undo = "Set Exposure",
    needs_project,
    example(title = "Put Bob's frames 1-20 on twos", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 20, "length": 2}"#),
    gui = "Exposure Sheet and Timeline cell context: Set Exposure to 1/2/3/N (M5 C5.2)",
)]
pub(crate) fn cell_exposure_set(cx: &mut Cx, p: ExposureSetParams) -> Result<ChangedResult, CommandError> {
    let t = cell_target(cx, p.element_ids.as_deref(), p.from, p.to)?;
    let mut budget = Budget::new("setting exposures");
    let len = p.length as usize;
    let span = t.to - t.from + 1;
    let changed = per_element(cx, &t, "cell.exposure.set", EXPOSED, None, &mut budget, &mut |c, b| {
        b.spend(c.frames.len() + span.saturating_mul(len))?;
        Ok((
            x::set_exposure(&c.frames, t.from, t.to, len),
            NoteEdit::moved(x::set_exposure_map(&c.frames, t.from, t.to, len)),
        ))
    })?;
    Ok(ChangedResult { changed })
}

// ----- cell.fill.apply ------------------------------------------------------------------------------------------------

/// `cell.fill.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FillParams {
    /// Target elements (default: the selection, else the current element).
    #[serde(default)]
    element_ids: Option<Vec<String>>,
    /// The cell whose drawing is extended (default: the first selected frame, else the current frame).
    #[serde(default)]
    frame: Option<i64>,
    /// Last frame to expose the drawing in (minimum: `frame`; 04 §13.5).
    to_frame: i64,
}

#[command(
    id = "cell.fill.apply",
    precheck = precheck_fill,
    kind = action,
    label = "Extend exposure",
    scopes = [edit],
    undo = "Extend Exposure",
    needs_project,
    example(title = "Extend Bob's first drawing through frame 8, over the blank cells", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 1, "toFrame": 8}"#),
    gui = "Exposure Sheet and Timeline cell context: Extend Exposure (M5 C5.2)",
)]
pub(crate) fn cell_fill_apply(cx: &mut Cx, p: FillParams) -> Result<ChangedResult, CommandError> {
    let t = cell_target(cx, p.element_ids.as_deref(), p.frame, p.frame)?;
    let to = usize::try_from(p.to_frame).unwrap_or(0);
    if p.to_frame >= 1 && to < t.from {
        return Err(err(
            "cell.frameBeforeSelection",
            format!("the target frame {to} is before the selection; the minimum is {}", t.from),
            json!({ "pointer": "/toFrame", "toFrame": to, "minimum": t.from }),
        ));
    }
    let to = super::timing::target_frame(p.to_frame, x::MAX_COMMAND_FRAMES as usize, "/toFrame")?;
    let mut budget = Budget::new("extending exposures");
    let changed = per_element(cx, &t, "cell.fill.apply", EXPOSED, None, &mut budget, &mut |c, b| {
        b.spend(c.frames.len().max(to))?;
        x::fill(&c.frames, t.from, to).map(|f| (f, NoteEdit::none())).map_err(|e| match e {
            FillError::Blank => err(
                "cell.notApplicable",
                format!("the cell at frame {} of element `{}` is blank: there is no drawing to extend", t.from, c.id),
                json!({ "elementId": c.id.as_str(), "frame": t.from, "reason": "blank" }),
            ),
            FillError::BeforeSelection { minimum } => err(
                "cell.frameBeforeSelection",
                format!("the target frame is before the selection; the minimum is {minimum}"),
                json!({ "pointer": "/toFrame", "minimum": minimum }),
            ),
        })
    })?;
    Ok(ChangedResult { changed })
}

// ----- cell.blank.add / .remove ----------------------------------------------------------------------------------------

/// `cell.blank.add` / `cell.blank.remove` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct BlankParams {
    /// Target elements (default: the selection, else the current element).
    #[serde(default)]
    element_ids: Option<Vec<String>>,
    /// The frame (default: the first selected frame, else the current frame).
    #[serde(default)]
    frame: Option<i64>,
    /// Number of blank cells.
    #[serde(default = "one")]
    #[schemars(range(min = 1, max = 9999))]
    count: u32,
}

const BLANKS: &[ElementType] =
    &[ElementType::Drawing, ElementType::Image, ElementType::Annotation, ElementType::Media, ElementType::Sound];

#[command(
    id = "cell.blank.add",
    precheck = precheck_blank_add,
    kind = action,
    label = "Insert blank cell",
    scopes = [edit],
    undo = "Insert Blank Cell",
    needs_project,
    example(title = "Insert two blank cells at frame 3 of Bob", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 3, "count": 2}"#),
    gui = "Exposure Sheet and Timeline cell context: Insert Blank Cell (M5 C5.2)",
)]
pub(crate) fn cell_blank_add(cx: &mut Cx, p: BlankParams) -> Result<ChangedResult, CommandError> {
    let t = cell_target(cx, p.element_ids.as_deref(), p.frame, p.frame)?;
    let mut budget = Budget::new("inserting blank cells");
    let n = p.count as usize;
    let changed = per_element(
        cx,
        &t,
        "cell.blank.add",
        BLANKS,
        Some(SoundEdit::Insert { at: t.from, n }),
        &mut budget,
        &mut |c, b| {
            b.spend(c.frames.len() + n)?;
            Ok((x::insert_blank(&c.frames, t.from, n), NoteEdit::moved(x::insert_map(t.from, n))))
        },
    )?;
    Ok(ChangedResult { changed })
}

#[command(
    id = "cell.blank.remove",
    precheck = precheck_blank_remove,
    kind = action,
    label = "Delete blank cell",
    scopes = [edit],
    undo = "Delete Blank Cell",
    needs_project,
    example(title = "Delete the blank cell at frame 7 of Bob", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 7}"#),
    gui = "Exposure Sheet and Timeline cell context: Delete Blank Cell (M5 C5.2)",
)]
pub(crate) fn cell_blank_remove(cx: &mut Cx, p: BlankParams) -> Result<ChangedResult, CommandError> {
    let t = cell_target(cx, p.element_ids.as_deref(), p.frame, p.frame)?;
    let mut budget = Budget::new("deleting blank cells");
    let n = p.count as usize;
    let changed = per_element(
        cx,
        &t,
        "cell.blank.remove",
        BLANKS,
        Some(SoundEdit::RemoveBlank { at: t.from, n }),
        &mut budget,
        &mut |c, b| {
            b.spend(c.frames.len() + n)?;
            x::remove_blank(&c.frames, t.from, n)
                .map(|f| (f, NoteEdit::moved(x::remove_map(t.from, t.from + n - 1))))
                .ok_or_else(|| {
                    err(
                        "cell.notBlank",
                        format!("a cell of frames {}-{} of element `{}` is not blank", t.from, t.from + n - 1, c.id),
                        json!({ "elementId": c.id.as_str(), "frame": t.from, "count": n }),
                    )
                })
        },
    )?;
    Ok(ChangedResult { changed })
}

// ----- sound columns (M5 ruling E-67 B) ---------------------------------------------------------------------------------

/// How insert cells, insert blank and delete blank move a sound column's cells.
#[derive(Debug, Clone, Copy)]
pub(crate) enum SoundEdit {
    /// `n` cells inserted before frame `at`.
    Insert { at: usize, n: usize },
    /// The `n` blank cells from frame `at` removed.
    RemoveBlank { at: usize, n: usize },
}

fn is_sound(doc: &Document, e: &Id) -> bool {
    doc.element(e).is_some_and(|x| *x.element_type() == ElementType::Sound)
}

/// A sound column's cells are its placements (10 §4.14; 04 §13.20 gives insert cells, insert blank and delete blank to
/// sound columns). An insertion moves the placements that start at or after it later; a deletion of blank cells moves
/// the following placements earlier, a lip-sync track's `producedFor.stopFrame` with its placement. An insertion
/// strictly inside a placement splits it there and moves its second part later, its in-point advanced (07 §7.2; M8
/// C8.1a closes SI-219 and SI-088). The patch and the changed window; the precheck and the handler both use it
/// (prechecks = handlers; the precheck's ids are placeholders, the handler's come from the context).
/// A sound column's patch and the frame window it changes (`None`: nothing moves).
pub(crate) type SoundPatch = (Vec<PatchOp>, Option<(usize, usize)>);

pub(crate) fn sound_shift(
    doc: &Document,
    e: &Id,
    edit: SoundEdit,
    ids: &mut dyn FnMut() -> Result<String, CommandError>,
) -> Result<SoundPatch, CommandError> {
    let j = doc.entry_raw_json(&EntryKey::Element(e.clone())).map_err(super::timing::internal)?;
    let items = j.get("placements").and_then(Value::as_array).cloned().unwrap_or_default();
    let frame_of = |it: &Value, k: &str| it.get(k).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
    let span = |it: &Value| (frame_of(it, "startFrame").unwrap_or(0), frame_of(it, "stopFrame").unwrap_or(0));
    let (first_moved, delta): (usize, i64) = match edit {
        SoundEdit::Insert { at, n } => return sound_insert(doc, e, &j, items, at, n, ids),
        SoundEdit::RemoveBlank { at, n } => {
            let last = at + n - 1;
            if items.iter().map(span).any(|(s, t)| s <= last && t >= at) {
                return Err(err(
                    "cell.notBlank",
                    format!("a cell of frames {at}-{last} of element `{e}` is not blank"),
                    json!({ "elementId": e.as_str(), "frame": at, "count": n }),
                ));
            }
            (last + 1, -i64::try_from(n).unwrap_or(i64::MAX))
        }
    };
    let moved = |v: usize| usize::try_from(i64::try_from(v).unwrap_or(i64::MAX).saturating_add(delta)).unwrap_or(0);
    let mut ops = Vec::new();
    let (mut lo, mut hi) = (usize::MAX, 0usize);
    for (i, it) in items.iter().enumerate() {
        let (s, t) = span(it);
        if s < first_moved {
            continue;
        }
        let (ns, nt) = (moved(s), moved(t));
        ops.push(op("replace", &format!("/placements/{i}/startFrame"), Some(json!(ns))));
        ops.push(op("replace", &format!("/placements/{i}/stopFrame"), Some(json!(nt))));
        if let Some(pf) = it
            .pointer("/mouthTrack/producedFor/stopFrame")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
        {
            ops.push(op(
                "replace",
                &format!("/placements/{i}/mouthTrack/producedFor/stopFrame"),
                Some(json!(moved(pf))),
            ));
        }
        lo = lo.min(s.min(ns));
        hi = hi.max(t.max(nt));
    }
    if ops.is_empty() {
        return Ok((ops, None));
    }
    super::timing::check_length(hi, e)?;
    Ok((ops, Some((lo.max(1), hi))))
}

/// [`sound_shift`]'s insertion: a placement the insertion falls strictly inside is split there (07 §7.2, the split of
/// `sound.placement.split`), then every placement starting at or after it moves later by `n`.
fn sound_insert(
    doc: &Document,
    e: &Id,
    before: &Value,
    items: Vec<Value>,
    at: usize,
    n: usize,
    ids: &mut dyn FnMut() -> Result<String, CommandError>,
) -> Result<SoundPatch, CommandError> {
    use super::sound_model::{set_span, span_of, split_value};
    let rate = super::sound_model::fps(doc);
    let (at32, n32) = (as_u32(at), as_u32(n));
    // Saturating: a placement pushed past the frame bound is refused by `check_length` below.
    let shift = |p: &mut Value| -> Result<(), CommandError> {
        let s = span_of(p);
        let (start, stop) = (s.start.saturating_add(n32), s.stop.saturating_add(n32));
        set_span(p, &tt_audio::timing::Span { start, stop, ..s });
        Ok(())
    };
    let mut list = Vec::with_capacity(items.len() + 2);
    let (mut lo, mut hi) = (usize::MAX, 0usize);
    for it in items {
        let s = span_of(&it);
        if s.start < at32 && at32 <= s.stop {
            let (head, tails) = split_value(&it, at32, rate, ids)?;
            list.push(head);
            for mut t in tails {
                shift(&mut t)?;
                hi = hi.max(span_of(&t).stop as usize);
                list.push(t);
            }
            lo = lo.min(at);
        } else if s.start >= at32 {
            let mut t = it;
            shift(&mut t)?;
            lo = lo.min(s.start as usize);
            hi = hi.max(span_of(&t).stop as usize);
            list.push(t);
        } else {
            list.push(it);
        }
    }
    if lo == usize::MAX {
        return Ok((Vec::new(), None));
    }
    super::timing::check_length(hi, e)?;
    let mut after = before.clone();
    if let Some(m) = after.as_object_mut() {
        m.insert("placements".into(), Value::Array(list));
    }
    let ops = tt_model::change::diff_json(before, &after, "", tt_model::types::ObjectType::Element);
    Ok((ops, Some((lo.max(1), hi))))
}

/// A placeholder id supplier for a precheck (its patch is never staged).
fn check_ids() -> impl FnMut() -> Result<String, CommandError> {
    || Ok("pl_precheck".to_owned())
}

/// Ids for the placements a handler's split creates.
fn placement_ids(cx: &mut Cx) -> impl FnMut() -> Result<String, CommandError> + '_ {
    move || Ok(cx.new_id(tt_model::types::ObjectType::SoundPlacement)?.as_str().to_owned())
}

/// Stages [`sound_shift`]'s patch and records the change.
fn sound_write(
    doc: &Document,
    e: &Id,
    edit: SoundEdit,
    ids: &mut dyn FnMut() -> Result<String, CommandError>,
    changes: &mut Changes,
    out: &mut Vec<CellChange>,
) -> Result<(), CommandError> {
    let (ops, window) = sound_shift(doc, e, edit, ids)?;
    if let Some((lo, hi)) = window {
        changes.push(EntryKey::Element(e.clone()), ops);
        out.push(CellChange { element_id: e.as_str().to_owned(), from: as_u32(lo), to: as_u32(hi) });
    }
    Ok(())
}

/// The kinds of a target, a sound column checked as its handler moves it (`sound`), any other as `applicable`.
fn precheck_kinds_or_sound(
    cx: &Cx,
    t: &CellTarget,
    command: &str,
    allowed: &[ElementType],
    sound: Option<SoundEdit>,
) -> Result<(), CommandError> {
    let doc = cx.document()?;
    for e in &t.elements {
        match sound {
            Some(edit) if is_sound(doc, e) => {
                sound_shift(doc, e, edit, &mut check_ids())?;
            }
            _ => applicable(doc, e, command, allowed)?,
        }
    }
    Ok(())
}

// ----- cell.range.add / .delete -------------------------------------------------------------------------------------------

/// Insert position (13.6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Position {
    /// Before the selected cell.
    Before,
    /// After the selected cell.
    #[default]
    After,
}

/// `cell.range.add` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RangeAddParams {
    /// Target elements (default: the selection, else the current element).
    #[serde(default)]
    element_ids: Option<Vec<String>>,
    /// Insert blank cells in every cell-based element of the scene (pegs, cameras and effects are not shifted).
    #[serde(default)]
    all_elements: bool,
    /// The selected cell (default: the first selected frame, else the current frame).
    #[serde(default)]
    frame: Option<i64>,
    /// Number of cells.
    #[serde(default = "one")]
    #[schemars(range(min = 1, max = 9999))]
    count: u32,
    /// Insert before or after the selected cell.
    #[serde(default)]
    position: Position,
    /// Each inserted cell gets a new empty drawing named after the highest numeric name (unavailable with
    /// `allElements`).
    #[serde(default)]
    named: bool,
}

/// `{from, to, drawingIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RangeAddResult {
    /// First inserted frame.
    from: u32,
    /// Last inserted frame.
    to: u32,
    /// Drawings created for named cells.
    drawing_ids: Vec<String>,
}

#[command(
    id = "cell.range.add",
    precheck = precheck_range_add,
    kind = action,
    label = "Insert cells",
    scopes = [edit],
    undo = "Insert Cells",
    needs_project,
    example(title = "Insert two named cells after frame 6 of Bob", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 6, "count": 2, "named": true}"#),
    example(title = "Insert three blank cells before frame 1 in every column", params = r#"{"allElements": true, "frame": 1, "count": 3, "position": "before"}"#),
    gui = "Exposure Sheet and Timeline cell context: Insert Cells (M5 C5.2)",
)]
pub(crate) fn cell_range_add(cx: &mut Cx, p: RangeAddParams) -> Result<RangeAddResult, CommandError> {
    if p.all_elements && p.named {
        return Err(err(
            codes::ARG_INVALID,
            "named cells are unavailable when inserting in all elements (04 §13.6)",
            json!({ "pointer": "/named" }),
        ));
    }
    let doc = cx.document()?.clone();
    let mut shifted: Vec<Id> = Vec::new();
    let mut t = if p.all_elements && p.element_ids.is_none() {
        let f = match p.frame {
            Some(v) => frame(v, "/frame")?,
            None => selected_cells(cx).map_or(cx.app().frame as usize, |s| s.1).max(1),
        };
        CellTarget { elements: Vec::new(), from: f, to: f }
    } else {
        cell_target(cx, p.element_ids.as_deref(), p.frame, p.frame)?
    };
    if p.all_elements {
        let scene = match t.elements.first() {
            Some(e) => doc.scene_of(e).cloned(),
            None => cx.app().scene.clone(),
        }
        .ok_or_else(no_target)?;
        let sc = doc.scene(&scene).ok_or_else(no_target)?;
        // Every cell-based column (media columns through their sequences, E-67). Sound placements that start at or
        // after the insertion point move later with the columns; one spanning it is split there (07 §7.2; SI-088).
        let mut cols = Vec::new();
        for e in sc.column_order() {
            let Some(el) = doc.element(e) else { continue };
            if super::timing::has_column(*el.element_type()) {
                cols.push(e.clone());
            } else {
                shifted.push(e.clone());
            }
        }
        t.elements = cols;
    }
    let at = match p.position {
        Position::Before => t.from,
        Position::After => t.from + 1,
    };
    let n = p.count as usize;
    let mut budget = Budget::new("inserting cells");
    let mut changes = Changes::default();
    let mut out = Vec::new();
    let mut created = Vec::new();
    let mut names_by_bank: BTreeMap<Id, Vec<String>> = BTreeMap::new();
    let mut created_by_bank: BTreeMap<Id, Vec<String>> = BTreeMap::new();
    for e in &t.elements {
        if !p.named && !p.all_elements && is_sound(&doc, e) {
            budget.spend(1)?;
            sound_write(&doc, e, SoundEdit::Insert { at, n }, &mut placement_ids(cx), &mut changes, &mut out)?;
            continue;
        }
        applicable(&doc, e, "cell.range.add", if p.named { VECTOR } else { BLANKS })?;
        let mut col = Column::read(&doc, e, &mut budget)?;
        budget.spend(col.frames.len() + n)?;
        let values: Vec<Option<u32>> = if p.named {
            let bank = bank_of_element(&doc, e)?;
            let taken = names_by_bank.entry(bank.clone()).or_insert_with(|| super::timing::bank_names(&doc, &bank));
            budget.spend(taken.len())?;
            let names = x::next_drawing_names(taken.iter().map(String::as_str), n);
            let mut v = Vec::new();
            for name in names {
                let d = add_drawing(cx, &mut changes, &bank, &name, None)?;
                taken.push(name);
                created.push(d.as_str().to_owned());
                created_by_bank.entry(bank.clone()).or_default().push(d.as_str().to_owned());
                v.push(Some(col.intern(&d)));
            }
            v
        } else {
            vec![None; n]
        };
        // Inserting past the last exposure pads with blanks only when drawings are inserted.
        let after = x::insert(&col.frames, at, &values);
        write_cells(cx, &col, &after, &mut changes, &mut out)?;
        write_notes(&doc, e, &NoteEdit::moved(x::insert_map(at, n)), &mut changes, &mut out)?;
    }
    for e in &shifted {
        // Sound placements move with the columns; one the insertion falls inside is split there (07 §7.2, SI-088).
        if is_sound(&doc, e) {
            budget.spend(1)?;
            sound_write(&doc, e, SoundEdit::Insert { at, n }, &mut placement_ids(cx), &mut changes, &mut out)?;
        }
    }
    changes.stage(cx)?;
    emit_cells(cx, &out)?;
    // One event per bank with that bank's drawings, to each element of its clone group (C31-R1-03).
    for (bank, ids) in &created_by_bank {
        emit_bank(cx, &doc, bank, ids, "created");
    }
    Ok(RangeAddResult { from: as_u32(at), to: as_u32(at + n - 1), drawing_ids: created })
}

/// `cell.range.delete` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RangeDeleteParams {
    /// Target elements (default: the selection, else the current element).
    #[serde(default)]
    element_ids: Option<Vec<String>>,
    /// First frame.
    #[serde(default)]
    from: Option<i64>,
    /// Last frame.
    #[serde(default)]
    to: Option<i64>,
    /// Remove the cells and shift the following cells earlier (`true`), or clear them to blanks (`false`).
    #[serde(default)]
    shift: bool,
}

#[command(
    id = "cell.range.delete",
    precheck = precheck_range_delete,
    kind = action,
    label = "Delete cells",
    agent_only = "ruling E-55: the explicit-target form; the window sends edit.* in both cell contexts (E-5, E-17; c51_timeline.rs equivalence tests)",
    scopes = [edit],
    undo = "Delete Cells",
    needs_project,
    example(title = "Clear frames 1-3 of Bob", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 3}"#),
    example(title = "Remove frames 1-3 of Bob and close the gap", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 3, "shift": true}"#),
)]
pub(crate) fn cell_range_delete(cx: &mut Cx, p: RangeDeleteParams) -> Result<ChangedResult, CommandError> {
    let t = cell_target(cx, p.element_ids.as_deref(), p.from, p.to)?;
    let mut budget = Budget::new("deleting cells");
    let changed = per_element(cx, &t, "cell.range.delete", BLANKS, None, &mut budget, &mut |c, b| {
        b.spend(c.frames.len())?;
        let notes = if p.shift {
            NoteEdit::moved(x::remove_map(t.from, t.to))
        } else {
            NoteEdit { clear_old: vec![(t.from, t.to)], ..NoteEdit::none() }
        };
        Ok((x::delete_range(&c.frames, t.from, t.to, p.shift), notes))
    })?;
    Ok(ChangedResult { changed })
}

// ----- transfer options (04 §17.3) ---------------------------------------------------------------------------------------

/// Peg key groups of the transfer options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct PegKeys {
    /// Motion keyframes.
    motion: bool,
    /// Rotation keyframes.
    rotation: bool,
    /// Scale keyframes.
    scale: bool,
    /// Pivot keyframes.
    pivot: bool,
    /// Velocity keyframes.
    velocity: bool,
    /// Skew keyframes.
    skew: bool,
}

impl Default for PegKeys {
    fn default() -> Self {
        Self { motion: true, rotation: true, scale: true, pivot: true, velocity: true, skew: true }
    }
}

/// The transfer options object (04 §17.3, 11.14); omitted fields take the defaults of 11.14.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase", default)]
pub(crate) struct TransferOptions {
    /// Same-named drawings in the destination bank are overwritten (otherwise new drawings are created).
    overwrite_drawings: bool,
    /// Paste inserts cells and cut/move removes them (following cells shift); off: overwrite / clear.
    exposure: bool,
    /// Extend transferred exposures up to the destination frame.
    auto_extend: bool,
    /// Update palette colours from templates.
    update_colours: bool,
    /// Replace keyframe properties at and after the current frame.
    keyframe_substitution: bool,
    /// Add keyframes at the start and end of the transferred range.
    boundary_keys: bool,
    /// Peg key groups.
    peg_keys: PegKeys,
}

impl Default for TransferOptions {
    fn default() -> Self {
        Self {
            overwrite_drawings: false,
            exposure: true,
            auto_extend: false,
            update_colours: false,
            keyframe_substitution: false,
            boundary_keys: false,
            peg_keys: PegKeys::default(),
        }
    }
}

impl TransferOptions {
    /// Options that do not apply to a cell transfer, set to a non-default value (reported as warnings).
    fn not_applied(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.auto_extend {
            v.push("autoExtend");
        }
        if self.update_colours {
            v.push("updateColours");
        }
        if self.keyframe_substitution {
            v.push("keyframeSubstitution");
        }
        if self.boundary_keys {
            v.push("boundaryKeys");
        }
        v
    }
}

fn warn_options(cx: &mut Cx, o: &TransferOptions) {
    warn_options_but(cx, o, &[]);
}

/// [`warn_options`] for a command that applies some of those options itself (`cell.clipboard.apply`: `autoExtend`).
fn warn_options_but(cx: &mut Cx, o: &TransferOptions, applied: &[&str]) {
    for name in o.not_applied().into_iter().filter(|n| !applied.contains(n)) {
        cx.warn(
            "cell.optionNotApplied",
            format!(
                "transfer option `{name}` applies to templates and keyframes, not to a cell transfer; it was ignored"
            ),
            Vec::new(),
        );
    }
}

use super::transfer::compatible;

fn type_mismatch(from: &Id, to: &Id, a: ElementType, b: ElementType) -> CommandError {
    super::transfer::type_mismatch(from.as_str(), to.as_str(), a, b)
}

// ----- cell.range.move ----------------------------------------------------------------------------------------------------

/// Transfer mode (11.13).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum MoveMode {
    /// Move the exposures.
    #[default]
    Move,
    /// Copy them (same drawings within the bank, copies elsewhere).
    Copy,
    /// Reference the same drawings (same element or clone group only).
    Link,
    /// Copy as new drawings.
    CopyNew,
}

/// `cell.range.move` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RangeMoveParams {
    /// Source elements (several: they map onto consecutive Exposure Sheet columns from the target).
    #[schemars(length(min = 1))]
    source_element_ids: Vec<String>,
    /// First source frame.
    from: i64,
    /// Last source frame.
    to: i64,
    /// Target element (default: each source element itself).
    #[serde(default)]
    target_element_id: Option<String>,
    /// Target frame (in the column as it is before the move).
    target_frame: i64,
    /// Move, copy, link or copy as new drawings.
    #[serde(default)]
    mode: MoveMode,
    /// Transfer options (04 §17.3). Omitted members: those stored for drag and drop, else 04 §11.14's defaults
    /// (overwrite existing drawings and update colours off; ruling E-19, SI-201).
    #[serde(default)]
    #[schemars(with = "Option<TransferOptions>")]
    options: Option<Value>,
}

/// `{from, to, createdDrawingIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RangeMoveResult {
    /// First target frame.
    from: u32,
    /// Last target frame.
    to: u32,
    /// Drawings created in target banks.
    created_drawing_ids: Vec<String>,
}

#[command(
    id = "cell.range.move",
    kind = action,
    label = "Move cells",
    scopes = [edit],
    undo = "Move Cells",
    needs_project,
    example(title = "Move Bob's frames 1-6 to frame 45", params = r#"{"sourceElementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 6, "targetFrame": 45}"#),
    example(title = "Copy frames 1-6 of Bob into the Notes annotation column as new drawings", params = r#"{"sourceElementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 6, "targetElementId": "scene:\"Intro\"/element:\"Notes\"", "targetFrame": 1, "mode": "copy"}"#),
    gui = "Exposure Sheet and Timeline: drag selected cells (M5 C5.1, C5.2)",
)]
pub(crate) fn cell_range_move(cx: &mut Cx, p: RangeMoveParams) -> Result<RangeMoveResult, CommandError> {
    let from = frame(p.from, "/from")?;
    let to = frame(p.to, "/to")?;
    if to < from {
        return Err(err(codes::ARG_INVALID, "`to` is before `from`", json!({ "pointer": "/to" })));
    }
    let target_frame = frame(p.target_frame, "/targetFrame")?;
    let opts =
        super::transfer_options::cell_options(cx, super::transfer_options::Operation::DragDrop, p.options.as_ref())?;
    warn_options(cx, &opts);
    let doc = cx.document()?.clone();
    let mut sources = Vec::new();
    for (i, r) in p.source_element_ids.iter().enumerate() {
        let id = element_id(cx, r, &format!("/sourceElementIds/{i}"))?;
        if !sources.contains(&id) {
            sources.push(id);
        }
    }
    // Target columns: the target and the following Exposure Sheet columns, one per source.
    let targets: Vec<Id> = match &p.target_element_id {
        None => sources.clone(),
        Some(r) => {
            let t = element_id(cx, r, "/targetElementId")?;
            let scene = doc.scene_of(&t).and_then(|s| doc.scene(s)).ok_or_else(no_target)?;
            let order = scene.column_order();
            let start = order.iter().position(|c| *c == t).ok_or_else(|| {
                err(
                    "element.notCellBased",
                    "the target is not an Exposure Sheet column",
                    json!({ "pointer": "/targetElementId" }),
                )
            })?;
            let v: Vec<Id> = order.iter().skip(start).take(sources.len()).cloned().collect();
            if v.len() < sources.len() {
                return Err(err(
                    codes::ARG_INVALID,
                    format!("{} source columns do not fit from the target column", sources.len()),
                    json!({ "pointer": "/sourceElementIds", "available": v.len() }),
                ));
            }
            v
        }
    };
    let mut budget = Budget::new("moving cells");
    let len = to - from + 1;
    // 1. Validate every pair and snapshot every source once, from the document as it was (C31-R1-07): later
    //    writes never feed later reads, whatever the overlap or iteration direction.
    let mut picked: Vec<Vec<Option<Id>>> = Vec::with_capacity(sources.len());
    let mut notes_of: Vec<Vec<(usize, String)>> = Vec::with_capacity(sources.len());
    let mut payload = super::transfer::ArtPayload::of(&doc);
    for (s, t) in sources.iter().zip(targets.iter()) {
        applicable(&doc, s, "cell.range.move", LABELLED)?;
        applicable(&doc, t, "cell.range.move", LABELLED)?;
        let st = *element(&doc, s)?.element_type();
        let tt = *element(&doc, t)?.element_type();
        if !compatible(st, tt) {
            return Err(type_mismatch(s, t, st, tt));
        }
        if p.mode == MoveMode::Link && bank_of_element(&doc, s)? != bank_of_element(&doc, t)? {
            return Err(err(
                "cell.linkNotPossible",
                "linked cells must stay within one element or clone group (shared drawing bank)",
                json!({ "sourceElementId": s.as_str(), "targetElementId": t.as_str() }),
            ));
        }
        let col = Column::read(&doc, s, &mut budget)?;
        budget.spend(len)?;
        let cells: Vec<Option<Id>> =
            x::slice(&col.frames, from, to).into_iter().map(|c| c.and_then(|i| col.drawing(i).cloned())).collect();
        for d in cells.iter().flatten() {
            payload.capture_drawing(cx, &doc, d)?;
        }
        picked.push(cells);
        notes_of.push(notes_in(&doc, s, from, to));
    }
    // 2. Mutable destination columns, read once.
    let mut cols: BTreeMap<Id, (Column, Vec<Option<u32>>, NoteEdit)> = BTreeMap::new();
    for id in sources.iter().chain(targets.iter()) {
        if !cols.contains_key(id) {
            let c = Column::read(&doc, id, &mut budget)?;
            let f = c.frames.clone();
            cols.insert(id.clone(), (c, f, NoteEdit::none()));
        }
    }
    // 3. Move: remove every source range first.
    if p.mode == MoveMode::Move {
        for s in &sources {
            let (_, sf, notes) = cols.get_mut(s).ok_or_else(|| super::timing::internal("column"))?;
            *sf = x::delete_range(sf, from, to, opts.exposure);
            if opts.exposure {
                notes.map.then(x::remove_map(from, to));
            } else {
                notes.clear_old.push((from, to));
            }
        }
    }
    // 4. Place every snapshot; one drawing transfer per destination bank for the whole command.
    let mut transfers: BTreeMap<Id, super::transfer::Transfer> = BTreeMap::new();
    let mut changes = Changes::default();
    let mut out = Vec::new();
    for (i, t) in targets.iter().enumerate() {
        // A target that was itself a moved source has lost the moved range: its target frame shifts with it.
        let mut tf = target_frame;
        if p.mode == MoveMode::Move && opts.exposure && sources.contains(t) {
            if tf > to {
                tf -= len;
            } else if tf > from {
                tf = from;
            }
        }
        let tbank = bank_of_element(&doc, t)?;
        let transfer = transfers.entry(tbank.clone()).or_insert_with(|| {
            super::transfer::Transfer::new(&doc, tbank.clone(), super::transfer::Naming::NextNumeric)
        });
        let policy = super::transfer::Policy {
            reuse: p.mode != MoveMode::CopyNew,
            fresh: p.mode == MoveMode::CopyNew,
            overwrite: opts.overwrite_drawings,
        };
        let mut mapped = Vec::with_capacity(len);
        for c in &picked[i] {
            mapped.push(match c {
                Some(d) => Some(transfer.place(cx, &doc, &payload, &mut changes, d, policy)?),
                None => None,
            });
        }
        let (tcol, tframes, notes) = cols.get_mut(t).ok_or_else(|| super::timing::internal("column"))?;
        let values: Vec<Option<u32>> = mapped.iter().map(|m| m.as_ref().map(|d| tcol.intern(d))).collect();
        if !opts.exposure {
            // Overwriting cells that show locked drawings is refused (04 §13.16).
            for c in x::slice(tframes, tf, tf + len - 1).into_iter().flatten() {
                if let Some(d) = tcol.drawing(c)
                    && doc.drawing(d).is_some_and(|x| *x.locked())
                {
                    return Err(locked(&doc, d));
                }
            }
        }
        budget.spend(tframes.len() + len)?;
        *tframes = if opts.exposure { x::insert(tframes, tf, &values) } else { x::overwrite(tframes, tf, &values) };
        if opts.exposure {
            notes.map.then(x::insert_map(tf, len));
        } else {
            notes.clear_new.push((tf, tf + len - 1));
        }
        notes.set.extend(notes_of[i].iter().map(|(k, text)| (tf + k, text.clone())));
        out.push((tf, tf + len - 1));
    }
    let mut cells = Vec::new();
    for (col, after, notes) in cols.values() {
        budget.spend(after.len())?;
        write_column(col, after, &mut changes, &mut cells)?;
        write_notes(&doc, &col.id, notes, &mut changes, &mut cells)?;
    }
    let created: Vec<String> = transfers.values().flat_map(|t| t.created.clone()).collect();
    changes.stage(cx)?;
    emit_cells(cx, &cells)?;
    for t in transfers.values() {
        super::timing::emit_bank(cx, &doc, &t.bank, &t.created, "created");
    }
    let (a, b) = out.first().copied().unwrap_or((target_frame, target_frame + len - 1));
    Ok(RangeMoveResult { from: as_u32(a), to: as_u32(b), created_drawing_ids: created })
}

// ----- cell.label.set ------------------------------------------------------------------------------------------------------

/// `cell.label.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct LabelParams {
    /// Target elements (default: the selection, else the current element).
    #[serde(default)]
    element_ids: Option<Vec<String>>,
    /// First frame.
    #[serde(default)]
    from: Option<i64>,
    /// Last frame.
    #[serde(default)]
    to: Option<i64>,
    /// Drawing name in each element's bank.
    #[serde(default)]
    drawing: Option<String>,
    /// Drawing ID or path (it must belong to the element's bank).
    #[serde(default)]
    drawing_id: Option<String>,
    /// Step through the bank (natural name order) from the drawing at `from` (−1 000 000 … 1 000 000).
    #[serde(default)]
    #[schemars(range(min = -1_000_000, max = 1_000_000))]
    step: Option<i64>,
    /// Create an empty drawing for an unknown name (drawing and annotation elements).
    #[serde(default)]
    create_missing: bool,
}

/// `{drawingId, name, changed}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LabelResult {
    /// The drawing now exposed (first element).
    drawing_id: String,
    /// Its name.
    name: String,
    /// Changed windows.
    changed: Vec<CellChange>,
}

#[command(
    id = "cell.label.set",
    precheck = precheck_label,
    kind = action,
    label = "Change label",
    scopes = [edit],
    undo = "Change Label",
    needs_project,
    example(title = "Expose drawing 10 in Bob's frames 1-6", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 6, "drawing": "10"}"#),
    example(title = "Create drawing 11 and expose it in frames 7-8", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 7, "to": 8, "drawing": "11", "createMissing": true}"#),
    example(title = "Step to the next drawing of the bank in frames 1-6", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 6, "step": 1}"#),
    gui = "Exposure Sheet: type in a cell; Cells panel: drawing name field and slider (M5 C5.2)",
)]
pub(crate) fn cell_label_set(cx: &mut Cx, p: LabelParams) -> Result<LabelResult, CommandError> {
    let given = usize::from(p.drawing.is_some()) + usize::from(p.drawing_id.is_some()) + usize::from(p.step.is_some());
    if given != 1 {
        return Err(err(
            codes::ARG_INVALID,
            "give exactly one of `drawing`, `drawingId` and `step`",
            json!({ "pointer": "", "given": given }),
        ));
    }
    let t = cell_target(cx, p.element_ids.as_deref(), p.from, p.to)?;
    let doc = cx.document()?.clone();
    let by_id = match &p.drawing_id {
        Some(r) => Some(drawing_id(cx, r, "/drawingId")?),
        None => None,
    };
    let mut budget = Budget::new("changing labels");
    let mut changes = Changes::default();
    let mut out = Vec::new();
    let mut first: Option<(Id, String)> = None;
    let mut created = BTreeMap::new();
    for e in &t.elements {
        applicable(&doc, e, "cell.label.set", LABELLED)?;
        let bank = bank_of_element(&doc, e)?;
        let mut col = Column::read(&doc, e, &mut budget)?;
        let d: Id = if let Some(d) = &by_id {
            if doc.bank_of(d) != Some(&bank) {
                return Err(drawing_not_found(doc.drawing(d).map_or("", |x| x.name().as_str()), e, "/drawingId"));
            }
            d.clone()
        } else if let Some(name) = &p.drawing {
            let name = drawing_name(name, "/drawing")?;
            match super::timing::drawing_named(&doc, &bank, &name)
                .or_else(|| created.get(&(bank.clone(), name.clone())).cloned())
            {
                Some(d) => d,
                None if p.create_missing && VECTOR.contains(element(&doc, e)?.element_type()) => {
                    let d = add_drawing(cx, &mut changes, &bank, &name, None)?;
                    created.insert((bank.clone(), name.clone()), d.clone());
                    d
                }
                None => return Err(drawing_not_found(&name, e, "/drawing")),
            }
        } else {
            let step = p.step.unwrap_or(0);
            let order = bank_order(&doc, &bank);
            budget.spend(order.len())?;
            let cur = x::at(&col.frames, t.from).and_then(|i| col.drawing(i).cloned()).ok_or_else(|| {
                err(
                    "cell.notApplicable",
                    format!("the cell at frame {} is blank: there is no drawing to step from", t.from),
                    json!({ "elementId": e.as_str(), "frame": t.from, "reason": "blank" }),
                )
            })?;
            let base = i64::try_from(order.iter().position(|(d, _)| *d == cur).unwrap_or(0)).unwrap_or(i64::MAX);
            let j =
                base.checked_add(step).and_then(|i| usize::try_from(i).ok()).filter(|j| *j < order.len()).ok_or_else(
                    || {
                        err(
                            "cell.drawingNotFound",
                            format!(
                                "stepping {step} from the drawing at frame {} leaves the bank ({} drawings)",
                                t.from,
                                order.len()
                            ),
                            json!({ "pointer": "/step", "elementId": e.as_str(), "step": step }),
                        )
                    },
                )?;
            order[j].0.clone()
        };
        let name = doc.drawing(&d).map(|x| x.name().clone()).or_else(|| p.drawing.clone()).unwrap_or_default();
        first.get_or_insert((d.clone(), name));
        let i = col.intern(&d);
        budget.spend(col.frames.len().max(t.to))?;
        let values = vec![Some(i); t.to - t.from + 1];
        let after = x::overwrite(&col.frames, t.from, &values);
        write_column(&col, &after, &mut changes, &mut out)?;
    }
    changes.stage(cx)?;
    emit_cells(cx, &out)?;
    let mut by_bank: BTreeMap<&Id, Vec<String>> = BTreeMap::new();
    for ((bank, _), d) in &created {
        by_bank.entry(bank).or_default().push(d.as_str().to_owned());
    }
    for (bank, ids) in by_bank {
        emit_bank(cx, &doc, bank, &ids, "created");
    }
    let (d, name) = first.ok_or_else(no_target)?;
    Ok(LabelResult { drawing_id: d.as_str().to_owned(), name, changed: out })
}

// ----- cell.drawing.duplicate ---------------------------------------------------------------------------------------------

/// `cell.drawing.duplicate` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DuplicateParams {
    /// Target element (default: the selection, else the current element).
    #[serde(default)]
    element_id: Option<String>,
    /// First frame (its drawing is copied).
    #[serde(default)]
    from: Option<i64>,
    /// Last frame of the cells that show the copy.
    #[serde(default)]
    to: Option<i64>,
    /// Name of the copy (default: the next free name).
    #[serde(default)]
    name: Option<String>,
}

/// `{drawingId, name}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DrawingResult {
    /// The new drawing.
    drawing_id: String,
    /// Its name.
    name: String,
}

#[command(
    id = "cell.drawing.duplicate",
    precheck = precheck_drawing_duplicate,
    kind = action,
    label = "Duplicate drawing",
    scopes = [edit],
    undo = "Duplicate Drawing",
    needs_project,
    example(title = "Duplicate the drawing at frames 3-4 of Bob and expose the copy there", params = r#"{"elementId": "scene:\"Intro\"/element:\"Bob\"", "from": 3, "to": 4}"#),
    gui = "Exposure Sheet and Timeline cell context: Duplicate Drawing (M5 C5.2)",
)]
pub(crate) fn cell_drawing_duplicate(cx: &mut Cx, p: DuplicateParams) -> Result<DrawingResult, CommandError> {
    let one = p.element_id.as_ref().map(|e| vec![e.clone()]);
    let t = cell_target(cx, one.as_deref(), p.from, p.to)?;
    let doc = cx.document()?.clone();
    let mut budget = Budget::new("duplicating a drawing");
    let mut changes = Changes::default();
    let mut out = Vec::new();
    let mut first: Option<(Id, String)> = None;
    let mut by_bank: BTreeMap<Id, Vec<String>> = BTreeMap::new();
    let mut created_ids: BTreeMap<Id, Vec<String>> = BTreeMap::new();
    // Every selected column independently (04 §13 general rule; C31-R1-15); clones duplicate into one bank.
    for e in &t.elements {
        applicable(&doc, e, "cell.drawing.duplicate", VECTOR)?;
        let bank = bank_of_element(&doc, e)?;
        let mut col = Column::read(&doc, e, &mut budget)?;
        let orig_i = x::at(&col.frames, t.from).ok_or_else(|| {
            err(
                "cell.notApplicable",
                format!("the cell at frame {} is blank: there is no drawing to duplicate", t.from),
                json!({ "elementId": e.as_str(), "frame": t.from, "reason": "blank" }),
            )
        })?;
        let orig = col.drawing(orig_i).cloned().ok_or_else(|| super::timing::internal("drawing index"))?;
        let mut names = super::timing::bank_names(&doc, &bank);
        names.extend(by_bank.get(&bank).into_iter().flatten().cloned());
        budget.spend(names.len())?;
        let name = match &p.name {
            Some(n) if t.elements.len() == 1 => {
                let n = drawing_name(n, "/name")?;
                if names.contains(&n) {
                    return Err(err(
                        "drawing.nameDuplicate",
                        format!("drawing `{n}` already exists in the bank; choose a different name"),
                        json!({ "pointer": "/name", "name": n }),
                    ));
                }
                n
            }
            Some(_) => {
                return Err(err(
                    codes::ARG_INVALID,
                    "`name` names one copy; omit it when duplicating in several columns",
                    json!({ "pointer": "/name", "columns": t.elements.len() }),
                ));
            }
            None => x::next_drawing_name(names.iter().map(String::as_str)),
        };
        let json = doc.entry_raw_json(&EntryKey::Drawing(orig.clone())).map_err(super::timing::internal)?;
        let copy = add_drawing(cx, &mut changes, &bank, &name, Some(&json))?;
        by_bank.entry(bank.clone()).or_default().push(name.clone());
        created_ids.entry(bank.clone()).or_default().push(copy.as_str().to_owned());
        let ci = col.intern(&copy);
        let mut after = col.frames.clone();
        budget.spend(after.len())?;
        for c in after.iter_mut().take(t.to).skip(t.from - 1) {
            if *c == Some(orig_i) {
                *c = Some(ci);
            }
        }
        write_column(&col, &after, &mut changes, &mut out)?;
        first.get_or_insert((copy, name));
    }
    let (d, name) = first.ok_or_else(no_target)?;
    changes.stage(cx)?;
    emit_cells(cx, &out)?;
    for (bank, ids) in &created_ids {
        emit_bank(cx, &doc, bank, ids, "created");
    }
    Ok(DrawingResult { drawing_id: d.as_str().to_owned(), name })
}

// ----- cell.cycle.create -----------------------------------------------------------------------------------------------------

/// `cell.cycle.create` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CycleParams {
    /// Target element (default: the selection, else the current element).
    #[serde(default)]
    element_id: Option<String>,
    /// First frame of the pattern.
    #[serde(default)]
    from: Option<i64>,
    /// Last frame of the pattern.
    #[serde(default)]
    to: Option<i64>,
    /// How many times the range appears in total (1 = no change).
    #[schemars(range(min = 1, max = 999))]
    cycles: u32,
}

/// `{from, to}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct WindowResult {
    /// First frame.
    from: u32,
    /// Last frame.
    to: u32,
}

#[command(
    id = "cell.cycle.create",
    precheck = precheck_cycle_create,
    kind = action,
    label = "Create cycle",
    scopes = [edit],
    undo = "Create Cycle",
    needs_project,
    example(title = "Repeat Bob's frames 1-8 three times in total", params = r#"{"elementId": "scene:\"Intro\"/element:\"Bob\"", "from": 1, "to": 8, "cycles": 3}"#),
    gui = "Exposure Sheet and Timeline cell context: Create Cycle (M5 C5.2)",
)]
pub(crate) fn cell_cycle_create(cx: &mut Cx, p: CycleParams) -> Result<WindowResult, CommandError> {
    let one = p.element_id.as_ref().map(|e| vec![e.clone()]);
    // Every selected column independently (04 §13 general rule; C31-R1-15).
    let t = cell_target(cx, one.as_deref(), p.from, p.to)?;
    let len = t.to - t.from + 1;
    let k = p.cycles as usize;
    let mut budget = Budget::new("creating a cycle");
    budget.spend(len.saturating_mul(k).saturating_mul(t.elements.len()))?;
    if t.to.saturating_add(len.saturating_mul(k - 1)) > x::MAX_FRAMES {
        let e = t.elements.first().cloned().ok_or_else(no_target)?;
        super::timing::check_length(t.to.saturating_add(len.saturating_mul(k - 1)), &e)?;
    }
    per_element(cx, &t, "cell.cycle.create", EXPOSED, None, &mut budget, &mut |c, b| {
        b.spend(c.frames.len() + len * k)?;
        Ok((x::cycle(&c.frames, t.from, t.to, k), NoteEdit::moved(x::insert_map(t.to + 1, len * (k - 1)))))
    })?;
    Ok(WindowResult { from: as_u32(t.from), to: as_u32(t.from + len * k - 1) })
}

// ----- cell.columnate.apply ----------------------------------------------------------------------------------------------------

/// Columnate loop mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ColumnateLoop {
    /// One pass.
    #[default]
    None,
    /// Restart from the first drawing each loop.
    Continuous,
    /// Forward then backward, without repeating the end drawings.
    ForwardBackward,
}

/// Columnate placement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Placement {
    /// Overwrite the cells the cycle covers.
    #[default]
    Overwrite,
    /// Insert at the frame; following cells shift later.
    Insert,
}

/// `cell.columnate.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ColumnateParams {
    /// Target element (default: the selection, else the current element).
    #[serde(default)]
    element_id: Option<String>,
    /// First frame (default: the first selected frame, else the current frame).
    #[serde(default)]
    frame: Option<i64>,
    /// First drawing (name in the bank).
    first_drawing: String,
    /// Last drawing (name in the bank; before the first = reversed order).
    last_drawing: String,
    /// Frames each drawing is exposed.
    #[serde(default = "one")]
    #[schemars(range(min = 1, max = 9999))]
    expose_each: u32,
    /// Frames the final drawing of the whole cycle is exposed (default: `exposeEach`).
    #[serde(default)]
    #[schemars(range(min = 1, max = 9999))]
    expose_last: Option<u32>,
    /// Loop mode.
    #[serde(default)]
    loop_mode: ColumnateLoop,
    /// Loops (continuous and forward-backward).
    #[serde(default)]
    #[schemars(range(min = 1, max = 999))]
    loops: Option<u32>,
    /// Total frames (recomputes the loops; the last loop is truncated).
    #[serde(default)]
    #[schemars(range(min = 1, max = 100_000))]
    total_frames: Option<u32>,
    /// Overwrite or insert.
    #[serde(default)]
    placement: Placement,
    /// Compute and return the cycle without applying it.
    #[serde(default)]
    dry_run: bool,
}

/// One drawing of the computed cycle.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SequenceItem {
    /// Drawing name.
    drawing: String,
    /// First frame.
    from: u32,
    /// Last frame.
    to: u32,
}

/// `{from, to, totalFrames, loops, sequence}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ColumnateResult {
    /// First frame.
    from: u32,
    /// Last frame.
    to: u32,
    /// Total frames.
    total_frames: u32,
    /// Loops.
    #[schemars(range(min = 1, max = 999))]
    loops: u32,
    /// The drawings with their frames.
    sequence: Vec<SequenceItem>,
}

#[command(
    id = "cell.columnate.apply",
    precheck = precheck_columnate,
    kind = action,
    label = "Columnate",
    scopes = [edit],
    undo = "Columnate",
    needs_project,
    example(title = "Write drawings 1 to 10 on twos, forward-backward twice, from frame 1", params = r#"{"elementId": "scene:\"Intro\"/element:\"Bob\"", "frame": 1, "firstDrawing": "1", "lastDrawing": "10", "exposeEach": 2, "loopMode": "forwardBackward", "loops": 2}"#),
    example(title = "Preview a 10-frame continuous cycle without applying it", params = r#"{"elementId": "scene:\"Intro\"/element:\"Bob\"", "frame": 1, "firstDrawing": "1", "lastDrawing": "10", "loopMode": "continuous", "totalFrames": 10, "dryRun": true}"#),
    gui = "Exposure Sheet and Timeline cell context: Columnate dialog (M5 C5.2)",
)]
pub(crate) fn cell_columnate_apply(cx: &mut Cx, p: ColumnateParams) -> Result<ColumnateResult, CommandError> {
    let one = p.element_id.as_ref().map(|e| vec![e.clone()]);
    let t = cell_target(cx, one.as_deref(), p.frame, p.frame)?;
    let doc = cx.document()?.clone();
    let mode = match p.loop_mode {
        ColumnateLoop::None => LoopMode::None,
        ColumnateLoop::Continuous => LoopMode::Continuous,
        ColumnateLoop::ForwardBackward => LoopMode::ForwardBackward,
    };
    let each = p.expose_each as usize;
    let last = p.expose_last.map_or(each, |l| l as usize);
    let loops = p.loops.map_or(1, |l| l as usize);
    let mut budget = Budget::new("columnating");
    let mut changes = Changes::default();
    let mut out = Vec::new();
    let mut result: Option<ColumnateResult> = None;
    // Every selected column independently (04 §13 general rule; C31-R1-15); the drawings are named per bank.
    for e in &t.elements {
        applicable(&doc, e, "cell.columnate.apply", EXPOSED)?;
        let mut col = Column::read(&doc, e, &mut budget)?;
        // The drawings in bank order; a media column's are the frames of its linked source, named by their number
        // (E-67: 10 §4.15 gives media sequences of a source, not a bank).
        let source = col.media.as_ref().map(|m| m.asset_at(&col.frames, t.from));
        let order: Vec<(Option<Id>, String)> = match &source {
            None => {
                let bank = bank_of_element(&doc, e)?;
                bank_order(&doc, &bank).into_iter().map(|(d, n)| (Some(d), n)).collect()
            }
            Some(_) => Vec::new(),
        };
        budget.spend(order.len())?;
        let find = |name: &str, pointer: &str| -> Result<usize, CommandError> {
            match &source {
                None => order.iter().position(|(_, n)| n == name).ok_or_else(|| drawing_not_found(name, e, pointer)),
                Some(asset) => match (asset, name.parse::<usize>()) {
                    (Some(_), Ok(n)) if (1..=x::MAX_FRAMES).contains(&n) => Ok(n - 1),
                    _ => Err(drawing_not_found(name, e, pointer)),
                },
            }
        };
        let a = find(&p.first_drawing, "/firstDrawing")?;
        let b = find(&p.last_drawing, "/lastDrawing")?;
        let drawings: Vec<usize> = if a <= b { (a..=b).collect() } else { (b..=a).rev().collect() };
        // The cycle's length before it is built (refuse oversized cycles first; saturating products).
        let unit = if mode == LoopMode::ForwardBackward && drawings.len() > 2 {
            2 * drawings.len() - 2
        } else {
            drawings.len()
        };
        let pass = unit
            .saturating_mul(if mode == LoopMode::None { 1 } else { loops })
            .saturating_sub(1)
            .saturating_mul(each)
            .saturating_add(last);
        // Total frames take precedence (SI-095); a single pass is never extended, so a larger count is refused.
        if mode == LoopMode::None
            && let Some(tf) = p.total_frames
            && tf as usize > pass
        {
            return Err(err(
                codes::ARG_INVALID,
                format!(
                    "one pass has {pass} frames; a larger total needs the continuous or forward-backward loop mode"
                ),
                json!({ "pointer": "/totalFrames", "maximum": pass, "loopMode": "none" }),
            ));
        }
        let predicted = p.total_frames.map_or(pass, |tf| tf as usize);
        if t.from.saturating_add(predicted).saturating_sub(1) > x::MAX_FRAMES {
            super::timing::check_length(t.from.saturating_add(predicted).saturating_sub(1), e)?;
        }
        budget.spend(predicted)?;
        let c = x::columnate(&drawings, mode, each, last, loops, p.total_frames.map(|v| v as usize));
        let mut sequence = Vec::new();
        let mut f = t.from;
        let mut values = Vec::with_capacity(c.total_frames);
        for (i, n) in &c.sequence {
            let (name, idx) = match (&source, &mut col.media) {
                (Some(Some(asset)), Some(m)) => {
                    let frame = as_u32(*i + 1);
                    (frame.to_string(), m.intern(asset, frame))
                }
                _ => {
                    let (d, name) = order.get(*i).ok_or_else(|| super::timing::internal("columnate index"))?;
                    let d = d.clone().ok_or_else(|| super::timing::internal("columnate drawing"))?;
                    (name.clone(), col.intern(&d))
                }
            };
            sequence.push(SequenceItem { drawing: name, from: as_u32(f), to: as_u32(f + n - 1) });
            values.extend(std::iter::repeat_n(Some(idx), *n));
            f += n;
        }
        let (after, notes) = match p.placement {
            Placement::Overwrite => (x::overwrite(&col.frames, t.from, &values), NoteEdit::none()),
            Placement::Insert => {
                (x::insert(&col.frames, t.from, &values), NoteEdit::moved(x::insert_map(t.from, c.total_frames)))
            }
        };
        budget.spend(after.len())?;
        write_cells(cx, &col, &after, &mut changes, &mut out)?;
        write_notes(&doc, e, &notes, &mut changes, &mut out)?;
        result.get_or_insert(ColumnateResult {
            from: as_u32(t.from),
            to: as_u32(t.from + c.total_frames.max(1) - 1),
            total_frames: as_u32(c.total_frames),
            loops: as_u32(c.loops.max(1)),
            sequence,
        });
    }
    changes.stage(cx)?;
    // A dry run (the command's own `dryRun`) is discarded by the executor after staging; it announces nothing.
    if !p.dry_run {
        emit_cells(cx, &out)?;
    }
    result.ok_or_else(no_target)
}

// ----- cell.note.set -----------------------------------------------------------------------------------------------------------

/// `cell.note.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct NoteParams {
    /// The element.
    element_id: String,
    /// The frame.
    frame: i64,
    /// The note (empty removes it; at most 10 000 characters).
    #[schemars(length(max = 10_000))]
    text: String,
}

/// `{elementId, frame}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NoteResult {
    /// The element.
    element_id: String,
    /// The frame.
    frame: u32,
}

#[command(
    id = "cell.note.set",
    precheck = precheck_note,
    kind = action,
    label = "Set cell note",
    scopes = [edit],
    undo = "Set Cell Note",
    needs_project,
    example(title = "Note on Bob's frame 9", params = r#"{"elementId": "scene:\"Intro\"/element:\"Bob\"", "frame": 9, "text": "ease out here"}"#),
    example(title = "Remove the note of frame 3", params = r#"{"elementId": "scene:\"Intro\"/element:\"Bob\"", "frame": 3, "text": ""}"#),
    gui = "Exposure Sheet cell context: Set Cell Note (M5 C5.2)",
)]
pub(crate) fn cell_note_set(cx: &mut Cx, p: NoteParams) -> Result<NoteResult, CommandError> {
    let e = element_id(cx, &p.element_id, "/elementId")?;
    let f = frame(p.frame, "/frame")?;
    let doc = cx.document()?.clone();
    applicable(&doc, &e, "cell.note.set", LABELLED)?;
    let el = element(&doc, &e)?;
    let key = f.to_string();
    let path = format!("/cellNotes/{key}");
    let current = el.cell_notes().get(&as_u32(f));
    let ops = match (current, p.text.is_empty()) {
        (None, true) => Vec::new(),
        (Some(_), true) => vec![op("remove", &path, None)],
        (Some(c), false) if *c == p.text => Vec::new(),
        (_, false) if el.cell_notes().is_empty() => {
            let mut m = Map::new();
            m.insert(key, json!(p.text));
            vec![op("add", "/cellNotes", Some(Value::Object(m)))]
        }
        (_, false) => vec![op("add", &path, Some(json!(p.text)))],
    };
    if !ops.is_empty() {
        let mut changes = Changes::default();
        changes.push(EntryKey::Element(e.clone()), ops);
        changes.stage(cx)?;
        emit_cells(cx, &[CellChange { element_id: e.as_str().to_owned(), from: as_u32(f), to: as_u32(f) }])?;
    }
    Ok(NoteResult { element_id: e.as_str().to_owned(), frame: as_u32(f) })
}

// ----- clipboard ---------------------------------------------------------------------------------------------------------------

/// `cell.clipboard.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ClipboardSetParams {
    /// Source elements (default: the selection, else the current element).
    #[serde(default)]
    element_ids: Option<Vec<String>>,
    /// First frame.
    #[serde(default)]
    from: Option<i64>,
    /// Last frame.
    #[serde(default)]
    to: Option<i64>,
    /// Copy whole elements instead of cells.
    #[serde(default)]
    whole_elements: bool,
    /// Cut (an undoable removal, by the cut-special `exposure` option: remove and shift, or clear).
    #[serde(default)]
    cut: bool,
    /// Transfer options (04 §17.3). Omitted members: those stored for cut special, else 04 §11.14's defaults
    /// (overwrite existing drawings and update colours off; ruling E-19, SI-201). A cut records the set it applies.
    #[serde(default)]
    #[schemars(with = "Option<TransferOptions>")]
    options: Option<Value>,
}

/// `{contentType, elementCount, frames}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClipboardSetResult {
    /// `drawingCells`, `imageCells` or `elements`.
    content_type: String,
    /// Elements copied.
    element_count: u32,
    /// Frames per element.
    frames: u32,
}

#[command(
    id = "cell.clipboard.set",
    precheck = precheck_clipboard_set,
    kind = action,
    label = "Copy cells",
    agent_only = "ruling E-55: the explicit-target form; the window sends edit.* in both cell contexts (E-5, E-17; c51_timeline.rs equivalence tests)",
    scopes = [edit],
    undo = "Cut Cells",
    needs_project,
    example(title = "Copy Bob's frames 1-8", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 8}"#),
    example(title = "Cut frames 1-6 and close the gap", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 6, "cut": true}"#),
)]
pub(crate) fn cell_clipboard_set(cx: &mut Cx, p: ClipboardSetParams) -> Result<ClipboardSetResult, CommandError> {
    let opts = super::transfer_options::cell_options(cx, super::transfer_options::Operation::Cut, p.options.as_ref())?;
    warn_options(cx, &opts);
    let t = cell_target(cx, p.element_ids.as_deref(), p.from, p.to)?;
    let doc = cx.document()?.clone();
    let mut budget = Budget::new("copying cells");
    if p.whole_elements {
        let ids: Vec<String> = t.elements.iter().map(|e| e.as_str().to_owned()).collect();
        super::edit_ops::copy_elements(cx, &ids, p.cut)?;
        return Ok(ClipboardSetResult {
            content_type: "elements".to_owned(),
            element_count: as_u32(ids.len()),
            frames: 0,
        });
    }
    let mut items = Vec::new();
    let mut notes = Vec::new();
    let mut kind = "drawingCells";
    for e in &t.elements {
        applicable(&doc, e, "cell.clipboard.set", LABELLED)?;
        if *element(&doc, e)?.element_type() == ElementType::Image {
            kind = "imageCells";
        }
        let col = Column::read(&doc, e, &mut budget)?;
        budget.spend(t.to - t.from + 1)?;
        for (k, c) in x::slice(&col.frames, t.from, t.to).into_iter().enumerate() {
            items.push((e.clone(), k, c.and_then(|i| col.drawing(i).cloned())));
        }
        notes.extend(notes_in(&doc, e, t.from, t.to).into_iter().map(|(k, text)| (e.clone(), k, text)));
    }
    // With its target omitted the copy is the selection's, in the focused cell context; an explicit target is the
    // Exposure Sheet's (ruling E-15).
    let omitted = p.element_ids.is_none() && p.from.is_none() && p.to.is_none();
    let source = if omitted { super::edit_ops::focused_cell_context(cx) } else { super::common::EditContext::Xsheet };
    // A cut records the option set it applies, in 01's names, as `edit.cutSpecial` does; a copy records none (ruling
    // E-20).
    let recorded = if p.cut {
        let applied = serde_json::to_value(opts).map_err(|e| err(codes::INTERNAL, e.to_string(), json!({})))?;
        let applied = applied.as_object().cloned().unwrap_or_default();
        Some(super::transfer_options::to_01(&applied, "/options")?)
    } else {
        None
    };
    super::edit_ops::store_cells(cx, &items, &notes, source, recorded)?;
    if p.cut {
        let mut changes = Changes::default();
        let mut out = Vec::new();
        for e in &t.elements {
            let col = Column::read(&doc, e, &mut budget)?;
            let after = x::delete_range(&col.frames, t.from, t.to, opts.exposure);
            write_column(&col, &after, &mut changes, &mut out)?;
            // Cut cells take their notes (SI-093).
            let edit = if opts.exposure {
                NoteEdit::moved(x::remove_map(t.from, t.to))
            } else {
                NoteEdit { clear_old: vec![(t.from, t.to)], ..NoteEdit::none() }
            };
            write_notes(&doc, e, &edit, &mut changes, &mut out)?;
        }
        changes.stage(cx)?;
        emit_cells(cx, &out)?;
    }
    Ok(ClipboardSetResult {
        content_type: kind.to_owned(),
        element_count: as_u32(t.elements.len()),
        frames: as_u32(t.to - t.from + 1),
    })
}

/// Paste mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PasteMode {
    /// Same drawings within the bank; copies elsewhere.
    #[default]
    Paste,
    /// New drawings under new names.
    NewDrawings,
}

/// `cell.clipboard.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ClipboardApplyParams {
    /// Target element (default: the current element; following columns receive further copied elements).
    #[serde(default)]
    element_id: Option<String>,
    /// Target frame (default: the first selected frame, else the current frame).
    #[serde(default)]
    frame: Option<i64>,
    /// Paste or paste as new drawings.
    #[serde(default)]
    mode: PasteMode,
    /// Transfer options (04 §17.3). Omitted members: those stored for paste special, else 04 §11.14's defaults
    /// (overwrite existing drawings and update colours off; ruling E-19, SI-201).
    #[serde(default)]
    #[schemars(with = "Option<TransferOptions>")]
    options: Option<Value>,
}

/// `{elementIds, from, to, createdDrawingIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClipboardApplyResult {
    /// Elements pasted into (or created).
    element_ids: Vec<String>,
    /// First frame.
    from: u32,
    /// Last frame.
    to: u32,
    /// Drawings created.
    created_drawing_ids: Vec<String>,
}

#[command(
    id = "cell.clipboard.apply",
    precheck = precheck_clipboard_apply,
    kind = action,
    label = "Paste cells",
    gui = "Exposure Sheet and Timeline cell context: Paste as New Drawings, mode newDrawings (ruling E-80; plain paste is edit.paste, E-55)",
    scopes = [edit],
    undo = "Paste Cells",
    needs_project,
    example(title = "Paste the copied cells at Bob's frame 45", params = r#"{"elementId": "scene:\"Intro\"/element:\"Bob\"", "frame": 45}"#),
    example(title = "Paste as new drawings at frame 45", params = r#"{"elementId": "scene:\"Intro\"/element:\"Bob\"", "frame": 45, "mode": "newDrawings"}"#),
)]
pub(crate) fn cell_clipboard_apply(cx: &mut Cx, p: ClipboardApplyParams) -> Result<ClipboardApplyResult, CommandError> {
    let opts =
        super::transfer_options::cell_options(cx, super::transfer_options::Operation::Paste, p.options.as_ref())?;
    warn_options_but(cx, &opts, &["autoExtend"]);
    let clip = super::edit_ops::clipboard_cells(cx)?;
    let doc = cx.document()?.clone();
    let one = p.element_id.as_ref().map(|e| vec![e.clone()]);
    let (clip, payload) = match clip {
        super::edit_ops::CellClip::Cells(c, payload) => (c, payload),
        super::edit_ops::CellClip::Elements => {
            // Whole elements on the clipboard: new elements in the target's scene (04 §13.16).
            let scene = match &p.element_id {
                Some(r) => {
                    let e = element_id(cx, r, "/elementId")?;
                    doc.scene_of(&e).cloned().ok_or_else(no_target)?
                }
                None => super::timing::scene_id(cx, None)?,
            };
            let created = super::edit_ops::paste_elements(cx, &scene)?;
            return Ok(ClipboardApplyResult { element_ids: created, from: 1, to: 1, created_drawing_ids: Vec::new() });
        }
    };
    let t = cell_target(cx, one.as_deref(), p.frame, p.frame)?;
    let target = t.elements.first().cloned().ok_or_else(no_target)?;
    // Source columns in their clipboard order map onto the target and the following Exposure Sheet columns.
    let mut sources: Vec<Id> = Vec::new();
    for (e, _, _) in &clip {
        if !sources.contains(e) {
            sources.push(e.clone());
        }
    }
    // 04 §13.20: a target of a type the table marks "—" (a peg among them) reports `cell.notApplicable`.
    applicable(&doc, &target, "cell.clipboard.apply", LABELLED)?;
    let scene = doc.scene_of(&target).and_then(|s| doc.scene(s)).ok_or_else(no_target)?;
    let order = scene.column_order();
    let start = order.iter().position(|c| *c == target).ok_or_else(|| {
        err("element.notCellBased", "the target is not an Exposure Sheet column", json!({ "pointer": "/elementId" }))
    })?;
    let targets: Vec<Id> = order.iter().skip(start).take(sources.len()).cloned().collect();
    if targets.len() < sources.len() {
        return Err(err(
            codes::ARG_INVALID,
            format!("{} copied columns do not fit from the target column", sources.len()),
            json!({ "pointer": "/elementId", "available": targets.len() }),
        ));
    }
    let mut budget = Budget::new("pasting cells");
    budget.spend(clip.len())?;
    let mut changes = Changes::default();
    let mut out = Vec::new();
    let mut transfers: BTreeMap<Id, super::transfer::Transfer> = BTreeMap::new();
    let mut width = 0usize;
    let policy = super::transfer::Policy {
        reuse: p.mode != PasteMode::NewDrawings,
        fresh: p.mode == PasteMode::NewDrawings,
        overwrite: opts.overwrite_drawings,
    };
    // Every column pair is checked before anything is placed; the copy recorded its column types (C31-R2-03).
    for (s, tgt) in sources.iter().zip(targets.iter()) {
        applicable(&doc, tgt, "cell.clipboard.apply", LABELLED)?;
        payload.check_column(&doc, s.as_str(), tgt)?;
    }
    for (s, tgt) in sources.iter().zip(targets.iter()) {
        let tbank = bank_of_element(&doc, tgt)?;
        let transfer = transfers.entry(tbank.clone()).or_insert_with(|| {
            super::transfer::Transfer::new(&doc, tbank.clone(), super::transfer::Naming::NextNumeric)
        });
        let mut col = Column::read(&doc, tgt, &mut budget)?;
        let cells: Vec<&(Id, usize, Option<Id>)> = clip.iter().filter(|(e, _, _)| e == s).collect();
        let w = cells.iter().map(|(_, k, _)| k + 1).max().unwrap_or(0);
        width = width.max(w);
        let mut values = vec![None; w];
        for (_, k, d) in cells {
            if let Some(d) = d {
                let m = transfer.place(cx, &doc, &payload, &mut changes, d, policy)?;
                values[*k] = Some(col.intern(&m));
            }
        }
        if !opts.exposure {
            for c in x::slice(&col.frames, t.from, t.from + w.max(1) - 1).into_iter().flatten() {
                if let Some(d) = col.drawing(c)
                    && doc.drawing(d).is_some_and(|x| *x.locked())
                {
                    return Err(locked(&doc, d));
                }
            }
        }
        budget.spend(col.frames.len() + w)?;
        // Extend exposure automatically (01 line 543, 04 §11.14; ruling E-25): a paste past the column's last exposed
        // frame first holds that drawing up to the pasted block, as `edit.pasteSpecial` does.
        let mut base = col.frames.clone();
        if opts.auto_extend && base.len() < t.from.saturating_sub(1) {
            let fill = base.last().cloned().flatten();
            // The padding is charged as the cells it writes (E-74; at most 100 000, the target frame's bound).
            budget.spend(t.from.saturating_sub(1) - base.len())?;
            base.resize(t.from.saturating_sub(1), fill);
        }
        let after =
            if opts.exposure { x::insert(&base, t.from, &values) } else { x::overwrite(&base, t.from, &values) };
        write_column(&col, &after, &mut changes, &mut out)?;
        // Pasted cells carry their notes and overwrite the destination's in the pasted range (SI-093).
        let carried: Vec<(usize, String)> = payload
            .notes
            .get(s.as_str())
            .into_iter()
            .flatten()
            .filter_map(|(k, text)| k.parse::<usize>().ok().map(|k| (t.from + k, text.clone())))
            .collect();
        let edit = if opts.exposure {
            NoteEdit { map: x::insert_map(t.from, w), set: carried, ..NoteEdit::none() }
        } else {
            NoteEdit { clear_new: vec![(t.from, t.from + w.max(1) - 1)], set: carried, ..NoteEdit::none() }
        };
        write_notes(&doc, tgt, &edit, &mut changes, &mut out)?;
    }
    let created: Vec<String> = transfers.values().flat_map(|t| t.created.clone()).collect();
    changes.stage(cx)?;
    emit_cells(cx, &out)?;
    for tr in transfers.values() {
        super::timing::emit_bank(cx, &doc, &tr.bank, &tr.created, "created");
    }
    Ok(ClipboardApplyResult {
        element_ids: targets.iter().map(|e| e.as_str().to_owned()).collect(),
        from: as_u32(t.from),
        to: as_u32(t.from + width.max(1) - 1),
        created_drawing_ids: created,
    })
}

// ----- selection ---------------------------------------------------------------------------------------------------------------

/// Cell selection extent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Extent {
    /// The given cells.
    #[default]
    Cells,
    /// The whole track of each element (frame 1 to its last exposed frame).
    Track,
    /// A sound clip's extent (M8).
    SoundClip,
    /// From the frame back to the sound clip's start (M8).
    SoundClipToStart,
    /// From the frame to the sound clip's end (M8).
    SoundClipToEnd,
}

/// Selection mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SelectMode {
    /// Replace the selection.
    #[default]
    Replace,
    /// Add to it.
    Add,
}

/// `cell.select` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SelectParams {
    /// Elements (columns or rows).
    element_ids: Vec<String>,
    /// First frame.
    from: i64,
    /// Last frame.
    to: i64,
    /// Replace or add.
    #[serde(default)]
    mode: SelectMode,
    /// Cells, a whole track, or a sound clip extent.
    #[serde(default)]
    extent: Extent,
}

/// `{elementIds, from, to}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SelectResult {
    /// Selected elements.
    element_ids: Vec<String>,
    /// First selected frame.
    from: u32,
    /// Last selected frame.
    to: u32,
}

/// The largest cell selection (frames × elements) one call may make.
const MAX_SELECTED_CELLS: usize = 1_000_000;

#[command(
    id = "cell.select",
    kind = ui,
    label = "Select cells",
    scopes = [ui],
    needs_project,
    example(title = "Select Bob's frames 1-6", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 6}"#),
    example(title = "Select Bob's whole track", params = r#"{"elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 1, "extent": "track"}"#),
    gui = "Exposure Sheet and Timeline: click and drag over cells (M5 C5.1, C5.2)",
)]
pub(crate) fn cell_select(cx: &mut Cx, p: SelectParams) -> Result<SelectResult, CommandError> {
    let mut from = frame(p.from, "/from")?;
    let mut to = frame(p.to, "/to")?;
    if to < from {
        return Err(err(codes::ARG_INVALID, "`to` is before `from`", json!({ "pointer": "/to" })));
    }
    let doc = cx.document()?.clone();
    let mut ids = Vec::new();
    for (i, r) in p.element_ids.iter().enumerate() {
        let id = element_id(cx, r, &format!("/elementIds/{i}"))?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    match p.extent {
        Extent::Cells => {}
        Extent::Track => {
            from = 1;
            to = ids
                .iter()
                .filter_map(|e| doc.element(e))
                .map(|e| e.exposure().as_ref().map_or(0, |r| x::last_exposed(&x::expand(r))))
                .max()
                .unwrap_or(1)
                .max(1);
        }
        clip => {
            // A sound clip extent (07 §7.2; M8 C8.1a): the placement under `from` of each sound element, whole, from
            // its start to `from`, or from `from` to its stop; several elements select the union of their extents.
            let mode = match clip {
                Extent::SoundClipToStart => super::sound::RangeMode::FromStart,
                Extent::SoundClipToEnd => super::sound::RangeMode::ToEnd,
                _ => super::sound::RangeMode::Whole,
            };
            let at = as_u32(from);
            let mut window: Option<(u32, u32)> = None;
            for (i, e) in ids.iter().enumerate() {
                if !doc.element(e).is_some_and(|x| *x.element_type() == ElementType::Sound) {
                    return Err(err(
                        "cell.notApplicable",
                        "sound clip extents apply to sound elements",
                        json!({ "pointer": format!("/elementIds/{i}") }),
                    ));
                }
                let span = super::sound::placement_at(cx, e, at)?.ok_or_else(|| {
                    err(
                        "sound.placementNotFound",
                        format!("no sound placement of `{e}` covers frame {at}"),
                        json!({ "pointer": "/from", "elementId": e.as_str(), "frame": at }),
                    )
                })?;
                let (a, b) = super::sound::clip_extent(&span, mode, at);
                window = Some(window.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
            }
            let (a, b) = window.ok_or_else(no_target)?;
            from = a as usize;
            to = b as usize;
        }
    }
    select_cells(cx, &ids, from, to, p.mode == SelectMode::Add)
}

/// Writes a cell selection of `ids` over frames `from..=to` (replacing, or adding to, the Exposure Sheet selection)
/// and mirrors it to the Timeline; one rule for `cell.select` and `sound.range.select`.
///
/// # Errors
/// `limit.exceeded` past [`MAX_SELECTED_CELLS`]; the watchdog's cancellation.
pub(crate) fn select_cells(
    cx: &mut Cx,
    ids: &[Id],
    from: usize,
    to: usize,
    add: bool,
) -> Result<SelectResult, CommandError> {
    let count = ids.len().saturating_mul(to - from + 1);
    if count > MAX_SELECTED_CELLS {
        return Err(err(
            codes::LIMIT_EXCEEDED,
            format!("{count} cells exceed the {MAX_SELECTED_CELLS}-cell selection limit of one call"),
            json!({ "cells": count, "limit": MAX_SELECTED_CELLS }),
        ));
    }
    // Set-based membership keeping selection order, charged and cancellable (C31-R1-14): every generated, kept or
    // read-back cell costs a unit, and the work account observes the caller's watchdog at each charge.
    let mut budget = Budget::new("selecting cells");
    let mut refs = if add { cx.app().selection_of("xsheet") } else { Vec::new() };
    budget.spend(refs.len())?;
    let mut seen: std::collections::HashSet<String> = refs.iter().cloned().collect();
    const CHUNK: usize = 4096;
    for e in ids {
        let mut f = from;
        while f <= to {
            let end = (f + CHUNK - 1).min(to);
            budget.spend(end - f + 1)?;
            for r in cell_refs(std::slice::from_ref(e), f, end) {
                if seen.insert(r.clone()) {
                    refs.push(r);
                }
            }
            f = end + 1;
        }
    }
    if refs.len() > MAX_SELECTED_CELLS {
        return Err(err(
            codes::LIMIT_EXCEEDED,
            format!("{} cells exceed the {MAX_SELECTED_CELLS}-cell selection limit", refs.len()),
            json!({ "cells": refs.len(), "limit": MAX_SELECTED_CELLS }),
        ));
    }
    budget.spend(refs.len())?;
    cx.app_mut().set_selection("xsheet", refs);
    cx.app_mut().mirror_selection("timeline", "xsheet");
    let (sel, a, b) = selected_cells(cx).ok_or_else(no_target)?;
    let element_ids: Vec<String> = sel.iter().map(|e| e.as_str().to_owned()).collect();
    // `cell.selection.changed` is emitted once by the executor when the position or selection changed.
    Ok(SelectResult { element_ids, from: as_u32(a), to: as_u32(b) })
}

/// `cell.selection.get` result.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SelectionResult {
    /// Elements of the selected cells (or the selected rows when no cells are selected).
    element_ids: Vec<String>,
    /// First selected frame (0: no cells selected).
    from: u32,
    /// Last selected frame (0: no cells selected).
    to: u32,
    /// Number of selected rows (Timeline element selection).
    rows_selected: u32,
    /// The current element.
    current_element_id: Option<String>,
    /// The current frame.
    current_frame: u32,
}

#[command(
    id = "cell.selection.get",
    kind = query,
    label = "Get cell selection",
    scopes = [read],
    needs_project,
    example(title = "The current cell selection and position", params = "{}"),
    gui = "Timeline: the cell selection drawn on the tracks (M5 C5.1)",
)]
pub(crate) fn cell_selection_get(cx: &mut Cx, _p: NoParams) -> Result<SelectionResult, CommandError> {
    let doc = cx.document()?;
    let rows: Vec<String> = cx
        .app()
        .selection_of("timeline")
        .into_iter()
        .filter(|k| parse_cell_ref(k).is_none() && Id::parse(k).ok().is_some_and(|id| doc.element(&id).is_some()))
        .collect();
    let (element_ids, from, to) = match selected_cells(cx) {
        Some((e, a, b)) => (e.iter().map(|x| x.as_str().to_owned()).collect(), as_u32(a), as_u32(b)),
        None => (rows.clone(), 0, 0),
    };
    Ok(SelectionResult {
        element_ids,
        from,
        to,
        rows_selected: as_u32(rows.len()),
        current_element_id: cx.app().element.as_ref().map(|e| e.as_str().to_owned()),
        current_frame: cx.app().frame,
    })
}

// ----- events -------------------------------------------------------------------------------------------------------------------

/// `cell.exposures.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExposuresChanged {
    /// The scene.
    scene_id: String,
    /// The element.
    element_id: String,
    /// First changed frame.
    from: u32,
    /// Last changed frame.
    to: u32,
    /// Revision after the change.
    rev: u64,
}

#[command(
    id = "cell.exposures.changed",
    kind = event,
    label = "Cells changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn cell_exposures_changed(_cx: &mut Cx, _p: NoParams) -> Result<ExposuresChanged, CommandError> {
    Err(super::common::event_not_invocable("cell.exposures.changed"))
}

/// `cell.selection.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SelectionChanged {
    /// Elements of the selected cells.
    element_ids: Vec<String>,
    /// First selected frame.
    from: u32,
    /// Last selected frame.
    to: u32,
    /// The current element.
    current_element_id: Option<String>,
    /// The current frame.
    current_frame: u32,
}

#[command(
    id = "cell.selection.changed",
    kind = event,
    label = "Cell selection changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn cell_selection_changed(_cx: &mut Cx, _p: NoParams) -> Result<SelectionChanged, CommandError> {
    Err(super::common::event_not_invocable("cell.selection.changed"))
}

// ----- prechecks (rulings O-23, O-24; reviews/M4-design-availability.md) -------------------------------------------

/// A cell command's precheck, computed once per state (`memo`, ruling O-24): its result depends on the parameters, the
/// current element and frame, the cell selection and the document, so it is kept for the cell selection list (when
/// the targets come from it) or for the document revision, and a pass reads neither the selection nor a column again
/// until one of them changes.
fn on_cells(
    cx: &Cx,
    v: &Value,
    command: &str,
    check: impl FnOnce() -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    let (project, rev) = crate::memo::document_version(cx);
    let app = cx.app();
    let tag = format!("cells:{command}:{v}:{project}:{}:{}", app.element.as_ref().map_or("", Id::as_str), app.frame);
    let explicit = ["elementIds", "elementId"].iter().any(|k| v.get(*k).is_some_and(|x| !x.is_null()));
    match app.selection_shared("xsheet").filter(|l| !l.is_empty()) {
        Some(list) if !explicit => crate::memo::memo(&tag, list, rev, check),
        _ => crate::memo::memo_rev(&tag, rev, check),
    }
}

/// The target of a cell command's reference, resolved as its handler resolves it (`cell_target`).
fn precheck_target(cx: &Cx, v: &Value, one: bool, from: &str, to: &str) -> Result<CellTarget, CommandError> {
    let list: Option<Vec<String>> = if one {
        v.get("elementId").and_then(Value::as_str).map(|s| vec![s.to_owned()])
    } else {
        v.get("elementIds")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
    };
    cell_target(cx, list.as_deref(), v.get(from).and_then(Value::as_i64), v.get(to).and_then(Value::as_i64))
}

/// Every target element is of a kind the command edits (`applicable`); pegs skipped where the command edits their bar.
fn precheck_kinds(
    cx: &Cx,
    t: &CellTarget,
    command: &str,
    allowed: &[ElementType],
    skip_pegs: bool,
) -> Result<(), CommandError> {
    let doc = cx.document()?;
    for e in &t.elements {
        if skip_pegs && doc.element(e).is_some_and(|x| *x.element_type() == ElementType::Peg) {
            continue;
        }
        applicable(doc, e, command, allowed)?;
    }
    Ok(())
}

/// A cell command whose handler resolves its target and checks the kind of every target element.
fn target_and_kinds(
    cx: &Cx,
    v: &Value,
    command: &str,
    (one, from, to): (bool, &str, &str),
    allowed: &[ElementType],
) -> Result<(), CommandError> {
    on_cells(cx, v, command, || {
        let t = precheck_target(cx, v, one, from, to)?;
        precheck_kinds(cx, &t, command, allowed, false)
    })
}

/// `cell.blank.add` (a sound column: its placements, E-67 B).
pub(crate) fn precheck_blank_add(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    on_cells(cx, v, "cell.blank.add", || {
        let t = precheck_target(cx, v, false, "frame", "frame")?;
        let n = v.get("count").and_then(Value::as_u64).and_then(|c| usize::try_from(c).ok()).unwrap_or(1);
        precheck_kinds_or_sound(cx, &t, "cell.blank.add", BLANKS, Some(SoundEdit::Insert { at: t.from, n }))
    })
}

/// `cell.blank.remove`: also, the cells to remove are blank (one column read per target element).
pub(crate) fn precheck_blank_remove(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    on_cells(cx, v, "cell.blank.remove", || {
        let t = precheck_target(cx, v, false, "frame", "frame")?;
        let n = v.get("count").and_then(Value::as_u64).and_then(|c| usize::try_from(c).ok()).unwrap_or(1);
        let edit = SoundEdit::RemoveBlank { at: t.from, n };
        precheck_kinds_or_sound(cx, &t, "cell.blank.remove", BLANKS, Some(edit))?;
        let doc = cx.document()?;
        let mut budget = Budget::new("checking blank cells");
        for e in t.elements.iter().filter(|e| !is_sound(doc, e)) {
            let col = Column::read(doc, e, &mut budget)?;
            if x::remove_blank(&col.frames, t.from, n).is_none() {
                return Err(err(
                    "cell.notBlank",
                    format!("a cell of frames {}-{} of element `{e}` is not blank", t.from, t.from + n - 1),
                    json!({ "elementId": e.as_str(), "frame": t.from, "count": n }),
                ));
            }
        }
        Ok(())
    })
}

/// `cell.clipboard.set`: whole elements (cut: the refusals of deleting them), or cells of labelled elements.
pub(crate) fn precheck_clipboard_set(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    on_cells(cx, v, "cell.clipboard.set", || {
        let t = precheck_target(cx, v, false, "from", "to")?;
        if v.get("wholeElements").and_then(Value::as_bool) == Some(true) {
            if v.get("cut").and_then(Value::as_bool) == Some(true) {
                let ids: Vec<String> = t.elements.iter().map(|e| e.as_str().to_owned()).collect();
                return super::edit_ops::element_cut_refusal(cx.document()?, &ids);
            }
            return Ok(());
        }
        precheck_kinds(cx, &t, "cell.clipboard.set", LABELLED, false)
    })
}

/// `cell.drawing.duplicate`: also, the cell holds a drawing.
pub(crate) fn precheck_drawing_duplicate(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    on_cells(cx, v, "cell.drawing.duplicate", || {
        let t = precheck_target(cx, v, true, "from", "to")?;
        precheck_kinds(cx, &t, "cell.drawing.duplicate", VECTOR, false)?;
        let doc = cx.document()?;
        let mut budget = Budget::new("checking a cell");
        for e in &t.elements {
            let col = Column::read(doc, e, &mut budget)?;
            if x::at(&col.frames, t.from).is_none() {
                return Err(err(
                    "cell.notApplicable",
                    format!("the cell at frame {} is blank: there is no drawing to duplicate", t.from),
                    json!({ "elementId": e.as_str(), "frame": t.from, "reason": "blank" }),
                ));
            }
        }
        Ok(())
    })
}

/// `cell.exposure.add` (pegs change their bar).
pub(crate) fn precheck_exposure_add(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    on_cells(cx, v, "cell.exposure.add", || {
        let t = precheck_target(cx, v, false, "from", "to")?;
        precheck_kinds(cx, &t, "cell.exposure.add", EXPOSED, true)
    })
}

/// `cell.exposure.remove` (pegs change their bar).
pub(crate) fn precheck_exposure_remove(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    on_cells(cx, v, "cell.exposure.remove", || {
        let t = precheck_target(cx, v, false, "from", "to")?;
        precheck_kinds(cx, &t, "cell.exposure.remove", EXPOSED, true)
    })
}

/// `cell.exposure.set`.
pub(crate) fn precheck_exposure_set(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    target_and_kinds(cx, v, "cell.exposure.set", (false, "from", "to"), EXPOSED)
}

/// `cell.cycle.create`.
pub(crate) fn precheck_cycle_create(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    target_and_kinds(cx, v, "cell.cycle.create", (true, "from", "to"), EXPOSED)
}

/// `cell.columnate.apply`.
pub(crate) fn precheck_columnate(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    target_and_kinds(cx, v, "cell.columnate.apply", (true, "frame", "frame"), EXPOSED)
}

/// `cell.fill.apply`: the target frame is not before the first target cell, and every target is exposed.
pub(crate) fn precheck_fill(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    on_cells(cx, v, "cell.fill.apply", || {
        let t = precheck_target(cx, v, false, "frame", "frame")?;
        let to = v.get("toFrame").and_then(Value::as_u64).and_then(|f| usize::try_from(f).ok()).unwrap_or(0);
        if to >= 1 && to < t.from {
            return Err(err(
                "cell.frameBeforeSelection",
                format!("the target frame {to} is before the selection; the minimum is {}", t.from),
                json!({ "pointer": "/toFrame", "toFrame": to, "minimum": t.from }),
            ));
        }
        precheck_kinds(cx, &t, "cell.fill.apply", EXPOSED, false)?;
        // The cell extended must expose something (the handler's `FillError::Blank`; E-67 F).
        let doc = cx.document()?;
        let mut budget = Budget::new("checking the cells to extend");
        for e in &t.elements {
            let col = Column::read(doc, e, &mut budget)?;
            // Only a target frame the handler accepts (it refuses any other with `cell.frameOutOfRange` first): the
            // parameters here are not yet bounded, and the fill builds the column up to the target.
            let in_range = (1..=x::MAX_COMMAND_FRAMES as usize).contains(&to);
            if in_range && matches!(x::fill(&col.frames, t.from, to), Err(FillError::Blank)) {
                return Err(err(
                    "cell.notApplicable",
                    format!("the cell at frame {} of element `{e}` is blank: there is no drawing to extend", t.from),
                    json!({ "elementId": e.as_str(), "frame": t.from, "reason": "blank" }),
                ));
            }
        }
        Ok(())
    })
}

/// `cell.note.set`: the element is of a type that takes cell notes, as the handler checks (04 §13.20; E-67 F).
pub(crate) fn precheck_note(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Some(r) = v.get("elementId").and_then(Value::as_str) else { return Ok(()) };
    let e = element_id(cx, r, "/elementId")?;
    applicable(cx.document()?, &e, "cell.note.set", LABELLED)
}

/// `cell.label.set`: its parameter rule, then the target and the kind of every target.
pub(crate) fn precheck_label(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    crate::prechecks::cell_label_set(cx, v)?;
    target_and_kinds(cx, v, "cell.label.set", (false, "from", "to"), LABELLED)?;
    // A step from the cell's drawing needs a drawing there (the handler's blank refusal; E-67 F).
    if v.get("step").is_some_and(|s| !s.is_null()) {
        on_cells(cx, v, "cell.label.set:step", || {
            let t = precheck_target(cx, v, false, "from", "to")?;
            let doc = cx.document()?;
            let mut budget = Budget::new("checking the cells to step");
            for e in &t.elements {
                let col = Column::read(doc, e, &mut budget)?;
                if x::at(&col.frames, t.from).and_then(|i| col.drawing(i)).is_none() {
                    return Err(err(
                        "cell.notApplicable",
                        format!("the cell at frame {} is blank: there is no drawing to step from", t.from),
                        json!({ "elementId": e.as_str(), "frame": t.from, "reason": "blank" }),
                    ));
                }
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// `cell.clipboard.apply`: the clipboard holds cells or elements, then (for cells) the target and its kind.
pub(crate) fn precheck_clipboard_apply(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    super::edit_ops::precheck_cell_clipboard_apply(cx, v)?;
    let elements =
        cx.session().clipboard.as_ref().and_then(|c| c.get("kind")).and_then(Value::as_str) == Some("elements");
    if elements {
        // Whole elements: new elements in the target's scene, else the current scene.
        if v.get("elementId").is_none_or(Value::is_null) {
            super::timing::scene_id(cx, None)?;
        }
        return super::edit_ops::precheck_paste_elements(cx);
    }
    on_cells(cx, v, "cell.clipboard.apply", || {
        let t = precheck_target(cx, v, true, "frame", "frame")?;
        let doc = cx.document()?;
        if let Some(target) = t.elements.first() {
            applicable(doc, target, "cell.clipboard.apply", LABELLED)?;
            let in_columns =
                doc.scene_of(target).and_then(|s| doc.scene(s)).is_some_and(|sc| sc.column_order().contains(target));
            if !in_columns {
                return Err(err(
                    "element.notCellBased",
                    "the target is not an Exposure Sheet column",
                    json!({ "pointer": "/elementId" }),
                ));
            }
            applicable(doc, target, "cell.clipboard.apply", LABELLED)?;
        }
        Ok(())
    })
}

/// `cell.range.add`: with `allElements` every cell column of the scene qualifies (no precheck beyond the parameters);
/// otherwise every target is a kind the insertion edits (named cells need vector elements).
pub(crate) fn precheck_range_add(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let all = v.get("allElements").and_then(Value::as_bool) == Some(true);
    let named = v.get("named").and_then(Value::as_bool) == Some(true);
    if all && named {
        return Err(err(
            codes::ARG_INVALID,
            "named cells are unavailable when inserting in all elements (04 §13.6)",
            json!({ "pointer": "/named" }),
        ));
    }
    if all {
        return Ok(());
    }
    on_cells(cx, v, "cell.range.add", || {
        let t = precheck_target(cx, v, false, "frame", "frame")?;
        let n = v.get("count").and_then(Value::as_u64).and_then(|c| usize::try_from(c).ok()).unwrap_or(1);
        let at = if v.get("position").and_then(Value::as_str) == Some("before") { t.from } else { t.from + 1 };
        let sound = (!named).then_some(SoundEdit::Insert { at, n });
        precheck_kinds_or_sound(cx, &t, "cell.range.add", if named { VECTOR } else { BLANKS }, sound)
    })
}

/// `cell.range.delete`.
pub(crate) fn precheck_range_delete(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    target_and_kinds(cx, v, "cell.range.delete", (false, "from", "to"), BLANKS)
}
