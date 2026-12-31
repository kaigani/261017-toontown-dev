//! `edit.cut`, `.copy`, `.paste`, `.delete`, `.cutSpecial`, `.pasteSpecial`, `.pasteAsNewElement` (01 §6.2–§6.3;
//! C12-R1-14): the object-level semantics over the object kinds the M1 model has, through the executor. Each command
//! acts on the current edit context (01 §6.2; `auto` follows the focused panel) and its selection (or `objectIds`):
//!
//! | Context | Cut / copy / delete act on | Clipboard kind | Paste puts |
//! |---|---|---|---|
//! | `drawing` | strokes and drawing nodes | `drawingObjects` | into the current drawing (strokes into its first layer) |
//! | `staging`, `timeline` | elements (`timeline`: cells when cells are selected) | `elements` | new elements in the current scene (clones share the drawing bank) |
//! | `xsheet`, `timeline` | cells (`element:@<id>/cell:#<n>`; a selected column means all its cells) | `cells` | exposures at `{elementId, frame}` (default: current element and frame) |
//! | `functionEditor` | keys / a motion point | `keyframes` / `motionPoint` | keys at `{functionId, frame}`; motion-point values onto selected points |
//! | `library` | library folders and items | `templates` | copies into `{catalogId}` (default: the library root) |
//!
//! Copies get new IDs (container-local for nodes, strokes and keys) and unique names; a paste never changes the
//! clipboard. The Timeline/Exposure-Sheet options of 01 §6.3 apply to cut special and paste special:
//! `createDeleteExposure` (cut special removes the frames instead of blanking them; paste special inserts instead of
//! overwriting), `overwriteDrawings` (a pasted drawing from another bank replaces a same-name drawing or is copied),
//! `extendExposures`, and the key-group options (`motionKeys` … `skewKeys`) that choose which channels' keys are
//! cut or pasted. `updateColours`, `keyframeSubstitution` and `boundaryKeys` need templates (M9) and curve
//! evaluation (M3 C3.2); when set they are reported as not applied (warning `edit.optionNotApplied`). Options are
//! remembered per operation (`remember`), and `pasteSpecial {useLast}` is paste special again. Pasting an image is
//! image import (M10, `command.notImplemented`); other mismatches are `edit.pasteNotAllowed`, a drawing into an
//! element without exposure is `edit.wrongElementType`.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_model::change::PatchOp;
use tt_model::document::{Document, EntryKey, Target};
use tt_model::entities::drawing::{Drawing, DrawingBank, DrawingNode, LayerHint};
use tt_model::entities::element::{Element, ElementInit, ElementType};
use tt_model::value::Timestamp;
use tt_model::{Id, ObjectType};
use tt_registry::{CommandError, codes, command};

use super::common::EditContext;
use super::edit::{Clipboard, ClipboardKind, ClipboardSummary, resolve_edit_context, selection_in, store_clipboard};
use crate::app::{cell_ref, parse_cell_ref};
use crate::cx::Cx;
use crate::types::Warning;

fn op(kind: &'static str, path: &str, value: Option<Value>) -> PatchOp {
    PatchOp { op: kind, from: None, path: path.to_owned(), range: None, value, old_value: None, elided: false }
}

fn internal(e: impl std::fmt::Display) -> CommandError {
    CommandError::internal(e.to_string())
}

fn to_json<T: Serialize>(v: &T) -> Result<Value, CommandError> {
    serde_json::to_value(v).map_err(internal)
}

fn not_allowed(kind: ClipboardKind, context: EditContext, why: &str) -> CommandError {
    CommandError::with_details(
        "edit.pasteNotAllowed",
        format!("cannot paste {} in the {} context: {why}", kind.as_str(), context.as_str()),
        json!({ "kind": kind.as_str(), "context": context.as_str(), "reason": why }),
    )
}

fn nothing_selected(context: EditContext) -> CommandError {
    CommandError::with_details(
        codes::COMMAND_DISABLED,
        format!("nothing is selected in the {} context", context.as_str()),
        json!({ "context": context.as_str(), "reason": "noSelection" }),
    )
    .hint("select objects (edit.selection.set) or pass objectIds")
}

fn wrong(context: EditContext, what: &str, id: &str) -> CommandError {
    CommandError::with_details(
        tt_model::codes::REF_WRONG_TYPE,
        format!("a {what} cannot be edited in the {} context", context.as_str()),
        json!({ "id": id, "context": context.as_str() }),
    )
}

/// JSON Pointer tokens with array indices compared as numbers (for removing from the end first).
fn pointer_key(p: &str) -> Vec<(u8, u64, String)> {
    p.split('/')
        .skip(1)
        .map(|t| match t.parse::<u64>() {
            Ok(n) => (0, n, String::new()),
            Err(_) => (1, 0, t.to_owned()),
        })
        .collect()
}

// ----- options (01 §6.3) ------------------------------------------------------------------------------------------

/// Timeline / Exposure Sheet edit options (01 §12.4 `TimelineEditOptions`); omitted fields take the remembered values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase", default)]
pub(crate) struct TimelineEditOptions {
    overwrite_drawings: bool,
    create_delete_exposure: bool,
    extend_exposures: bool,
    update_colours: bool,
    keyframe_substitution: bool,
    motion_keys: bool,
    rotation_keys: bool,
    scale_keys: bool,
    pivot_keys: bool,
    velocity_keys: bool,
    skew_keys: bool,
    boundary_keys: bool,
}

/// The `edit.*` family's defaults: 01 §6.3's table (`transfer_options::EDIT_DEFAULTS`, the `prefs.json` defaults of
/// `edit.*.timeline`; ruling E-19): a test keeps them equal.
impl Default for TimelineEditOptions {
    fn default() -> Self {
        Self {
            overwrite_drawings: true,
            create_delete_exposure: true,
            extend_exposures: false,
            update_colours: true,
            keyframe_substitution: false,
            motion_keys: true,
            rotation_keys: true,
            scale_keys: true,
            pivot_keys: true,
            velocity_keys: true,
            skew_keys: true,
            boundary_keys: false,
        }
    }
}

impl TimelineEditOptions {
    /// Whether keys of a channel take part (the key-group options; other channels always do).
    fn channel_enabled(&self, channel: &str) -> bool {
        match channel {
            "position" | "position.x" | "position.y" | "position.z" | "offset.x" | "offset.y" | "offset.z" => {
                self.motion_keys
            }
            "rotation" | "angle" => self.rotation_keys,
            c if c.starts_with("scale") => self.scale_keys,
            c if c.starts_with("pivot") => self.pivot_keys,
            "velocity" => self.velocity_keys,
            "skew" => self.skew_keys,
            _ => true,
        }
    }

    /// The options that are set but need later milestones.
    fn not_applied(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.keyframe_substitution {
            v.push("keyframeSubstitution (M3 C3.2)");
        }
        if self.boundary_keys {
            v.push("boundaryKeys (M3 C3.2)");
        }
        v
    }
}

/// Motion-point paste options (01 §12.4 `MotionPointPasteOptions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase", default)]
pub(crate) struct MotionPointPasteOptions {
    x: bool,
    y: bool,
    z: bool,
    tension: bool,
    continuity: bool,
    bias: bool,
    angle: bool,
    rotation_pivot: bool,
    scale_x: bool,
    scale_y: bool,
    scale_pivot: bool,
}

impl MotionPointPasteOptions {
    /// The properties these options choose, in 05 §15's order (`anim.point.paste`'s names).
    pub(crate) fn chosen(&self) -> Vec<super::anim_clipboard::Property> {
        use super::anim_clipboard::Property as P;
        [
            (self.x, P::X),
            (self.y, P::Y),
            (self.z, P::Z),
            (self.tension, P::Tension),
            (self.continuity, P::Continuity),
            (self.bias, P::Bias),
            (self.angle, P::Rotation),
            (self.rotation_pivot, P::RotationPivot),
            (self.scale_x, P::ScaleX),
            (self.scale_y, P::ScaleY),
            (self.scale_pivot, P::ScalePivot),
        ]
        .into_iter()
        .filter_map(|(on, p)| on.then_some(p))
        .collect()
    }

    /// The options that choose exactly `chosen`.
    pub(crate) fn of(chosen: &[super::anim_clipboard::Property]) -> Self {
        use super::anim_clipboard::Property as P;
        let on = |p: P| chosen.contains(&p);
        Self {
            x: on(P::X),
            y: on(P::Y),
            z: on(P::Z),
            tension: on(P::Tension),
            continuity: on(P::Continuity),
            bias: on(P::Bias),
            angle: on(P::Rotation),
            rotation_pivot: on(P::RotationPivot),
            scale_x: on(P::ScaleX),
            scale_y: on(P::ScaleY),
            scale_pivot: on(P::ScalePivot),
        }
    }
}

impl Default for MotionPointPasteOptions {
    fn default() -> Self {
        Self {
            x: true,
            y: true,
            z: true,
            tension: true,
            continuity: true,
            bias: true,
            angle: true,
            rotation_pivot: true,
            scale_x: true,
            scale_y: true,
            scale_pivot: true,
        }
    }
}

/// The options of one special operation: the remembered (or default) ones overlaid with the given fields.
/// The preference key that stores an operation's remembered options (01 §7.3; SI-201).
fn stored_key(operation: &str) -> Option<&'static str> {
    match operation {
        "cutSpecial" => Some("edit.cutSpecial.timeline"),
        "pasteSpecial" => Some("edit.pasteSpecial.timeline"),
        "pasteSpecialMotionPoint" => Some("edit.pasteSpecial.motionPoint"),
        _ => None,
    }
}

/// Remembers an operation's options (and that it ran this session, for paste special again): the members the caller
/// gave are stored in the one store (ruling E-19: the dialog gives every member it shows, so confirming it stores them
/// all); the motion-point set is stored whole.
pub(crate) fn remember(
    cx: &mut Cx,
    operation: &str,
    options: Map<String, Value>,
    given: Option<&Map<String, Value>>,
) -> Result<(), CommandError> {
    match operation {
        "cutSpecial" | "pasteSpecial" => {
            let op = if operation == "cutSpecial" {
                super::transfer_options::Operation::Cut
            } else {
                super::transfer_options::Operation::Paste
            };
            super::transfer_options::store_members(cx, op, given.cloned().unwrap_or_default(), "/options")?;
        }
        _ => {
            if let Some(k) = stored_key(operation) {
                let mut values = Map::new();
                values.insert(k.to_owned(), Value::Object(options.clone()));
                super::prefs::stage(cx, values)?;
            }
        }
    }
    cx.session_mut().edit_options.insert(operation.into(), options);
    Ok(())
}

pub(crate) fn merged<T: Default + Serialize + for<'de> Deserialize<'de>>(
    cx: &Cx,
    operation: &str,
    given: Option<&Map<String, Value>>,
) -> Result<T, CommandError> {
    // One store (SI-201, rulings E-8 and E-19): the members stored under the operation's 01 §7.3 key, else the `edit.*`
    // family's defaults (01 §6.3).
    let op = match operation {
        "cutSpecial" => Some(super::transfer_options::Operation::Cut),
        "pasteSpecial" => Some(super::transfer_options::Operation::Paste),
        _ => None,
    };
    let stored = match op {
        Some(op) => Some(Value::Object(super::transfer_options::edit_set(cx, op))),
        None => stored_key(operation).and_then(|k| cx.pref(k)).filter(Value::is_object),
    };
    let mut base = match stored {
        Some(v) => v,
        None => to_json(&T::default())?,
    };
    if let (Some(given), Some(b)) = (given, base.as_object_mut()) {
        for (k, v) in given {
            b.insert(k.clone(), v.clone());
        }
    }
    serde_json::from_value(base).map_err(|e| {
        CommandError::with_details(
            codes::ARG_INVALID,
            format!("invalid options: {e}"),
            json!({ "pointer": "/options" }),
        )
    })
}

// ----- what an edit acts on ---------------------------------------------------------------------------------------

/// The objects an edit acts on.
enum Picked {
    Drawing(Vec<String>),
    Elements(Vec<String>),
    Cells(Vec<(String, u32)>),
    Keys(Vec<String>),
    Points(Vec<String>),
    Library(Vec<String>),
}

/// The frames of an element's exposure, one drawing ID (or blank) per frame.
fn frames_of(doc: &Document, element: &str) -> Vec<Option<String>> {
    let Some(e) = Id::parse(element).ok().and_then(|id| doc.element(&id).cloned()) else { return Vec::new() };
    let mut out = Vec::new();
    for (d, n) in e.exposure().iter().flatten() {
        for _ in 0..*n {
            out.push(d.as_ref().map(|x| x.as_str().to_owned()));
        }
    }
    out
}

/// Exposure runs (10 §4.7) for frames; trailing blanks are dropped.
fn runs_of(frames: &[Option<String>]) -> Value {
    let mut runs: Vec<(Option<String>, u32)> = Vec::new();
    for f in frames {
        match runs.last_mut() {
            Some((d, n)) if d == f => *n += 1,
            _ => runs.push((f.clone(), 1)),
        }
    }
    while runs.last().is_some_and(|(d, _)| d.is_none()) {
        runs.pop();
    }
    Value::Array(runs.into_iter().map(|(d, n)| json!([d, n])).collect())
}

fn has_exposure(doc: &Document, element: &str) -> bool {
    Id::parse(element).ok().and_then(|id| doc.element(&id).map(|e| e.element_type().has_exposure())).unwrap_or(false)
}

fn is_sound(doc: &Document, element: &str) -> bool {
    Id::parse(element)
        .ok()
        .and_then(|id| doc.element(&id).map(|e| *e.element_type() == ElementType::Sound))
        .unwrap_or(false)
}

fn pick(cx: &Cx, context: EditContext, object_ids: Option<Vec<String>>) -> Result<Picked, CommandError> {
    pick_with(cx, context, object_ids, false)
}

/// What a command acts on; with `sound`, a sound column's cells are taken too (Delete empties its frames, 07 §7.2;
/// Cut and Copy have no sound clipboard and refuse them, as before M8 C8.1b).
fn pick_with(
    cx: &Cx,
    context: EditContext,
    object_ids: Option<Vec<String>>,
    sound: bool,
) -> Result<Picked, CommandError> {
    let ids = object_ids.unwrap_or_else(|| selection_in(cx, context));
    if ids.is_empty() {
        return Err(nothing_selected(context));
    }
    let doc = cx.document()?;
    let mut objects: Vec<(ObjectType, String)> = Vec::new();
    let mut cells: Vec<(String, u32)> = Vec::new();
    for r in &ids {
        if let Some(c) = parse_cell_ref(r) {
            cells.push(c);
            continue;
        }
        match cx.resolve(r)? {
            Target::Object { ty, key } => objects.push((ty, key)),
            Target::Cell { element, frame } => cells.push((element.as_str().to_owned(), frame)),
        }
    }
    let only = |types: &[ObjectType]| -> Result<Vec<String>, CommandError> {
        if let Some((e, _)) = cells.first() {
            return Err(wrong(context, "cell", e));
        }
        objects
            .iter()
            .map(|(t, k)| if types.contains(t) { Ok(k.clone()) } else { Err(wrong(context, t.as_str(), k)) })
            .collect()
    };
    Ok(match context {
        EditContext::Drawing => Picked::Drawing(only(&[ObjectType::Stroke, ObjectType::DrawingNode])?),
        EditContext::Staging => Picked::Elements(only(&[ObjectType::Element])?),
        EditContext::Timeline if cells.is_empty() => Picked::Elements(only(&[ObjectType::Element])?),
        EditContext::Xsheet | EditContext::Timeline => {
            // A selected column stands for all its cells.
            for (t, k) in &objects {
                if *t != ObjectType::Element {
                    return Err(wrong(context, t.as_str(), k));
                }
                let n = u32::try_from(frames_of(doc, k).len()).unwrap_or(u32::MAX);
                cells.extend((1..=n).map(|f| (k.clone(), f)));
            }
            for (e, _) in &cells {
                if !has_exposure(doc, e) && !(sound && is_sound(doc, e)) {
                    return Err(CommandError::with_details(
                        "edit.wrongElementType",
                        format!("element `{e}` has no exposure cells"),
                        json!({ "elementId": e }),
                    ));
                }
            }
            cells.sort();
            cells.dedup();
            Picked::Cells(cells)
        }
        EditContext::FunctionEditor => {
            if objects.iter().all(|(t, _)| *t == ObjectType::Key) {
                Picked::Keys(only(&[ObjectType::Key])?)
            } else {
                Picked::Points(only(&[ObjectType::MotionPoint])?)
            }
        }
        EditContext::Library => Picked::Library(only(&[ObjectType::LibraryItem, ObjectType::LibraryFolder])?),
        EditContext::Auto => return Err(CommandError::internal("unresolved edit context")),
    })
}

/// Reports what a cut, copy or delete acts on (11 P4, §7.2 `targets`; C12-R2-08): the context and the objects or
/// cells, whether given or taken from the selection.
fn report_picked(cx: &mut Cx, context: EditContext, picked: &Picked) {
    let ids: Vec<String> = match picked {
        Picked::Drawing(k) | Picked::Elements(k) | Picked::Keys(k) | Picked::Points(k) | Picked::Library(k) => {
            k.clone()
        }
        Picked::Cells(c) => c.iter().map(|(e, f)| cell_ref(e, *f)).collect(),
    };
    cx.set_targets(json!({ "context": context.as_str(), "ids": ids }));
}

/// Drawing-object keys without those inside another selected node (cutting a layer cuts its strokes).
fn top_level(doc: &Document, keys: &[String]) -> Vec<String> {
    let set: BTreeSet<&String> = keys.iter().collect();
    keys.iter()
        .filter(|k| {
            let mut cur = doc.locate(k).and_then(|l| l.parent.clone());
            while let Some(p) = cur {
                if set.contains(&p) {
                    return false;
                }
                cur = doc.locate(&p).filter(|l| l.ty == ObjectType::DrawingNode).and_then(|l| l.parent.clone());
            }
            true
        })
        .cloned()
        .collect()
}

/// `(channel name, element id)` of a key or motion point.
fn channel_of(doc: &Document, key: &str) -> Result<(String, String, String), CommandError> {
    let loc = doc.locate(key).ok_or_else(|| internal("indexed key"))?;
    let channel = loc.parent.clone().ok_or_else(|| internal("key without channel"))?;
    let element =
        doc.locate(&channel).and_then(|l| l.parent.clone()).ok_or_else(|| internal("channel without element"))?;
    let el = Id::parse(&element).ok().and_then(|id| doc.element(&id)).ok_or_else(|| internal("element"))?;
    let name = el
        .channels()
        .iter()
        .flatten()
        .find(|(_, c)| c.id().as_str() == channel)
        .map(|(n, _)| n.clone())
        .ok_or_else(|| internal("channel name"))?;
    Ok((name, element, channel))
}

// ----- copy ---------------------------------------------------------------------------------------------------------

fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// The clipboard content of a selection; `opts` filters keys by group (cut special).
fn copy_content(
    cx: &Cx,
    context: EditContext,
    picked: &Picked,
    opts: Option<&TimelineEditOptions>,
) -> Result<Clipboard, CommandError> {
    let doc = cx.document()?;
    let raw = |k: &str| -> Result<Map<String, Value>, CommandError> { Ok(obj(doc.object_raw_json(k)?.1)) };
    let mut payload = super::transfer::ArtPayload::of(doc);
    let (kind, items): (ClipboardKind, Vec<Map<String, Value>>) = match picked {
        Picked::Drawing(keys) => {
            (ClipboardKind::DrawingObjects, top_level(doc, keys).iter().map(|k| raw(k)).collect::<Result<_, _>>()?)
        }
        Picked::Elements(keys) => {
            // 05 §15: the selected nodes with all their descendants; each item says where it hangs (`parentId`).
            let mut items = Vec::new();
            for (_, picked) in with_descendants(doc, keys)? {
                for (id, parent) in picked {
                    let mut m = raw(&id)?;
                    m.insert("parentId".into(), json!(parent));
                    // A bone names its skeleton and its rest frame in skeleton space (ruling F-121 item 1), so a paste
                    // places it without the source bone, which a cut removes.
                    if let Ok(bone) = Id::parse(&id)
                        && doc.element(&bone).is_some_and(|e| *e.element_type() == ElementType::Bone)
                    {
                        if let Some(sk) = super::anim_bone::skeleton_above(doc, &bone) {
                            m.insert("sourceSkeletonId".into(), json!(sk.as_str()));
                        }
                        if let Ok((root, direction, length)) = super::anim_bone::rest_frame(doc, &bone) {
                            m.insert(
                                "restFrame".into(),
                                json!({ "x": root[0], "y": root[1], "rotation": direction, "length": length }),
                            );
                        }
                    }
                    // The copy carries the element's drawing bank (C31-R1-04).
                    if let Some(b) = m.get("drawingBankId").and_then(Value::as_str).and_then(|b| Id::parse(b).ok()) {
                        payload.capture_bank(cx, doc, &b)?;
                    }
                    items.push(m);
                }
            }
            (ClipboardKind::Elements, items)
        }
        Picked::Cells(cells) => {
            let first = cells.iter().map(|(_, f)| *f).min().unwrap_or(1);
            let mut items = Vec::with_capacity(cells.len());
            for (e, f) in cells {
                let frames = frames_of(doc, e);
                let d = frames.get((*f as usize).saturating_sub(1)).cloned().flatten();
                if let Some(id) = d.as_deref().and_then(|d| Id::parse(d).ok()) {
                    payload.capture_drawing(cx, doc, &id)?;
                }
                if let Some(x) = Id::parse(e).ok().and_then(|id| doc.element(&id)) {
                    payload.element_types.insert(e.clone(), x.element_type().as_str().to_owned());
                }
                if let Some(t) =
                    Id::parse(e).ok().and_then(|id| doc.element(&id).and_then(|x| x.cell_notes().get(f).cloned()))
                {
                    payload.notes.entry(e.clone()).or_default().insert((f - first).to_string(), t);
                }
                items.push(obj(json!({ "elementId": e, "frameOffset": f - first, "drawingRef": d })));
            }
            (ClipboardKind::Cells, items)
        }
        Picked::Keys(keys) => {
            let mut items = Vec::new();
            for k in keys {
                let (channel, element, _) = channel_of(doc, k)?;
                if opts.is_some_and(|o| !o.channel_enabled(&channel)) {
                    continue;
                }
                items.push(obj(json!({ "channel": channel, "elementId": element, "key": doc.object_raw_json(k)?.1 })));
            }
            (ClipboardKind::Keyframes, items)
        }
        Picked::Points(keys) => {
            // One clipboard with `anim.point.copy` (design note 8 §1): the point and, for a keyframe, its values.
            let Some(k) = keys.first() else { return Err(nothing_selected(context)) };
            (ClipboardKind::MotionPoint, vec![super::anim_clipboard::point_item(doc, k)?.0])
        }
        Picked::Library(keys) => {
            (ClipboardKind::Templates, top_level_library(doc, keys).iter().map(|k| raw(k)).collect::<Result<_, _>>()?)
        }
    };
    Ok(Clipboard {
        kind,
        source_context: Some(context.as_str().to_owned()),
        source_project_id: Some(doc.project().id().as_str().to_owned()),
        item_count: u32::try_from(items.len()).unwrap_or(u32::MAX),
        items: Some(items),
        options: match opts {
            Some(o) => Some(obj(to_json(o)?)),
            None => None,
        },
        payload: Some(payload),
    })
}

fn top_level_library(doc: &Document, keys: &[String]) -> Vec<String> {
    let set: BTreeSet<&String> = keys.iter().collect();
    keys.iter()
        .filter(|k| {
            let mut cur = doc.locate(k).and_then(|l| l.parent.clone());
            while let Some(p) = cur {
                if set.contains(&p) {
                    return false;
                }
                cur = doc.locate(&p).and_then(|l| l.parent.clone());
            }
            true
        })
        .cloned()
        .collect()
}

fn store(cx: &mut Cx, clip: &Clipboard) -> Result<ClipboardSummary, CommandError> {
    store_clipboard(cx, clip)
}

// ----- delete -------------------------------------------------------------------------------------------------------

fn check_drawing_unlocked(doc: &Document, drawing: &str) -> Result<(), CommandError> {
    if Id::parse(drawing).ok().and_then(|d| doc.drawing(&d).map(|x| *x.locked())).unwrap_or(false) {
        return Err(CommandError::with_details(
            "drawing.locked",
            format!("drawing `{drawing}` is locked"),
            json!({ "drawingId": drawing }),
        ));
    }
    Ok(())
}

/// Removal operations for objects inside entries (from the last array position first).
fn removals(doc: &Document, keys: &[String]) -> Result<Vec<(EntryKey, Vec<PatchOp>)>, CommandError> {
    let mut by_entry: Vec<(EntryKey, Vec<String>)> = Vec::new();
    for k in keys {
        let (entry, _, at) = doc.object_pointer(k)?;
        match by_entry.iter_mut().find(|(e, _)| *e == entry) {
            Some((_, v)) => v.push(at),
            None => by_entry.push((entry, vec![at])),
        }
    }
    Ok(by_entry
        .into_iter()
        .map(|(e, mut ptrs)| {
            ptrs.sort_by_key(|p| std::cmp::Reverse(pointer_key(p)));
            (e, ptrs.iter().map(|p| op("remove", p, None)).collect())
        })
        .collect())
}

/// Removes the keys of `keys` that are an effect's, with the keyframes they belong to (06 §2.10), and answers the others.
fn remove_effect_keys(cx: &mut Cx, doc: &Document, keys: &[String]) -> Result<Vec<String>, CommandError> {
    let mut others = Vec::new();
    let mut of: BTreeMap<String, BTreeMap<String, BTreeSet<&str>>> = BTreeMap::new();
    for k in keys {
        let (channel, element, _) = channel_of(doc, k)?;
        let ty = Id::parse(&element).ok().and_then(|id| doc.element(&id)).map(|e| *e.element_type());
        match (ty.and_then(|t| super::fx_params::animated_param(t, &channel)), k.rsplit_once('/')) {
            (Some(_), Some((_, id))) => {
                of.entry(element).or_default().entry(channel).or_default().insert(id);
            }
            _ => others.push(k.clone()),
        }
    }
    let mut budget = super::timing::Budget::new("removing an effect's keyframes");
    for (element, channels) in of {
        let id = Id::parse(&element)?;
        let data = super::anim_common::data_of(doc, &id, &mut budget)?;
        let mut edit = super::anim_common::ChannelEdit::read(doc, &id)?;
        for (name, gone) in channels {
            let (out, kept): (Vec<_>, Vec<_>) =
                edit.keys_now(&name)?.into_iter().partition(|k| gone.contains(k.id().as_str()));
            for k in &out {
                edit.touch(*k.frame());
            }
            edit.put_keys(cx, &name, kept)?;
        }
        edit.companions.clear();
        let mut changes = super::timing::Changes::default();
        edit.stage(cx, &mut changes)?;
        changes.stage(cx)?;
        super::anim_common::emit_changed(cx, &data, &edit);
    }
    Ok(others)
}

/// The Timeline tree without the given nodes; the children of a removed node take its place (04 `element.delete`:
/// children are re-attached to the deleted element's parent).
fn tree_without(nodes: &Value, gone: &BTreeSet<String>) -> Value {
    let mut out = Vec::new();
    for n in nodes.as_array().into_iter().flatten() {
        let children = n.get("children").map(|c| tree_without(c, gone));
        if n.get("id").and_then(Value::as_str).is_some_and(|id| gone.contains(id)) {
            out.extend(children.and_then(|c| c.as_array().cloned()).unwrap_or_default());
        } else {
            let mut n = n.clone();
            if let Some(c) = children {
                n["children"] = c;
            }
            out.push(n);
        }
    }
    Value::Array(out)
}

/// The Timeline tree of a scene as `child → parent` (roots map to `None`) and its pre-order.
fn tree_shape(nodes: &Value) -> (BTreeMap<String, Option<String>>, Vec<String>) {
    fn walk(
        nodes: &Value,
        parent: Option<&str>,
        parents: &mut BTreeMap<String, Option<String>>,
        order: &mut Vec<String>,
    ) {
        for n in nodes.as_array().into_iter().flatten() {
            let Some(id) = n.get("id").and_then(Value::as_str) else { continue };
            parents.insert(id.to_owned(), parent.map(str::to_owned));
            order.push(id.to_owned());
            if let Some(c) = n.get("children") {
                walk(c, Some(id), parents, order);
            }
        }
    }
    let (mut parents, mut order) = (BTreeMap::new(), Vec::new());
    walk(nodes, None, &mut parents, &mut order);
    (parents, order)
}

/// Elements of one scene in Timeline pre-order, each with its parent in the scene tree.
type Forest = Vec<(String, Option<String>)>;

/// The selected elements and all their descendants (05 §15), per scene, in Timeline pre-order, each with its
/// parent in the scene tree.
fn with_descendants(doc: &Document, keys: &[String]) -> Result<Vec<(String, Forest)>, CommandError> {
    let mut by_scene: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for k in keys {
        let id = Id::parse(k)?;
        let scene = doc.scene_of(&id).ok_or_else(|| internal("element without scene"))?;
        by_scene.entry(scene.as_str().to_owned()).or_default().insert(k.clone());
    }
    let mut out = Vec::new();
    for (scene, roots) in by_scene {
        let sj = doc.entry_raw_json(&EntryKey::Scene(Id::parse(&scene)?))?;
        let (parents, order) = tree_shape(&sj["tree"]);
        let inside = |id: &str| {
            let mut cur = Some(id.to_owned());
            while let Some(c) = cur {
                if roots.contains(&c) {
                    return true;
                }
                cur = parents.get(&c).cloned().flatten();
            }
            false
        };
        let picked: Vec<(String, Option<String>)> =
            order.iter().filter(|id| inside(id)).map(|id| (id.clone(), parents.get(id).cloned().flatten())).collect();
        out.push((scene, picked));
    }
    Ok(out)
}

/// Derived and transient element properties (AG-04): carried on the clipboard as information, never stored.
const ELEMENT_DERIVED: [&str; 13] = [
    "path",
    "parentId",
    "sourceSkeletonId",
    "restFrame",
    "childIds",
    "depth",
    "timelineIndex",
    "xsheetIndex",
    "cloneGroupId",
    "cloneIds",
    "drawingCount",
    "hiddenByParent",
    "effectiveMarkerColour",
];

/// Rewrites element references (schema `x-ref: "element"` locations, never inside opaque data) through `map`.
pub(crate) fn remap_element_refs(v: &mut Value, map: &BTreeMap<String, String>, at: &str) {
    match v {
        Value::String(s) => {
            if let Some(new) = map.get(s.as_str())
                && tt_model::schema::property_schema(ObjectType::Element, at)
                    .is_some_and(|x| x.get("x-ref").and_then(Value::as_str) == Some("element"))
            {
                *s = new.clone();
            }
        }
        Value::Object(m) => {
            for (k, x) in m.iter_mut().filter(|(k, _)| !OPAQUE.contains(&k.as_str())) {
                remap_element_refs(x, map, &format!("{at}/{}", tt_model::pointer::escape(k)));
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter_mut().enumerate() {
                remap_element_refs(x, map, &format!("{at}/{i}"));
            }
        }
        _ => {}
    }
}

/// Opaque members (10 §2.2): never interpreted, never traversed.
const OPAQUE: [&str; 2] = ["meta", "ext"];

/// Fixes for references to deleted elements in an element's JSON (10 §7.2 dangling-reference repair, applied when
/// elements are deleted; SI-022). Only locations the element schema declares as element references (`x-ref:
/// "element"`) count, and opaque `meta`/`ext` data is never entered (C12-R2-05): a reference inside a list item
/// removes the item, a listed ID removes the entry, any other reference becomes `null`.
fn reference_fixes(v: &Value, ids: &BTreeSet<String>, at: &str, in_item: Option<&str>, out: &mut Vec<PatchOp>) {
    let is_ref = |p: &str| {
        tt_model::schema::property_schema(ObjectType::Element, p)
            .is_some_and(|s| s.get("x-ref").and_then(Value::as_str) == Some("element"))
    };
    match v {
        Value::String(s) if ids.contains(s) && is_ref(at) => match in_item {
            Some(item) => {
                if !out.iter().any(|o| o.path == item) {
                    out.push(op("remove", item, None));
                }
            }
            None => out.push(op("replace", at, Some(Value::Null))),
        },
        Value::Object(m) => {
            for (k, x) in m.iter().filter(|(k, _)| !OPAQUE.contains(&k.as_str())) {
                reference_fixes(x, ids, &format!("{at}/{}", tt_model::pointer::escape(k)), in_item, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                let here = format!("{at}/{i}");
                match x {
                    Value::String(s) if ids.contains(s) && is_ref(&here) => out.push(op("remove", &here, None)),
                    Value::Object(_) => reference_fixes(x, ids, &here, Some(&here), out),
                    _ => reference_fixes(x, ids, &here, in_item, out),
                }
            }
        }
        _ => {}
    }
}

/// Deletes the picked objects (staged); returns the deleted keys (cells as cell references).
/// `descendants`: a cut takes the selected nodes with their descendants (05 §15); a delete re-attaches the children
/// to the deleted element's parent (04 §8.3).
/// Deletes elements as `edit.delete` does (tree, column order, references; SI-022); used by `doc.import.json` with
/// `onConflict: "replace"`.
pub(crate) fn delete_elements(cx: &mut Cx, ids: Vec<String>) -> Result<(), CommandError> {
    if ids.is_empty() {
        return Ok(());
    }
    // A replacing import brings its own cameras, so the last-camera rule does not apply here.
    delete_with(cx, &Picked::Elements(ids), false, false, true).map(|_| ())
}

fn delete(cx: &mut Cx, picked: &Picked, remove_frames: bool, descendants: bool) -> Result<Vec<String>, CommandError> {
    delete_with(cx, picked, remove_frames, descendants, false)
}

/// The refusals of a deletion of `picked`, read-only (the precheck of cut and delete runs it too; ruling O-24): a
/// locked drawing of a drawing object, a locked element (with its descendants for a cut), the last camera of a scene
/// (not when a replacing import brings its own).
///
/// # Errors
/// `drawing.locked`, `element.locked`, `anim.lastCamera`.
fn deletion_refusal(doc: &Document, picked: &Picked, descendants: bool, replacing: bool) -> Result<(), CommandError> {
    match picked {
        Picked::Drawing(keys) => {
            for k in &top_level(doc, keys) {
                if let Some((d, _)) = k.split_once('/') {
                    check_drawing_unlocked(doc, d)?;
                }
            }
        }
        Picked::Elements(keys) => {
            // Per scene: the picked elements, with their descendants for a cut (one walk of the scene's tree).
            let mut by_scene: BTreeMap<&Id, BTreeSet<Id>> = BTreeMap::new();
            for k in keys {
                let id = Id::parse(k)?;
                let scene = doc.scene_of(&id).ok_or_else(|| internal("element without scene"))?;
                by_scene.entry(scene).or_default().insert(id);
            }
            for (scene, roots) in &by_scene {
                let mut gone = roots.clone();
                if descendants && let Some(sc) = doc.scene(scene) {
                    under(sc.tree(), false, roots, &mut gone);
                }
                for id in &gone {
                    if doc.element(id).is_some_and(|e| *e.locked()) {
                        return Err(CommandError::with_details(
                            "element.locked",
                            format!("element `{id}` is locked"),
                            json!({ "elementId": id.as_str() }),
                        ));
                    }
                }
                if !replacing {
                    super::anim_camera::refuse_last_camera(doc, scene, &|c| gone.contains(c))?;
                }
            }
        }
        Picked::Cells(cells) => {
            // A sound column's frames are emptied only while its element is editable (07 line 252).
            let mut seen = BTreeSet::new();
            for (e, _) in cells.iter().filter(|(e, _)| is_sound(doc, e)) {
                if seen.insert(e) {
                    super::sound_model::editable(doc, &Id::parse(e)?)?;
                }
            }
        }
        Picked::Keys(_) | Picked::Points(_) | Picked::Library(_) => {}
    }
    Ok(())
}

/// Adds every element under a node of `roots` (in `nodes`, or under one) to `out`.
fn under(nodes: &[tt_model::entities::scene::TreeNode], inside: bool, roots: &BTreeSet<Id>, out: &mut BTreeSet<Id>) {
    for n in nodes {
        let here = inside || roots.contains(&n.id);
        if here {
            out.insert(n.id.clone());
        }
        under(&n.children, here, roots, out);
    }
}

fn delete_with(
    cx: &mut Cx,
    picked: &Picked,
    remove_frames: bool,
    descendants: bool,
    replacing: bool,
) -> Result<Vec<String>, CommandError> {
    deletion_refusal(&cx.document()?.clone(), picked, descendants, replacing)?;
    // A deleted skeleton takes its bones and rows, its skin moving out to its place, as `element.delete` does (ruling
    // F-130 item 8). A deleted bone's surviving chains go to its nearest surviving ancestor bone, keeping their rest
    // place, as `anim.bone.delete` hands them up (ruling F-118 item 2): before the deletion reads the document. A cut
    // takes a skeleton's whole subtree, as it takes a peg's.
    let extended;
    let picked = match picked {
        Picked::Elements(keys) if !descendants => {
            let ids: Vec<Id> = keys.iter().filter_map(|k| Id::parse(k).ok()).collect();
            let ids = super::anim_bone::with_skeleton_rows(cx, &ids, true)?;
            super::anim_bone::hand_up_chains(cx, &ids)?;
            extended = Picked::Elements(ids.iter().map(|i| i.as_str().to_owned()).collect());
            &extended
        }
        _ => picked,
    };
    let doc = cx.document()?.clone();
    match picked {
        Picked::Drawing(keys) => {
            let keys = top_level(&doc, keys);
            for k in &keys {
                if let Some((d, _)) = k.split_once('/') {
                    check_drawing_unlocked(&doc, d)?;
                }
            }
            cx.patch_entries(removals(&doc, &keys)?)?;
            Ok(keys)
        }
        Picked::Keys(keys) => {
            let others = remove_effect_keys(cx, &doc, keys)?;
            if !others.is_empty() {
                cx.patch_entries(removals(&doc, &others)?)?;
            }
            Ok(keys.clone())
        }
        Picked::Points(keys) => {
            cx.patch_entries(removals(&doc, keys)?)?;
            Ok(keys.clone())
        }
        Picked::Library(keys) => {
            let keys = top_level_library(&doc, keys);
            cx.patch_entries(removals(&doc, &keys)?)?;
            Ok(keys)
        }
        Picked::Elements(keys) => {
            let mut changes: Vec<(EntryKey, Vec<PatchOp>)> = Vec::new();
            let mut deleted: BTreeSet<String> = BTreeSet::new();
            let mut scenes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            let all: Vec<String> = if descendants {
                with_descendants(&doc, keys)?.into_iter().flat_map(|(_, p)| p.into_iter().map(|(id, _)| id)).collect()
            } else {
                keys.clone()
            };
            for k in &all {
                let id = Id::parse(k)?;
                if doc.element(&id).is_some_and(|e| *e.locked()) {
                    return Err(CommandError::with_details(
                        "element.locked",
                        format!("element `{k}` is locked"),
                        json!({ "elementId": k }),
                    ));
                }
                let scene = doc.scene_of(&id).ok_or_else(|| internal("element without scene"))?;
                scenes.entry(scene.as_str().to_owned()).or_default().insert(k.clone());
            }
            for (scene, roots) in scenes {
                let sid = Id::parse(&scene)?;
                let sj = doc.entry_raw_json(&EntryKey::Scene(sid.clone()))?;
                let gone = roots;
                if !replacing {
                    super::anim_camera::refuse_last_camera(&doc, &sid, &|c| gone.contains(c.as_str()))?;
                }
                let stubs: Vec<Value> = sj["elements"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|s| s.get("id").and_then(Value::as_str).is_none_or(|id| !gone.contains(id)))
                    .cloned()
                    .collect();
                let columns: Vec<Value> = sj["columnOrder"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|c| c.as_str().is_none_or(|id| !gone.contains(id)))
                    .cloned()
                    .collect();
                let mut ops = vec![
                    op("replace", "/elements", Some(Value::Array(stubs))),
                    op("replace", "/tree", Some(tree_without(&sj["tree"], &gone))),
                    op("replace", "/columnOrder", Some(Value::Array(columns))),
                ];
                // The first remaining camera in Timeline order replaces a deleted current one (05 §12.1).
                if sj["currentCameraId"].as_str().is_some_and(|c| gone.contains(c)) {
                    let next = super::anim_camera::next_current(&doc, &sid, &|c| gone.contains(c.as_str()));
                    ops.push(op("replace", "/currentCameraId", Some(json!(next.as_ref().map(Id::as_str)))));
                    if let Some(n) = next {
                        cx.emit(
                            "anim.camera.currentChanged",
                            json!({ "sceneId": sid.as_str(), "cameraId": n.as_str() }),
                        );
                    }
                }
                changes.push((EntryKey::Scene(sid.clone()), ops));
                for id in &gone {
                    changes.push((EntryKey::Element(Id::parse(id)?), vec![op("remove", "", None)]));
                }
                // References from the remaining elements of the scene to the deleted ones.
                for other in doc.scene(&sid).map(|sc| sc.elements().ids().to_vec()).unwrap_or_default() {
                    if gone.contains(other.as_str()) {
                        continue;
                    }
                    let key = EntryKey::Element(other.clone());
                    let mut fixes = Vec::new();
                    reference_fixes(&doc.entry_raw_json(&key)?, &gone, "", None, &mut fixes);
                    if !fixes.is_empty() {
                        fixes.sort_by_key(|o| std::cmp::Reverse(pointer_key(&o.path)));
                        changes.push((key, fixes));
                    }
                }
                deleted.extend(gone);
            }
            cx.patch_entries(changes)?;
            Ok(deleted.into_iter().collect())
        }
        Picked::Cells(cells) => {
            let mut by_element: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
            let mut sound: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
            for (e, f) in cells {
                let to = if is_sound(&doc, e) { &mut sound } else { &mut by_element };
                to.entry(e.clone()).or_default().insert(*f);
            }
            // A sound column's cells are its placements: each run of selected frames is emptied, the last run first so
            // a closed gap moves nothing still to come (07 §7.2; M8 C8.1b).
            for (e, frames) in &sound {
                let id = Id::parse(e)?;
                let mut runs: Vec<(u32, u32)> = Vec::new();
                for &f in frames {
                    match runs.last_mut() {
                        Some((_, b)) if *b + 1 == f => *b = f,
                        _ => runs.push((f, f)),
                    }
                }
                for &(a, b) in runs.iter().rev() {
                    super::sound::empty_frames(cx, &id, a, b, remove_frames)?;
                }
            }
            let mut changes = super::timing::Changes::default();
            let mut noted = Vec::new();
            for (e, frames) in &by_element {
                let id = Id::parse(e)?;
                let mut all = frames_of(&doc, e);
                // Notes are frame-keyed cell data (SI-093): cleared with their cells, and following the cells a
                // removal shifts, in the same transaction as the exposure (C31-R2-04).
                let mut notes = super::timing::NoteEdit::none();
                for f in frames.iter().rev() {
                    let at = *f as usize;
                    notes.clear_old.push((at, at));
                    if remove_frames {
                        notes.map.then(tt_anim::exposure::remove_map(at, at));
                    }
                    let i = at.saturating_sub(1);
                    if i < all.len() {
                        if remove_frames {
                            all.remove(i);
                        } else {
                            all[i] = None;
                        }
                    }
                }
                changes.push(EntryKey::Element(id.clone()), vec![op("replace", "/exposure", Some(runs_of(&all)))]);
                super::timing::write_notes(&doc, &id, &notes, &mut changes, &mut noted)?;
            }
            cx.patch_entries(changes.into_vec())?;
            Ok(cells.iter().map(|(e, f)| cell_ref(e, *f)).collect())
        }
    }
}

// ----- paste --------------------------------------------------------------------------------------------------------

/// The child slots of the model's containment tree (10 §3): the only places a copied object holds other objects.
const CHILD_SLOTS: [&str; 9] =
    ["children", "nodes", "strokes", "channels", "keys", "points", "blocks", "placements", "sequences"];

/// Gives a copied model object, and the objects in its child slots, new IDs where their type is one of `types`
/// (container-local types get local IDs). Only the containment slots are followed; opaque `meta`/`ext` and every
/// other property are copied verbatim, whatever they look like (C12-R2-05).
pub(crate) fn regenerate(
    cx: &mut Cx,
    v: &mut Value,
    types: &[ObjectType],
    created: &mut Vec<(ObjectType, String)>,
) -> Result<(), CommandError> {
    let Value::Object(m) = v else { return Ok(()) };
    if let Some(ty) = m.get("type").and_then(Value::as_str).and_then(ObjectType::parse)
        && types.contains(&ty)
        && m.contains_key("id")
    {
        let id = cx.new_id(ty)?;
        m.insert("id".into(), json!(id.as_str()));
        m.insert("rev".into(), json!(0));
        created.push((ty, id.as_str().to_owned()));
    }
    for slot in CHILD_SLOTS {
        if let Some(x) = m.get_mut(slot) {
            regenerate_slot(cx, x, types, created)?;
        }
    }
    Ok(())
}

/// The objects of one child slot: a list, or a map of objects (`channels`).
fn regenerate_slot(
    cx: &mut Cx,
    v: &mut Value,
    types: &[ObjectType],
    created: &mut Vec<(ObjectType, String)>,
) -> Result<(), CommandError> {
    match v {
        Value::Array(a) => a.iter_mut().try_for_each(|x| regenerate(cx, x, types, created)),
        Value::Object(m) => m.values_mut().try_for_each(|x| regenerate(cx, x, types, created)),
        _ => Ok(()),
    }
}

/// `name`, or `name-2`, `name-3`, … — the first not in `taken`, within 64 characters (C31-R2-05).
fn unique(name: &str, taken: &BTreeSet<String>) -> String {
    tt_anim::exposure::plan_names(name, "", "-", 2, &|n| taken.contains(n), 1, false).concat()
}

/// The pointer of the first layer node of a drawing.
fn first_layer(nodes: &Value, at: &str) -> Option<String> {
    for (i, n) in nodes.as_array().into_iter().flatten().enumerate() {
        let here = format!("{at}/{i}");
        if n.get("kind").and_then(Value::as_str) == Some("layer") {
            return Some(here);
        }
        if let Some(found) = n.get("children").and_then(|c| first_layer(c, &format!("{here}/children"))) {
            return Some(found);
        }
    }
    None
}

/// Paste destination (01 §12.1): `{drawingId}`, `{elementId, frame}`, `{catalogId}`, `{functionId, frame}`,
/// `{objectIds}` or `{sceneId}`. Typed and closed: a wrong-typed or unknown field is refused by the parameter schema
/// before any default applies (C12-R2-09).
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Destination {
    /// Drawing to paste drawing objects into (default: the current drawing).
    #[serde(default, rename = "drawingId")]
    drawing: Option<String>,
    /// Element (column) to paste cells into (default: the current element).
    #[serde(default, rename = "elementId")]
    element: Option<String>,
    /// First frame (default: the current frame).
    #[serde(default)]
    #[schemars(range(min = 1, max = 100_000))]
    frame: Option<u32>,
    /// Library or folder to paste templates into (default: the project library).
    #[serde(default, rename = "catalogId")]
    catalog: Option<String>,
    /// Function (channel) to paste keys into (default: the same-named channel of the current element).
    #[serde(default, rename = "functionId")]
    function: Option<String>,
    /// Objects to paste onto (motion points, element properties; default: the selection).
    #[serde(default, rename = "objectIds")]
    #[schemars(length(max = 100_000))]
    objects: Option<Vec<String>>,
    /// Scene to paste elements into (default: the current scene).
    #[serde(default, rename = "sceneId")]
    scene: Option<String>,
}

/// What a paste created and modified.
#[derive(Debug, Default, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PasteResult {
    /// Created objects.
    created_ids: Vec<String>,
    /// Modified objects.
    modified_ids: Vec<String>,
    /// Warnings (options that do not apply).
    warnings: Vec<Warning>,
}

/// Special options of one paste.
#[derive(Clone, Copy)]
enum Special {
    None,
    Timeline(TimelineEditOptions),
    MotionPoint(MotionPointPasteOptions),
}

fn current_scene(cx: &Cx, given: Option<&str>) -> Result<Id, CommandError> {
    match given {
        Some(s) => Ok(Id::parse(&cx.resolve_as(s, ObjectType::Scene)?)?),
        None => {
            cx.app().scene.clone().ok_or_else(|| {
                CommandError::with_details(codes::COMMAND_DISABLED, "there is no current scene", json!({}))
            })
        }
    }
}

#[allow(clippy::too_many_lines)]
fn paste(
    cx: &mut Cx,
    context: EditContext,
    clip: &Clipboard,
    dest: &Destination,
    special: Special,
) -> Result<PasteResult, CommandError> {
    let doc = cx.document()?.clone();
    let items: Vec<Map<String, Value>> = clip.items.clone().unwrap_or_default();
    let mut out = PasteResult::default();
    let topts = match special {
        Special::Timeline(o) => Some(o),
        _ => None,
    };

    if let Some(o) = topts {
        for name in o.not_applied() {
            out.warnings.push(Warning {
                code: "edit.optionNotApplied".into(),
                message: format!("option {name} is not applied yet"),
                object_ids: Vec::new(),
            });
        }
    }
    let mut changes: Vec<(EntryKey, Vec<PatchOp>)> = Vec::new();
    match clip.kind {
        ClipboardKind::DrawingObjects => {
            if context != EditContext::Drawing && dest.drawing.is_none() {
                return Err(not_allowed(clip.kind, context, "drawing objects paste into a drawing"));
            }
            let drawing = match &dest.drawing {
                Some(d) => cx.resolve_as(d, ObjectType::Drawing)?,
                None => cx
                    .resolve_as("@current", ObjectType::Drawing)
                    .map_err(|_| not_allowed(clip.kind, context, "there is no current drawing"))?,
            };
            check_drawing_unlocked(&doc, &drawing)?;
            cx.set_targets(json!({ "context": context.as_str(), "destination": { "drawingId": drawing } }));
            let dj = doc.entry_raw_json(&EntryKey::Drawing(Id::parse(&drawing)?))?;
            let mut ops = Vec::new();
            for item in items {
                let mut v = Value::Object(item);
                let mut created = Vec::new();
                regenerate(cx, &mut v, &[ObjectType::DrawingNode, ObjectType::Stroke], &mut created)?;
                let ty = v.get("type").and_then(Value::as_str).unwrap_or_default();
                if let Some((_, id)) = created.first() {
                    out.created_ids.push(format!("{drawing}/{id}"));
                }
                if ty == "stroke" {
                    let layer = first_layer(&dj["nodes"], "/nodes")
                        .ok_or_else(|| not_allowed(clip.kind, context, "the drawing has no layer"))?;
                    ops.push(op("add", &format!("{layer}/strokes/-"), Some(v)));
                } else {
                    ops.push(op("add", "/nodes/-", Some(v)));
                }
            }
            changes.push((EntryKey::Drawing(Id::parse(&drawing)?), ops));
        }
        ClipboardKind::Elements => {
            if !matches!(context, EditContext::Staging | EditContext::Timeline) && dest.scene.is_none() {
                return Err(not_allowed(clip.kind, context, "elements paste into the Timeline or the camera view"));
            }
            let scene = current_scene(cx, dest.scene.as_deref())?;
            cx.set_targets(json!({ "context": context.as_str(), "destination": { "sceneId": scene.as_str() } }));
            let sc = doc.scene(&scene).ok_or_else(|| internal("scene"))?;
            let mut taken: BTreeSet<String> =
                sc.elements().ids().iter().filter_map(|e| doc.element(e)).map(|e| e.name().clone()).collect();
            // Every copied element gets a new ID first, so references between copied elements (the scene tree,
            // `x-ref: "element"` properties) are remapped onto the copies (05 §15: the copied forest is pasted whole).
            let mut prepared: Vec<(String, Option<String>, Value)> = Vec::new();
            for item in items {
                // A reference item (`{elementId}`) pastes a copy of that element of the project (SI-021).
                let (old, parent, v) = match item.get("elementId").and_then(Value::as_str) {
                    Some(r) => {
                        let key = cx
                            .resolve_as(r, ObjectType::Element)
                            .map_err(|_| not_allowed(clip.kind, context, "a copied element is not in this project"))?;
                        (key.clone(), None, doc.object_raw_json(&key)?.1)
                    }
                    None => {
                        let old = item.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
                        let parent = item.get("parentId").and_then(Value::as_str).map(str::to_owned);
                        (old, parent, Value::Object(item))
                    }
                };
                prepared.push((old, parent, v));
            }
            let mut map: BTreeMap<String, String> = BTreeMap::new();
            for (old, _, _) in &prepared {
                let id = cx.new_id(ObjectType::Element)?;
                map.insert(old.clone(), id.as_str().to_owned());
            }
            let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
            let mut roots: Vec<String> = Vec::new();
            let mut new_banks: BTreeMap<String, (Id, BTreeMap<String, String>)> = BTreeMap::new();
            // A live bank with the copy's bank ID is the source bank only when the copy was made in this project.
            let same_project = copied_here(clip, &doc);
            let mut scene_ops = Vec::new();
            // A pasted bone that is a root of the copy has no place at the top level (05 §13.1; rulings F-118 item 1,
            // F-121 item 1): the chain joins, freestanding, the bone group of the skeleton of the current selection (a
            // bone, a skeleton or a skin element of one), else of the skeleton it was copied from when that still
            // exists in this scene; its root keeps its rest place and direction in skeleton space (a chained source's
            // rest made absolute, 05 §13.2). Otherwise the document's rule refuses the paste (`tree.invalid`).
            let selected_skeleton = cx
                .app()
                .selection_list("staging")
                .iter()
                .chain(cx.app().selection_list("timeline").iter())
                .filter_map(|k| Id::parse(k).ok())
                .find_map(|id| super::anim_bone::skeleton_above(&doc, &id))
                .filter(|sk| doc.scene_of(sk) == Some(&scene));
            let mut bone_home: BTreeMap<String, String> = BTreeMap::new();
            for (old, parent, mut v) in prepared {
                let id = map.get(&old).cloned().ok_or_else(|| internal("mapped id"))?;
                match parent.as_ref().and_then(|p| map.get(p)) {
                    Some(np) => children.entry(np.clone()).or_default().push(id.clone()),
                    None => roots.push(id.clone()),
                }
                let is_root = parent.as_ref().and_then(|p| map.get(p)).is_none();
                if is_root && v.get("elementType").and_then(Value::as_str) == Some("bone") {
                    let src = Id::parse(&old).ok().filter(|s| doc.element(s).is_some());
                    // The source skeleton: as the clipboard names it, else (a reference item) the live bone's.
                    let source_skeleton = v
                        .get("sourceSkeletonId")
                        .and_then(Value::as_str)
                        .and_then(|k| Id::parse(k).ok())
                        .or_else(|| src.as_ref().and_then(|s| super::anim_bone::skeleton_above(&doc, s)))
                        .filter(|sk| doc.element(sk).is_some() && doc.scene_of(sk) == Some(&scene));
                    let home = selected_skeleton.clone().or(source_skeleton);
                    if let Some(skeleton) = home
                        && let Ok((group, _)) = super::anim_bone::groups(&doc, &skeleton)
                        && let Some(at) = tree_pointer(sc.tree(), &group, "/tree")
                    {
                        let frame = v.get("restFrame").cloned().or_else(|| {
                            src.as_ref()
                                .and_then(|s| super::anim_bone::rest_frame(&doc, s).ok())
                                .map(|(r, d, l)| json!({ "x": r[0], "y": r[1], "rotation": d, "length": l }))
                        });
                        if let Some(f) = frame {
                            v["bone"]["rest"] = f;
                        }
                        bone_home.insert(id.clone(), format!("{at}/children/-"));
                    }
                }
                if let Some(bank) = v.get("drawingBankId").and_then(Value::as_str).map(str::to_owned)
                    && !(same_project && Id::parse(&bank).ok().is_some_and(|b| doc.bank(&b).is_some()))
                {
                    // The source bank is not in this project (another project — even one using the same bank ID —
                    // or its last user deleted): the copy carries it; it becomes a new bank here, once per source
                    // bank (C31-R1-04, C31-R3-02).
                    let payload = clip.payload.as_ref().filter(|p| p.banks.contains_key(&bank)).ok_or_else(|| {
                        not_allowed(clip.kind, context, "the copied element's drawings are not in this project")
                    })?;
                    if !new_banks.contains_key(&bank) {
                        let mut staged = super::timing::Changes::default();
                        let made = super::transfer::new_bank_from(cx, payload, &mut staged, &bank)?;
                        changes.extend(staged.into_vec());
                        new_banks.insert(bank.clone(), made);
                    }
                    if let Some((nb, dmap)) = new_banks.get(&bank) {
                        v["drawingBankId"] = json!(nb.as_str());
                        if let Some(Value::Array(runs)) = v.get_mut("exposure") {
                            for r in runs.iter_mut() {
                                if let Some(d) = r.get(0).and_then(Value::as_str).and_then(|d| dmap.get(d)) {
                                    r[0] = json!(d);
                                }
                            }
                        }
                    }
                }
                if let Some(m) = v.as_object_mut() {
                    for k in ELEMENT_DERIVED {
                        m.shift_remove(k);
                    }
                }
                let mut nested = Vec::new();
                for key in ["channels", "blocks", "placements", "sequences"] {
                    if let Some(x) = v.get_mut(key) {
                        regenerate_slot(
                            cx,
                            x,
                            &[
                                ObjectType::Channel,
                                ObjectType::ParticleBlock,
                                ObjectType::SoundPlacement,
                                ObjectType::MediaSequence,
                            ],
                            &mut nested,
                        )?;
                    }
                }
                remap_element_refs(&mut v, &map, "");
                let ty = v.get("elementType").and_then(|t| serde_json::from_value::<ElementType>(t.clone()).ok());
                let own = v.get("name").and_then(Value::as_str).unwrap_or("Element");
                let name = match ty {
                    // An effect's name has 20 characters (06 §2.5).
                    Some(t) if t.is_effect() && taken.contains(own) => {
                        let most = super::element::copy_limit(t, own);
                        tt_anim::exposure::numbered_name(own, "-", 2, &|n| taken.contains(n), most)
                    }
                    _ => unique(own, &taken),
                };
                taken.insert(name.clone());
                v["id"] = json!(id);
                v["rev"] = json!(0);
                v["name"] = json!(name);
                let cell_based = ty.is_some_and(ElementType::is_cell_based);
                scene_ops.push(op("add", "/elements/-", Some(json!({ "id": id, "type": "element" }))));
                if cell_based {
                    scene_ops.push(op("add", "/columnOrder/-", Some(json!(id))));
                }
                changes.push((EntryKey::Element(Id::parse(&id)?), vec![op("add", "", Some(v))]));
                out.created_ids.push(id);
            }
            fn node(id: &str, children: &BTreeMap<String, Vec<String>>) -> Value {
                let kids: Vec<Value> = children.get(id).into_iter().flatten().map(|c| node(c, children)).collect();
                json!({ "id": id, "children": kids })
            }
            for r in &roots {
                let at = bone_home.get(r).map_or("/tree/-", String::as_str);
                scene_ops.push(op("add", at, Some(node(r, &children))));
            }
            changes.push((EntryKey::Scene(scene), scene_ops));
        }
        ClipboardKind::Cells => {
            if !matches!(context, EditContext::Xsheet | EditContext::Timeline) && dest.element.is_none() {
                return Err(not_allowed(clip.kind, context, "cells paste into the Exposure Sheet or the Timeline"));
            }
            let target = match &dest.element {
                Some(e) => cx.resolve_as(e, ObjectType::Element)?,
                None => cx
                    .resolve_as("@current", ObjectType::Element)
                    .map_err(|_| not_allowed(clip.kind, context, "there is no current element"))?,
            };
            let start = dest.frame.unwrap_or(cx.app().frame).max(1);
            cx.set_targets(
                json!({ "context": context.as_str(), "destination": { "elementId": target, "frame": start } }),
            );
            // Source columns in order of first appearance map onto the target column and the following ones.
            let mut sources: Vec<String> = Vec::new();
            for it in &items {
                if let Some(e) = it.get("elementId").and_then(Value::as_str)
                    && !sources.iter().any(|x| x == e)
                {
                    sources.push(e.to_owned());
                }
            }
            let tid = Id::parse(&target)?;
            let scene = doc.scene_of(&tid).and_then(|s| doc.scene(s)).ok_or_else(|| internal("scene"))?;
            let order = scene.column_order();
            let at = order.iter().position(|c| *c == tid).unwrap_or(0);
            let opts = topts.unwrap_or_default();
            let insert = topts.is_some() && opts.create_delete_exposure;
            // One drawing transfer per destination bank for the whole paste (C31-R1-07/-13).
            let payload = clip.payload.clone().unwrap_or_else(|| fallback_payload(clip, &doc));
            let mut transfers: BTreeMap<Id, super::transfer::Transfer> = BTreeMap::new();
            let mut columns = Vec::with_capacity(sources.len());
            for n in 0..sources.len() {
                columns.push(if n == 0 {
                    tid.clone()
                } else {
                    order.get(at + n).cloned().ok_or_else(|| {
                        not_allowed(clip.kind, context, "not enough columns to the right of the target")
                    })?
                });
            }
            // The column types of the shared payload, for every pair before anything is placed (C31-R2-03).
            for (src, t) in sources.iter().zip(&columns) {
                let tel = doc.element(t).ok_or_else(|| internal("element"))?;
                if !tel.element_type().has_exposure() {
                    return Err(CommandError::with_details(
                        "edit.wrongElementType",
                        format!("element `{}` has no exposure cells", tel.name()),
                        json!({ "elementId": t.as_str() }),
                    ));
                }
                payload.check_column(&doc, src, t)?;
            }
            for (src, t) in sources.iter().zip(columns) {
                let tel = doc.element(&t).ok_or_else(|| internal("element"))?;
                let bank = tel.drawing_bank_id().clone().ok_or_else(|| internal("cell element without bank"))?;
                // Full-drawing overwrite or verbatim copy, the copy's payload first (C31-R1-13).
                let transfer = transfers.entry(bank.clone()).or_insert_with(|| {
                    super::transfer::Transfer::new(&doc, bank.clone(), super::transfer::Naming::Dashed)
                });
                let policy = super::transfer::Policy {
                    reuse: true,
                    fresh: false,
                    // A plain paste overwrites same-named drawings as built: three reviewer tests pin it
                    // (`c12_r2_contracts::cross_bank_cell_paste_cannot_overwrite_a_locked_drawing`,
                    // `c31_r1_contract::generic_paste_bridge_overwrites_opaque_drawing_properties`,
                    // `c31_r2_variants::r13_generic_overwrite_clone_group_preserves_full_drawing_and_locked_refusal`),
                    // brought to the orchestrator before E-13 reaches `edit.paste`.
                    overwrite: opts.overwrite_drawings || topts.is_none(),
                };
                let mut staged = super::timing::Changes::default();
                let mut frames = frames_of(&doc, t.as_str());
                let block: Vec<(u32, Option<String>)> = items
                    .iter()
                    .filter(|it| it.get("elementId").and_then(Value::as_str) == Some(src.as_str()))
                    .map(|it| {
                        (
                            u32::try_from(it.get("frameOffset").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0),
                            it.get("drawingRef").and_then(Value::as_str).map(str::to_owned),
                        )
                    })
                    .collect();
                let width = block.iter().map(|(o, _)| *o + 1).max().unwrap_or(0) as usize;
                // Rulings E-30 and E-36: a paste that writes over the destination cells (the plain paste, and a special
                // paste with the exposure option off) refuses with `drawing.locked` when a destination cell exposes a
                // locked drawing (04 lines 1074 and 1123, ruling D-80), as `cell.clipboard.apply` refuses. The check runs
                // per column, before this column places anything; the local changes of the columns before it are then
                // discarded with the refusal, and nothing reaches the document.
                if !insert {
                    let existing = frames_of(&doc, t.as_str());
                    let lo = (start as usize).saturating_sub(1);
                    for d in existing.iter().skip(lo).take(width).flatten() {
                        check_drawing_unlocked(&doc, d)?;
                    }
                }
                let mut placed: Vec<Option<String>> = vec![None; width];
                for (offset, d) in &block {
                    let resolved = match d {
                        None => None,
                        Some(d) => {
                            let did = Id::parse(d)?;
                            if payload.drawing(&doc, &did).is_none() {
                                return Err(not_allowed(clip.kind, context, "a copied drawing is not in this project"));
                            }
                            Some(transfer.place(cx, &doc, &payload, &mut staged, &did, policy)?.as_str().to_owned())
                        }
                    };
                    if let Some(slot) = placed.get_mut(*offset as usize) {
                        *slot = resolved;
                    }
                }

                // Pasted cells carry their notes and overwrite the destination's in the pasted range (SI-093).
                let first = start as usize;
                let carried: Vec<(usize, String)> = payload
                    .notes
                    .get(src.as_str())
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, text)| k.parse::<usize>().ok().map(|k| (first + k, text.clone())))
                    .collect();
                let note_edit = if insert {
                    super::timing::NoteEdit {
                        map: tt_anim::exposure::insert_map(first, width),
                        set: carried,
                        ..super::timing::NoteEdit::none()
                    }
                } else {
                    super::timing::NoteEdit {
                        clear_new: vec![(first, first + width.max(1) - 1)],
                        set: carried,
                        ..super::timing::NoteEdit::none()
                    }
                };
                let mut noted = Vec::new();
                super::timing::write_notes(&doc, &t, &note_edit, &mut staged, &mut noted)?;
                changes.extend(staged.into_vec());
                let from = (start as usize).saturating_sub(1);
                if from > frames.len() {
                    // Before the pasted block: blanks, or the last drawing extended (extendExposures).
                    let fill =
                        if opts.extend_exposures && topts.is_some() { frames.last().cloned().flatten() } else { None };
                    frames.resize(from, fill);
                }
                if insert {
                    for (i, f) in placed.into_iter().enumerate() {
                        frames.insert(from + i, f);
                    }
                } else {
                    if frames.len() < from + width {
                        frames.resize(from + width, None);
                    }
                    for (i, f) in placed.into_iter().enumerate() {
                        frames[from + i] = f;
                    }
                }
                changes.push((EntryKey::Element(t.clone()), vec![op("replace", "/exposure", Some(runs_of(&frames)))]));
                out.modified_ids.push(t.as_str().to_owned());
            }
            for tr in transfers.values() {
                out.created_ids.extend(tr.created.iter().cloned());
                out.modified_ids.extend(tr.modified.iter().cloned());
                super::timing::emit_bank(cx, &doc, &tr.bank, &tr.created, "created");
            }
        }
        ClipboardKind::Keyframes | ClipboardKind::FunctionPoints => {
            if context != EditContext::FunctionEditor && dest.function.is_none() {
                return Err(not_allowed(clip.kind, context, "keys paste into a function"));
            }
            if items.iter().any(|it| it.contains_key("point")) {
                return Err(not_allowed(clip.kind, context, "motion keyframes paste onto nodes")
                    .hint("paste channel keys that include the motion path with anim.channel.paste"));
            }
            let base = dest.frame.unwrap_or(cx.app().frame).max(1);
            let first = items
                .iter()
                .filter_map(|it| it.get("key").and_then(|k| k.get("frame")).and_then(Value::as_u64))
                .min()
                .unwrap_or(1);
            // Target channel per item: the given function, else the channel of the same name on the current element.
            let fixed = match &dest.function {
                Some(f) => Some(cx.resolve_as(f, ObjectType::Channel)?),
                None => None,
            };
            cx.set_targets(
                json!({ "context": context.as_str(), "destination": { "functionId": fixed, "frame": base } }),
            );
            let mut per_channel: BTreeMap<String, Vec<Value>> = BTreeMap::new();
            for it in &items {
                let name = it.get("channel").and_then(Value::as_str).unwrap_or_default();
                if topts.is_some_and(|o| !o.channel_enabled(name)) {
                    continue;
                }
                let channel = match &fixed {
                    Some(c) => c.clone(),
                    None => {
                        let el = cx
                            .app()
                            .element
                            .clone()
                            .and_then(|e| doc.element(&e).cloned())
                            .ok_or_else(|| not_allowed(clip.kind, context, "there is no current element"))?;
                        el.channels()
                            .iter()
                            .flatten()
                            .find(|(n, _)| n.as_str() == name)
                            .map(|(_, c)| c.id().as_str().to_owned())
                            .ok_or_else(|| {
                                not_allowed(clip.kind, context, "the current element has no such function")
                            })?
                    }
                };
                let mut key = it.get("key").cloned().unwrap_or(Value::Null);
                let frame = key.get("frame").and_then(Value::as_u64).unwrap_or(first);
                key["frame"] = json!(u64::from(base) + frame - first);
                per_channel.entry(channel).or_default().push(key);
            }
            let mut effects: BTreeMap<String, super::anim_common::ChannelEdit> = BTreeMap::new();
            for (channel, mut keys) in per_channel {
                let (ename, element, _) = (
                    channel_name(&doc, &channel)?,
                    doc.locate(&channel).and_then(|l| l.parent.clone()).ok_or_else(|| internal("channel"))?,
                    (),
                );
                let el = doc.element(&Id::parse(&element)?).ok_or_else(|| internal("element"))?;
                let existing: Vec<Value> = el
                    .channels()
                    .iter()
                    .flatten()
                    .find(|(n, _)| **n == ename)
                    .and_then(|(_, c)| c.keys().clone())
                    .map(|ks| ks.iter().map(to_json).collect::<Result<Vec<_>, _>>())
                    .transpose()?
                    .ok_or_else(|| {
                        not_allowed(clip.kind, context, "the function has no keys (a motion path takes motion points)")
                    })?;
                let frames: BTreeSet<u64> =
                    keys.iter().filter_map(|k| k.get("frame").and_then(Value::as_u64)).collect();
                let mut all: Vec<Value> = existing
                    .into_iter()
                    .filter(|k| k.get("frame").and_then(Value::as_u64).is_none_or(|f| !frames.contains(&f)))
                    .collect();
                for k in &mut keys {
                    let id = cx.new_id(ObjectType::Key)?;
                    k["id"] = json!(id.as_str());
                    k["rev"] = json!(0);
                    out.created_ids.push(format!("{channel}/{}", id.as_str()));
                }
                all.extend(keys);
                all.sort_by_key(|k| k.get("frame").and_then(Value::as_u64).unwrap_or(0));
                // An effect's curves keep their keyframes together, whatever is pasted into one (06 §2.10).
                if super::fx_params::animated_param(*el.element_type(), &ename).is_some() {
                    let edit = match effects.entry(element.clone()) {
                        std::collections::btree_map::Entry::Occupied(o) => o.into_mut(),
                        std::collections::btree_map::Entry::Vacant(v) => {
                            v.insert(super::anim_common::ChannelEdit::read(&doc, el.id())?)
                        }
                    };
                    for f in &frames {
                        edit.touch(u32::try_from(*f).unwrap_or(u32::MAX));
                    }
                    edit.whole.insert(ename.clone(), None);
                    edit.set_keys(cx, &ename, all)?;
                    continue;
                }
                let path = format!("/channels/{}/keys", tt_model::pointer::escape(&ename));
                changes.push((
                    EntryKey::Element(Id::parse(&element)?),
                    vec![op("replace", &path, Some(Value::Array(all)))],
                ));
            }
            let mut budget = super::timing::Budget::new("pasting an effect's keyframes");
            for edit in effects.values_mut() {
                let data = super::anim_common::data_of(&doc, &edit.id, &mut budget)?;
                let mut staged = super::timing::Changes::default();
                edit.stage(cx, &mut staged)?;
                changes.extend(staged.into_vec());
                super::anim_common::emit_changed(cx, &data, edit);
            }
        }
        ClipboardKind::MotionPoint => {
            // One paste with `anim.point.paste` (design note 8 §1): a plain paste takes every property, paste special
            // its options; the properties skipped are reported as `edit.optionNotApplied` for paste special.
            let chosen = match special {
                Special::MotionPoint(o) => o.chosen(),
                _ => super::anim_clipboard::ALL.to_vec(),
            };
            let targets: Vec<String> = match &dest.objects {
                Some(ids) => ids.clone(),
                None => selection_in(cx, EditContext::FunctionEditor),
            };
            let points: Vec<String> = cx
                .resolve_objects(&targets)?
                .into_iter()
                .filter(|(t, _)| *t == ObjectType::MotionPoint)
                .map(|(_, k)| k)
                .collect();
            if points.is_empty() {
                return Err(not_allowed(clip.kind, context, "select motion points to paste onto"));
            }
            cx.set_targets(json!({ "context": context.as_str(), "destination": { "objectIds": points } }));
            let pasted = super::anim_clipboard::paste_point(cx, clip, &points, &chosen)?;
            if matches!(special, Special::MotionPoint(_)) {
                for s in pasted.skipped {
                    out.warnings.push(Warning {
                        code: "edit.optionNotApplied".into(),
                        message: format!("option {} was not pasted ({})", s.property.as_str(), s.reason.as_str()),
                        object_ids: s.point_ids,
                    });
                }
            }
            out.modified_ids.extend(points);
            return Ok(out);
        }
        ClipboardKind::Templates => {
            if context != EditContext::Library && dest.catalog.is_none() {
                return Err(not_allowed(clip.kind, context, "templates paste into a library catalog"));
            }
            let container = match &dest.catalog {
                Some(c) => match cx.resolve(c)? {
                    Target::Object { ty: ObjectType::LibraryFolder | ObjectType::Library, key } => key,
                    _ => return Err(not_allowed(clip.kind, context, "catalogId names a library or folder")),
                },
                None => doc.library().id().as_str().to_owned(),
            };
            cx.set_targets(json!({ "context": context.as_str(), "destination": { "catalogId": container } }));
            let (entry, _, at) = doc.object_pointer(&container)?;
            let (_, cj) = doc.object_raw_json(&container)?;
            let mut taken: BTreeSet<String> = cj["children"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c.get("name").and_then(Value::as_str).map(str::to_owned))
                .collect();
            let mut ops = Vec::new();
            for item in items {
                let mut v = Value::Object(item);
                let mut created = Vec::new();
                regenerate(cx, &mut v, &[ObjectType::LibraryFolder, ObjectType::LibraryItem], &mut created)?;
                let name = unique(v.get("name").and_then(Value::as_str).unwrap_or("Item"), &taken);
                taken.insert(name.clone());
                v["name"] = json!(name);
                if let Some((_, id)) = created.first() {
                    out.created_ids.push(id.clone());
                }
                ops.push(op("add", &format!("{at}/children/-"), Some(v)));
            }
            changes.push((entry, ops));
        }
        ClipboardKind::ElementProperties => {
            let targets = match &dest.objects {
                Some(ids) => ids.clone(),
                None => selection_in(cx, EditContext::Staging),
            };
            if targets.is_empty() {
                return Err(not_allowed(clip.kind, context, "select elements to paste properties onto"));
            }
            let mut props = Map::new();
            for item in items {
                props.extend(item);
            }
            let modified = super::doc::stage_props(cx, &targets, &props)?;
            cx.set_targets(json!({ "context": context.as_str(), "destination": { "objectIds": modified } }));
            out.modified_ids.extend(modified);
            return Ok(out);
        }
        ClipboardKind::Image => {
            return Err(CommandError::not_implemented("edit.paste (image import, 09)", "M10"));
        }
    }
    cx.patch_entries(changes)?;
    if clip.kind == ClipboardKind::DrawingObjects {
        // Pasted strokes are noded with the drawing's layer (02 §3.12 item 1): report the pieces they became.
        cx.settle()?;
        let mut created = Vec::with_capacity(out.created_ids.len());
        for c in std::mem::take(&mut out.created_ids) {
            match c.split_once('/').and_then(|(d, local)| Id::parse(d).ok().map(|d| (d, local.to_owned()))) {
                Some((d, local)) => created.extend(cx.pieces_of(&d, &local).into_iter().map(|p| format!("{d}/{p}"))),
                None => created.push(c),
            }
        }
        out.created_ids = created;
    }
    Ok(out)
}

fn channel_name(doc: &Document, channel: &str) -> Result<String, CommandError> {
    let element = doc.locate(channel).and_then(|l| l.parent.clone()).ok_or_else(|| internal("channel"))?;
    let el = doc.element(&Id::parse(&element)?).ok_or_else(|| internal("element"))?;
    el.channels()
        .iter()
        .flatten()
        .find(|(_, c)| c.id().as_str() == channel)
        .map(|(n, _)| n.clone())
        .ok_or_else(|| internal("channel name"))
}

fn clipboard(cx: &Cx) -> Result<Clipboard, CommandError> {
    match &cx.session().clipboard {
        Some(v) => serde_json::from_value(Value::clone(v)).map_err(internal),
        None => Err(CommandError::with_details("edit.clipboardEmpty", "the clipboard is empty", json!({}))),
    }
}

// ----- declarations -------------------------------------------------------------------------------------------------

/// `context` + `objectIds` parameters of cut, copy and delete.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ObjectsParams {
    /// Context; `auto` follows the focused panel.
    #[serde(default)]
    context: EditContext,
    /// Objects or cells (default: the selection of the context).
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    object_ids: Option<Vec<String>>,
}

/// `{clipboard: {kind, itemCount}}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ClipResult {
    /// What the clipboard holds now.
    clipboard: ClipboardSummary,
}

#[command(
    id = "edit.cut",
    precheck = precheck_cut,
    kind = action,
    label = "Cut",
    scopes = [edit],
    undo = "Cut",
    needs_project,
    example(title = "Cut the peg Bob-P with what is attached to it", params = r#"{"context": "staging", "objectIds": ["scene:\"Intro\"/element:\"Bob-P\""]}"#),
)]
pub(crate) fn edit_cut(cx: &mut Cx, p: ObjectsParams) -> Result<ClipResult, CommandError> {
    let context = clip_context(cx, p.context);
    let picked = pick(cx, context, p.object_ids)?;
    report_picked(cx, context, &picked);
    let clip = copy_content(cx, context, &picked, None)?;
    delete(cx, &picked, false, true)?;
    let clipboard = store(cx, &clip)?;
    Ok(ClipResult { clipboard })
}

#[command(
    id = "edit.copy",
    precheck = precheck_copy,
    kind = ui,
    label = "Copy",
    scopes = [ui],
    needs_project,
    example(title = "Copy two cells of a column", params = r#"{"context": "xsheet", "objectIds": ["scene:#1/element:\"Bob\"/cell:#1", "scene:#1/element:\"Bob\"/cell:#2"]}"#),
)]
pub(crate) fn edit_copy(cx: &mut Cx, p: ObjectsParams) -> Result<ClipResult, CommandError> {
    let context = clip_context(cx, p.context);
    let picked = pick(cx, context, p.object_ids)?;
    report_picked(cx, context, &picked);
    let clip = copy_content(cx, context, &picked, None)?;
    let clipboard = store(cx, &clip)?;
    Ok(ClipResult { clipboard })
}

/// `{deletedIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeleteResult {
    /// Deleted objects (cells as cell references).
    deleted_ids: Vec<String>,
}

#[command(
    id = "edit.delete",
    precheck = precheck_delete,
    kind = action,
    label = "Delete",
    scopes = [edit],
    undo = "Delete",
    needs_project,
    example(title = "Clear the first cell of a column", params = r#"{"context": "xsheet", "objectIds": ["scene:#1/element:\"Bob\"/cell:#1"]}"#),
)]
pub(crate) fn edit_delete(cx: &mut Cx, p: ObjectsParams) -> Result<DeleteResult, CommandError> {
    let context = clip_context(cx, p.context);
    let picked = pick_with(cx, context, p.object_ids, true)?;
    report_picked(cx, context, &picked);
    // Plain Delete clears cells in both views (01 §6.2, as built since M3; ruling E-17); a sound column's frames are
    // emptied (07 §7.2).
    let deleted_ids = delete(cx, &picked, false, false)?;
    Ok(DeleteResult { deleted_ids })
}

/// The cell context a selection-based cell command acts in: the focused panel's (`timeline` or `xsheet`), the
/// Exposure Sheet's otherwise (ruling E-15).
pub(crate) fn focused_cell_context(cx: &Cx) -> EditContext {
    match resolve_edit_context(cx, EditContext::Auto) {
        EditContext::Timeline => EditContext::Timeline,
        _ => EditContext::Xsheet,
    }
}

/// `edit.paste` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasteParams {
    /// Context; `auto` follows the focused panel.
    #[serde(default)]
    context: EditContext,
    /// Where to paste: `{drawingId}`, `{elementId, frame}`, `{catalogId}`, `{functionId, frame}`, `{objectIds}` or
    /// `{sceneId}`.
    #[serde(default)]
    destination: Option<Destination>,
}

#[command(
    id = "edit.paste",
    precheck = precheck_paste,
    kind = action,
    label = "Paste",
    scopes = [edit],
    undo = "Paste",
    needs_project,
    example(title = "Paste copied cells at frame 30 of a column", params = r#"{"context": "xsheet", "destination": {"elementId": "scene:#1/element:\"Bob\"", "frame": 30}}"#),
)]
pub(crate) fn edit_paste(cx: &mut Cx, p: PasteParams) -> Result<PasteResult, CommandError> {
    let context = clip_context(cx, p.context);
    let clip = clipboard(cx)?;
    let dest = p.destination.unwrap_or_default();
    paste(cx, context, &clip, &dest, Special::None)
}

fn yes() -> bool {
    true
}

/// `edit.cutSpecial` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CutSpecialParams {
    /// Context; `auto` follows the focused panel.
    #[serde(default)]
    context: EditContext,
    /// Objects or cells (default: the selection).
    #[serde(default)]
    object_ids: Option<Vec<String>>,
    /// `TimelineEditOptions` (01 §12.4). Omitted fields: those stored for cut special, else 01 §6.3's defaults
    /// (overwrite existing drawings and update colours on; ruling E-19, SI-201).
    #[serde(default)]
    options: Option<Map<String, Value>>,
    /// Remember the options.
    #[serde(default = "yes")]
    remember: bool,
}

#[command(
    id = "edit.cutSpecial",
    precheck = precheck_cut_special,
    kind = action,
    label = "Cut Special",
    scopes = [edit],
    undo = "Cut Special",
    needs_project,
    example(title = "Cut cells and remove their frames", params = r#"{"context": "xsheet", "objectIds": ["scene:#1/element:\"Bob\"/cell:#1"], "options": {"createDeleteExposure": true}}"#),
    gui = "Edit menu (M4)",
)]
pub(crate) fn edit_cut_special(cx: &mut Cx, p: CutSpecialParams) -> Result<ClipResult, CommandError> {
    let context = resolve_edit_context(cx, p.context);
    agent_cut_special_in_staging(cx, context)?;
    let opts: TimelineEditOptions = merged(cx, "cutSpecial", p.options.as_ref())?;
    let picked = pick(cx, context, p.object_ids)?;
    report_picked(cx, context, &picked);
    let clip = copy_content(cx, context, &picked, Some(&opts))?;
    let picked = match picked {
        // Only the keys the key-group options select are cut.
        Picked::Keys(keys) => {
            let doc = cx.document()?.clone();
            Picked::Keys(
                keys.into_iter()
                    .filter(|k| channel_of(&doc, k).is_ok_and(|(n, _, _)| opts.channel_enabled(&n)))
                    .collect(),
            )
        }
        other => other,
    };
    delete(cx, &picked, opts.create_delete_exposure, true)?;
    for name in opts.not_applied() {
        cx.warn("edit.optionNotApplied", format!("option {name} is not applied yet"), Vec::new());
    }
    if p.remember {
        remember(cx, "cutSpecial", obj(to_json(&opts)?), p.options.as_ref())?;
    }
    let clipboard = store(cx, &clip)?;
    Ok(ClipResult { clipboard })
}

/// `edit.pasteSpecial` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PasteSpecialParams {
    /// Context; `auto` follows the focused panel.
    #[serde(default)]
    context: EditContext,
    /// Where to paste (as `edit.paste`).
    #[serde(default)]
    destination: Option<Destination>,
    /// `TimelineEditOptions` or `MotionPointPasteOptions` (01 §12.4), by clipboard content. Omitted timeline fields:
    /// those stored for paste special, else 01 §6.3's defaults (overwrite existing drawings and update colours on;
    /// ruling E-19, SI-201).
    #[serde(default)]
    options: Option<Map<String, Value>>,
    /// Paste special again: the last options of this session.
    #[serde(default)]
    use_last: bool,
    /// Remember the options.
    #[serde(default = "yes")]
    remember: bool,
}

#[command(
    id = "edit.pasteSpecial",
    precheck = precheck_paste_special,
    kind = action,
    label = "Paste Special",
    scopes = [edit],
    undo = "Paste Special",
    needs_project,
    example(title = "Insert copied cells at frame 1 of a column", params = r#"{"context": "xsheet", "destination": {"elementId": "scene:#1/element:\"Bob\"", "frame": 1}, "options": {"createDeleteExposure": true}}"#),
    gui = "Edit menu (M4)",
)]
pub(crate) fn edit_paste_special(cx: &mut Cx, p: PasteSpecialParams) -> Result<PasteResult, CommandError> {
    let context = clip_context(cx, p.context);
    let clip = clipboard(cx)?;
    let dest = p.destination.unwrap_or_default();
    let motion = clip.kind == ClipboardKind::MotionPoint;
    let operation = if motion { "pasteSpecialMotionPoint" } else { "pasteSpecial" };
    if p.use_last && !cx.session().edit_options.contains_key(operation) {
        return Err(CommandError::with_details(
            "edit.noPreviousPasteSpecial",
            "paste special again needs a paste special earlier in the session",
            json!({}),
        ));
    }
    let given = if p.use_last { None } else { p.options.as_ref() };
    let (special, remembered) = if motion {
        let o: MotionPointPasteOptions = merged(cx, operation, given)?;
        (Special::MotionPoint(o), obj(to_json(&o)?))
    } else {
        let o: TimelineEditOptions = merged(cx, operation, given)?;
        (Special::Timeline(o), obj(to_json(&o)?))
    };
    let out = paste(cx, context, &clip, &dest, special)?;
    if p.remember || p.use_last {
        remember(cx, operation, remembered, given)?;
    }
    Ok(out)
}

/// `edit.pasteAsNewElement` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PasteNewParams {
    /// Scene (default current).
    #[serde(default)]
    scene_id: Option<String>,
    /// First frame (default current).
    #[serde(default)]
    #[schemars(range(min = 1, max = 100_000))]
    frame: Option<u32>,
}

/// `{elementId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NewElementResult {
    /// The new element.
    element_id: String,
}

#[command(
    id = "edit.pasteAsNewElement",
    precheck = precheck_paste_as_new_element,
    kind = action,
    label = "Paste as New Element",
    scopes = [edit],
    undo = "Paste as New Element",
    needs_project,
    example(title = "A new element from the copied cells, starting at frame 1", params = r#"{"frame": 1}"#),
    gui = "Edit menu (M4)",
)]
pub(crate) fn edit_paste_as_new_element(cx: &mut Cx, p: PasteNewParams) -> Result<NewElementResult, CommandError> {
    let clip = clipboard(cx)?;
    let doc = cx.document()?.clone();
    let scene = current_scene(cx, p.scene_id.as_deref())?;
    let frame = p.frame.unwrap_or(cx.app().frame).max(1);
    cx.set_targets(json!({ "destination": { "sceneId": scene.as_str(), "frame": frame } }));
    let items = clip.items.clone().unwrap_or_default();
    let sc = doc.scene(&scene).ok_or_else(|| internal("scene"))?;
    let taken: BTreeSet<String> =
        sc.elements().ids().iter().filter_map(|e| doc.element(e)).map(|e| e.name().clone()).collect();
    let bank = cx.new_id(ObjectType::DrawingBank)?;
    let mut changes: Vec<(EntryKey, Vec<PatchOp>)> = Vec::new();
    let mut names = BTreeSet::new();
    let mut drawings: Vec<Value> = Vec::new();
    let (element_type, base_name, frames): (ElementType, String, Vec<Option<String>>) = match clip.kind {
        ClipboardKind::Cells => {
            let source = items
                .iter()
                .find_map(|it| it.get("elementId").and_then(Value::as_str))
                .and_then(|e| Id::parse(e).ok())
                .and_then(|e| doc.element(&e));
            let ty = source.map_or(ElementType::Drawing, |e| *e.element_type());
            let name = source.map_or_else(|| "Element".to_owned(), |e| e.name().clone());
            let width = items
                .iter()
                .filter_map(|it| it.get("frameOffset").and_then(Value::as_u64))
                .max()
                .map_or(0, |m| m as usize + 1);
            let mut placed: Vec<Option<String>> = vec![None; width];
            let mut mapped: BTreeMap<String, String> = BTreeMap::new();
            for it in &items {
                let offset = it.get("frameOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
                let Some(d) = it.get("drawingRef").and_then(Value::as_str) else { continue };
                let id = match mapped.get(d) {
                    Some(id) => id.clone(),
                    None => {
                        let mut v = doc.entry_raw_json(&EntryKey::Drawing(Id::parse(d)?)).map_err(|_| {
                            not_allowed(clip.kind, EditContext::Xsheet, "a copied drawing is not in this project")
                        })?;
                        let id = cx.new_id(ObjectType::Drawing)?;
                        let name = unique(v.get("name").and_then(Value::as_str).unwrap_or("1"), &names);
                        names.insert(name.clone());
                        v["id"] = json!(id.as_str());
                        v["rev"] = json!(0);
                        v["name"] = json!(name);
                        cx.keep_verbatim([id.clone()]);
                        drawings.push(v);
                        mapped.insert(d.to_owned(), id.as_str().to_owned());
                        id.as_str().to_owned()
                    }
                };
                if let Some(slot) = placed.get_mut(offset) {
                    *slot = Some(id);
                }
            }
            (ty, name, placed)
        }
        ClipboardKind::DrawingObjects => {
            let id = cx.new_id(ObjectType::Drawing)?;
            let mut d = to_json(&Drawing::empty(id.clone(), "1".to_owned(), Timestamp::now()))?;
            let mut nodes: Vec<Value> = Vec::new();
            let mut strokes: Vec<Value> = Vec::new();
            for item in items {
                let mut v = Value::Object(item);
                regenerate(cx, &mut v, &[ObjectType::DrawingNode, ObjectType::Stroke], &mut Vec::new())?;
                if v.get("type").and_then(Value::as_str) == Some("stroke") {
                    strokes.push(v);
                } else {
                    nodes.push(v);
                }
            }
            if !strokes.is_empty() {
                let hint = if strokes.iter().all(|s| s.get("kind").and_then(Value::as_str) == Some("pencil")) {
                    LayerHint::Pencil
                } else {
                    LayerHint::Brush
                };
                let mut layer = to_json(&DrawingNode::layer(cx.new_id(ObjectType::DrawingNode)?, hint))?;
                layer["strokes"] = Value::Array(strokes);
                nodes.insert(0, layer);
            }
            d["nodes"] = Value::Array(nodes);
            drawings.push(d);
            (ElementType::Drawing, "Drawing".to_owned(), vec![Some(id.as_str().to_owned())])
        }
        other => {
            return Err(not_allowed(other, EditContext::Xsheet, "a new element is made from cells or drawing objects"));
        }
    };
    let element = cx.new_id(ObjectType::Element)?;
    let mut el = to_json(&Element::new(ElementInit {
        id: element.clone(),
        element_type,
        name: unique(&base_name, &taken),
        created_at: Timestamp::now(),
        drawing_bank_id: Some(bank.clone()),
        bar: (frame, u32::try_from(frames.len()).unwrap_or(1).max(1)),
        slot: None,
    }))?;
    let mut exposure: Vec<Option<String>> = vec![None; (frame as usize).saturating_sub(1)];
    exposure.extend(frames);
    el["exposure"] = runs_of(&exposure);
    let stubs: Vec<Value> = drawings.iter().map(|d| json!({ "id": d["id"], "type": "drawing" })).collect();
    let bank_json = to_json(&DrawingBank::new(bank.clone(), Vec::new()))?;
    let mut bank_json = bank_json;
    bank_json["drawings"] = Value::Array(stubs);
    changes.push((
        EntryKey::Project,
        vec![op("add", "/drawingBanks/-", Some(json!({ "id": bank.as_str(), "type": "drawingBank" })))],
    ));
    changes.push((EntryKey::Bank(bank.clone()), vec![op("add", "", Some(bank_json))]));
    for d in drawings {
        let id = Id::parse(d["id"].as_str().unwrap_or_default())?;
        changes.push((EntryKey::Drawing(id), vec![op("add", "", Some(d))]));
    }
    changes.push((EntryKey::Element(element.clone()), vec![op("add", "", Some(el))]));
    changes.push((
        EntryKey::Scene(scene),
        vec![
            op("add", "/elements/-", Some(json!({ "id": element.as_str(), "type": "element" }))),
            op("add", "/tree/-", Some(json!({ "id": element.as_str(), "children": [] }))),
            op("add", "/columnOrder/-", Some(json!(element.as_str()))),
        ],
    ));
    cx.patch_entries(changes)?;
    Ok(NewElementResult { element_id: element.as_str().to_owned() })
}

// ----- bridges for the 04 cell clipboard commands (M3 C3.1) -----------------------------------------------------------

/// Copies (or cuts, with the elements' descendants as `edit.cut` does) whole elements to the clipboard in the
/// Timeline context: `cell.clipboard.set {wholeElements: true}` (04 §13.16).
/// The refusals of cutting whole elements ([`copy_elements`] with `cut`), read-only (`cell.clipboard.set` precheck).
///
/// # Errors
/// `element.locked`, `anim.lastCamera`.
pub(crate) fn element_cut_refusal(doc: &Document, ids: &[String]) -> Result<(), CommandError> {
    deletion_refusal(doc, &Picked::Elements(ids.to_vec()), true, false)
}

/// An elements clipboard's copied elements that name an element of the project are still in it (the refusal of the
/// elements branch of [`paste`]), read once per clipboard and document revision (`memo`).
fn copied_elements_present(cx: &Cx, context: EditContext) -> Result<(), CommandError> {
    let Some(clip) = cx.session().clipboard.as_ref() else { return Ok(()) };
    let (project, rev) = crate::memo::document_version(cx);
    crate::memo::memo(&format!("copied-elements:{project}:{}", context.as_str()), clip, rev, || {
        for it in clip.get("items").and_then(Value::as_array).into_iter().flatten() {
            if let Some(r) = it.get("elementId").and_then(Value::as_str)
                && cx.resolve_as(r, ObjectType::Element).is_err()
            {
                return Err(not_allowed(ClipboardKind::Elements, context, "a copied element is not in this project"));
            }
        }
        Ok(())
    })
}

/// The elements-clipboard refusals of `cell.clipboard.apply` (its elements branch pastes into the Timeline).
pub(crate) fn precheck_paste_elements(cx: &Cx) -> Result<(), CommandError> {
    copied_elements_present(cx, EditContext::Timeline)
}

pub(crate) fn copy_elements(cx: &mut Cx, ids: &[String], cut: bool) -> Result<ClipboardSummary, CommandError> {
    let picked = Picked::Elements(ids.to_vec());
    let clip = copy_content(cx, EditContext::Timeline, &picked, None)?;
    if cut {
        delete(cx, &picked, false, true)?;
    }
    store(cx, &clip)
}

/// Puts copied cells on the clipboard: `(element, frame offset, drawing)` per cell (`cell.clipboard.set`).
pub(crate) fn store_cells(
    cx: &mut Cx,
    cells: &[(Id, usize, Option<Id>)],
    notes: &[(Id, usize, String)],
    source: EditContext,
    options: Option<Map<String, Value>>,
) -> Result<ClipboardSummary, CommandError> {
    let doc = cx.document()?.clone();
    let mut payload = super::transfer::ArtPayload::of(&doc);
    for (_, _, d) in cells {
        if let Some(d) = d {
            payload.capture_drawing(cx, &doc, d)?;
        }
    }
    for (e, k, t) in notes {
        payload.notes.entry(e.as_str().to_owned()).or_default().insert(k.to_string(), t.clone());
    }
    for (e, _, _) in cells {
        if let Some(x) = doc.element(e) {
            payload.element_types.insert(e.as_str().to_owned(), x.element_type().as_str().to_owned());
        }
    }
    let items: Vec<Map<String, Value>> = cells
        .iter()
        .map(|(e, k, d)| {
            obj(json!({ "elementId": e.as_str(), "frameOffset": k, "drawingRef": d.as_ref().map(Id::as_str) }))
        })
        .collect();
    let clip = Clipboard {
        kind: ClipboardKind::Cells,
        source_context: Some(source.as_str().to_owned()),
        source_project_id: Some(doc.project().id().as_str().to_owned()),
        item_count: u32::try_from(items.len()).unwrap_or(u32::MAX),
        items: Some(items),
        options,
        payload: Some(payload),
    };
    store(cx, &clip)
}

/// Whether clipboard content was copied in the open project: the payload's provenance, else the clipboard's
/// `sourceProjectId`, else (content placed without either) yes.
fn copied_here(clip: &Clipboard, doc: &Document) -> bool {
    match (&clip.payload, &clip.source_project_id) {
        (Some(p), _) => p.same_project(doc),
        (None, Some(id)) => id == doc.project().id().as_str(),
        (None, None) => true,
    }
}

/// The payload of clipboard content that carries none: empty, with the clipboard's provenance (so live objects are
/// used only for a copy made in this project).
fn fallback_payload(clip: &Clipboard, doc: &Document) -> super::transfer::ArtPayload {
    let mut p = super::transfer::ArtPayload::of(doc);
    if let Some(id) = &clip.source_project_id {
        p.project_id.clone_from(id);
    }
    p
}

/// What a cell paste reads from the clipboard.
pub(crate) enum CellClip {
    /// Copied cells: `(element, frame offset, drawing)`, with their artwork.
    Cells(Vec<(Id, usize, Option<Id>)>, super::transfer::ArtPayload),
    /// Whole elements (pasted as new elements).
    Elements,
}

/// The clipboard as cells or whole elements (`cell.clipboard.apply`); anything else is `cell.typeMismatch`, nothing
/// is `cell.clipboardEmpty`.
pub(crate) fn clipboard_cells(cx: &Cx) -> Result<CellClip, CommandError> {
    let clip = clipboard(cx).map_err(|_| {
        CommandError::with_details("cell.clipboardEmpty", "the clipboard holds nothing to paste", json!({}))
    })?;
    match clip.kind {
        ClipboardKind::Elements => Ok(CellClip::Elements),
        ClipboardKind::Cells => {
            let mut out = Vec::new();
            for item in clip.items.clone().unwrap_or_default() {
                let e = item.get("elementId").and_then(Value::as_str).and_then(|s| Id::parse(s).ok());
                let k = item.get("frameOffset").and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
                let d = item.get("drawingRef").and_then(Value::as_str).and_then(|s| Id::parse(s).ok());
                if let (Some(e), Some(k)) = (e, k) {
                    out.push((e, k, d));
                }
            }
            if out.is_empty() {
                return Err(CommandError::with_details(
                    "cell.clipboardEmpty",
                    "the clipboard holds no cells",
                    json!({}),
                ));
            }
            let payload = match clip.payload.clone() {
                Some(p) => p,
                None => fallback_payload(&clip, cx.document()?),
            };
            Ok(CellClip::Cells(out, payload))
        }
        other => Err(CommandError::with_details(
            "cell.typeMismatch",
            format!("the clipboard holds {}, not cells or elements", other.as_str()),
            json!({ "kind": other.as_str() }),
        )),
    }
}

/// Pastes the whole elements on the clipboard into a scene as new elements (`cell.clipboard.apply` with elements on
/// the clipboard); returns the created element IDs.
pub(crate) fn paste_elements(cx: &mut Cx, scene: &Id) -> Result<Vec<String>, CommandError> {
    let clip = clipboard(cx)?;
    let dest = Destination { scene: Some(scene.as_str().to_owned()), ..Destination::default() };
    let r = paste(cx, EditContext::Timeline, &clip, &dest, Special::None)?;
    Ok(r.created_ids)
}

/// The JSON pointer of node `id` in a scene tree (`at` the pointer of `nodes`), if it is there.
fn tree_pointer(nodes: &[tt_model::entities::scene::TreeNode], id: &Id, at: &str) -> Option<String> {
    nodes.iter().enumerate().find_map(|(i, n)| {
        let here = format!("{at}/{i}");
        if &n.id == id { Some(here) } else { tree_pointer(&n.children, id, &format!("{here}/children")) }
    })
}

/// The fixes of the references an element's JSON holds to deleted elements (`element.delete`; SI-022), last
/// pointer first.
pub(crate) fn element_reference_fixes(v: &Value, ids: &BTreeSet<String>) -> Vec<PatchOp> {
    let mut fixes = Vec::new();
    reference_fixes(v, ids, "", None, &mut fixes);
    fixes.sort_by_key(|o| std::cmp::Reverse(pointer_key(&o.path)));
    fixes
}

// ----- prechecks (ruling O-23; reviews/M4-design-availability.md) -------------------------------------------------

/// What a cut, a copy or a delete does with what it picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Copy,
    /// Cut and cut special: the picked nodes go with their descendants.
    Cut,
    Delete,
}

/// `edit.copy`, `edit.cut`, `edit.cutSpecial`, `edit.delete` (ruling O-24): exactly what the handler checks before its
/// work: [`pick`] (the selection of the context, or `objectIds`; the kinds a context edits; cells with exposure), then
/// for a cut or a delete [`deletion_refusal`] (locked drawings and elements, the last camera). On the selection the
/// result is computed once per selection list and document revision (`memo`); an empty selection is one lookup.
fn precheck_use(cx: &Cx, v: &Value, how: Use, points: bool) -> Result<(), CommandError> {
    let context = v.get("context").cloned().map_or(Ok(EditContext::Auto), serde_json::from_value).unwrap_or_default();
    let context = if points { clip_context(cx, context) } else { resolve_edit_context(cx, context) };
    // Delete takes a sound column's cells, as its handler does (prechecks = handlers).
    let sound = how == Use::Delete;
    let check = |ids: Option<Vec<String>>| -> Result<(), CommandError> {
        let picked = pick_with(cx, context, ids, sound)?;
        match how {
            Use::Copy => Ok(()),
            Use::Cut => deletion_refusal(cx.document()?, &picked, true, false),
            Use::Delete => deletion_refusal(cx.document()?, &picked, false, false),
        }
    };
    if let Some(given) = v.get("objectIds").filter(|x| !x.is_null()) {
        let Ok(ids) = serde_json::from_value::<Vec<String>>(given.clone()) else { return Ok(()) };
        return check(Some(ids));
    }
    let Some(list) = cx.app().selection_shared(context.as_str()).filter(|l| !l.is_empty()) else {
        return Err(nothing_selected(context));
    };
    // What the selection picks is computed once for cut, copy and delete; each adds its own deletion refusals (one
    // walk per request of an availability pass).
    let (project, rev) = crate::memo::document_version(cx);
    let ctx = context.as_str();
    let picked = crate::memo::memo(&format!("picked:{ctx}:{sound}:{project}"), list, rev, || {
        pick_with(cx, context, None, sound).map(std::sync::Arc::new)
    })?;
    match how {
        Use::Copy => Ok(()),
        Use::Cut | Use::Delete => crate::memo::memo(&format!("pick:{ctx}:{how:?}:{project}"), list, rev, || {
            deletion_refusal(cx.document()?, &picked, how == Use::Cut, false)
        }),
    }
}

pub(crate) fn precheck_copy(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    precheck_use(cx, v, Use::Copy, true)
}

pub(crate) fn precheck_cut(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    precheck_use(cx, v, Use::Cut, true)
}

/// `edit.cutSpecial`: as `edit.cut`, on the selected nodes (Cut Special chooses their channels, 05 §15), never on a
/// selected motion point.
pub(crate) fn precheck_cut_special(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let context = v.get("context").cloned().map_or(Ok(EditContext::Auto), serde_json::from_value).unwrap_or_default();
    agent_cut_special_in_staging(cx, resolve_edit_context(cx, context))?;
    precheck_use(cx, v, Use::Cut, false)
}

/// Rulings F-88 and F-100 (the interim until the user rules SI-244): an agent's Cut Special in the staging context is
/// refused, naming `anim.channel.cut`. A's row cuts cells with the Timeline's edit options and the staging context has
/// none; 05 §15's Cut special chooses channels, never removes nodes. For the user's origin nothing changes: the Edit
/// menu's item takes its enabled state from this precheck, and the window never sends `edit.cutSpecial` there (it
/// opens "Cut Channel Keys" and sends `anim.channel.cut`). The precheck and the handler both call this (D-35 per origin).
fn agent_cut_special_in_staging(cx: &Cx, context: EditContext) -> Result<(), CommandError> {
    if context == EditContext::Staging && matches!(cx.origin(), crate::types::Origin::Agent { .. }) {
        return Err(CommandError::with_details(
            codes::COMMAND_DISABLED,
            "Cut Special in the staging context chooses channels: use anim.channel.cut with the nodes and channels",
            json!({ "context": "staging", "reason": "useChannelCut", "command": "anim.channel.cut" }),
        )
        .hint("anim.channel.cut {nodeIds, channels} copies then removes the chosen channels' keys (05 §15; SI-244)"));
    }
    Ok(())
}

pub(crate) fn precheck_delete(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    precheck_use(cx, v, Use::Delete, true)
}

/// The clipboard's kind, read without decoding its items.
fn clipboard_kind(cx: &Cx) -> Option<ClipboardKind> {
    cx.session().clipboard.as_ref().and_then(|c| c.get("kind")).and_then(|k| serde_json::from_value(k.clone()).ok())
}

fn clipboard_empty() -> CommandError {
    CommandError::with_details("edit.clipboardEmpty", "the clipboard is empty", json!({}))
}

/// The refusals [`paste`] gives before it reads the copied items (ruling O-24), read-only and constant cost: the
/// clipboard holds something; its kind against the context and the destination; the current drawing, scene, element
/// or function it falls back to; a locked target drawing; a target column without exposure cells; an empty target
/// selection for a motion point or element properties; an image (not implemented). What depends on the copied items
/// themselves (a copied element or drawing no longer in the project, too few columns to the right of the target, a
/// column type mismatch, a function without keys) is the handler's.
fn paste_refusal(cx: &Cx, context: EditContext, v: &Value) -> Result<(), CommandError> {
    if cx.session().clipboard.is_none() {
        return Err(clipboard_empty());
    }
    let Some(kind) = clipboard_kind(cx) else { return Ok(()) };
    let dest = v.get("destination");
    let given = |k: &str| dest.and_then(|d| d.get(k)).and_then(Value::as_str);
    let targets_empty = |selection: EditContext| match dest.and_then(|d| d.get("objectIds")).and_then(Value::as_array) {
        Some(ids) => ids.is_empty(),
        None => cx.app().selection_list(selection.as_str()).is_empty(),
    };
    match kind {
        ClipboardKind::DrawingObjects => {
            if context != EditContext::Drawing && given("drawingId").is_none() {
                return Err(not_allowed(kind, context, "drawing objects paste into a drawing"));
            }
            let drawing = match given("drawingId") {
                Some(d) => cx.resolve_as(d, ObjectType::Drawing)?,
                None => cx
                    .resolve_as("@current", ObjectType::Drawing)
                    .map_err(|_| not_allowed(kind, context, "there is no current drawing"))?,
            };
            check_drawing_unlocked(cx.document()?, &drawing)
        }
        ClipboardKind::Elements => {
            if !matches!(context, EditContext::Staging | EditContext::Timeline) && given("sceneId").is_none() {
                return Err(not_allowed(kind, context, "elements paste into the Timeline or the camera view"));
            }
            current_scene(cx, given("sceneId"))?;
            copied_elements_present(cx, context)
        }
        ClipboardKind::Cells => {
            if !matches!(context, EditContext::Xsheet | EditContext::Timeline) && given("elementId").is_none() {
                return Err(not_allowed(kind, context, "cells paste into the Exposure Sheet or the Timeline"));
            }
            let target = match given("elementId") {
                Some(e) => cx.resolve_as(e, ObjectType::Element)?,
                None => cx
                    .resolve_as("@current", ObjectType::Element)
                    .map_err(|_| not_allowed(kind, context, "there is no current element"))?,
            };
            let doc = cx.document()?;
            match doc.element(&Id::parse(&target)?) {
                Some(tel) if !tel.element_type().has_exposure() => Err(CommandError::with_details(
                    "edit.wrongElementType",
                    format!("element `{}` has no exposure cells", tel.name()),
                    json!({ "elementId": target }),
                )),
                _ => Ok(()),
            }
        }
        ClipboardKind::Keyframes | ClipboardKind::FunctionPoints => {
            if context != EditContext::FunctionEditor && given("functionId").is_none() {
                return Err(not_allowed(kind, context, "keys paste into a function"));
            }
            match given("functionId") {
                Some(f) => cx.resolve_as(f, ObjectType::Channel).map(|_| ()),
                None => {
                    let doc = cx.document()?;
                    if cx.app().element.as_ref().and_then(|e| doc.element(e)).is_none() {
                        Err(not_allowed(kind, context, "there is no current element"))
                    } else {
                        Ok(())
                    }
                }
            }
        }
        ClipboardKind::MotionPoint if targets_empty(EditContext::FunctionEditor) => {
            Err(not_allowed(kind, context, "select motion points to paste onto"))
        }
        ClipboardKind::Templates if context != EditContext::Library && given("catalogId").is_none() => {
            Err(not_allowed(kind, context, "templates paste into a library catalog"))
        }
        ClipboardKind::ElementProperties if targets_empty(EditContext::Staging) => {
            Err(not_allowed(kind, context, "select elements to paste properties onto"))
        }
        ClipboardKind::Image => Err(CommandError::not_implemented("edit.paste (image import, 09)", "M10")),
        ClipboardKind::MotionPoint | ClipboardKind::Templates | ClipboardKind::ElementProperties => Ok(()),
    }
}

fn paste_context(cx: &Cx, v: &Value) -> EditContext {
    let context = v.get("context").cloned().map_or(Ok(EditContext::Auto), serde_json::from_value).unwrap_or_default();
    clip_context(cx, context)
}

/// The context the clipboard commands and Delete act in (05 §15: "with a motion point selected, the generic clipboard
/// commands act on the point"; line 458; M6 C6.2b, design note 10 §7, ruling F-99 item 5): with no context named, the
/// staging context with a motion point selected is the point's (`functionEditor`), whatever the scene tool (leaving the
/// Motion tool clears the point selection, `anim.tool.set`); otherwise the focused context. Select All and Cut Special
/// keep the focused one (Cut Special chooses the selected nodes' channels).
pub(crate) fn clip_context(cx: &Cx, c: EditContext) -> EditContext {
    let resolved = resolve_edit_context(cx, c);
    let point_selected = || {
        selection_in(cx, EditContext::FunctionEditor).iter().any(|r| cx.resolve_as(r, ObjectType::MotionPoint).is_ok())
    };
    if c == EditContext::Auto && resolved == EditContext::Staging && point_selected() {
        EditContext::FunctionEditor
    } else {
        resolved
    }
}

/// `edit.paste`: [`paste_refusal`].
pub(crate) fn precheck_paste(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    paste_refusal(cx, paste_context(cx, v), v)
}

/// `edit.pasteSpecial`: the clipboard holds something; `useLast` needs an earlier paste special; then
/// [`paste_refusal`].
pub(crate) fn precheck_paste_special(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    if cx.session().clipboard.is_none() {
        return Err(clipboard_empty());
    }
    if v.get("useLast").and_then(Value::as_bool) == Some(true) {
        let motion = clipboard_kind(cx) == Some(ClipboardKind::MotionPoint);
        let operation = if motion { "pasteSpecialMotionPoint" } else { "pasteSpecial" };
        if !cx.session().edit_options.contains_key(operation) {
            return Err(CommandError::with_details(
                "edit.noPreviousPasteSpecial",
                "paste special again needs a paste special earlier in the session",
                json!({}),
            ));
        }
    }
    paste_refusal(cx, paste_context(cx, v), v)
}

/// `edit.pasteAsNewElement`: something on the clipboard, a scene, cells or drawing objects, and copied drawings that
/// are in this project (lookups by id; nothing proportional to the document).
pub(crate) fn precheck_paste_as_new_element(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Some(clip) = cx.session().clipboard.as_ref() else { return Err(clipboard_empty()) };
    current_scene(cx, v.get("sceneId").and_then(Value::as_str))?;
    match clipboard_kind(cx) {
        Some(ClipboardKind::Cells) => {
            // Whether every copied drawing is still in the project: read once per clipboard and document revision.
            let (project, rev) = crate::memo::document_version(cx);
            crate::memo::memo(&format!("paste-new-cells:{project}"), clip, rev, || {
                let doc = cx.document()?;
                for it in clip.get("items").and_then(Value::as_array).into_iter().flatten() {
                    let Some(d) = it.get("drawingRef").and_then(Value::as_str) else { continue };
                    let present =
                        Id::parse(d).ok().is_some_and(|id| doc.entry_raw_json(&EntryKey::Drawing(id)).is_ok());
                    if !present {
                        return Err(not_allowed(
                            ClipboardKind::Cells,
                            EditContext::Xsheet,
                            "a copied drawing is not in this project",
                        ));
                    }
                }
                Ok(())
            })
        }
        Some(ClipboardKind::DrawingObjects) => Ok(()),
        Some(other) => {
            Err(not_allowed(other, EditContext::Xsheet, "a new element is made from cells or drawing objects"))
        }
        None => Ok(()),
    }
}

/// `cell.clipboard.apply`: the clipboard holds cells or whole elements (the refusals of `clipboard_cells`).
pub(crate) fn precheck_cell_clipboard_apply(cx: &Cx, _v: &Value) -> Result<(), CommandError> {
    let empty = || CommandError::with_details("cell.clipboardEmpty", "the clipboard holds nothing to paste", json!({}));
    let Some(clip) = cx.session().clipboard.as_ref() else { return Err(empty()) };
    // What the clipboard holds for a cell paste: read once per clipboard (and document revision) (`memo`).
    match clipboard_kind(cx) {
        Some(ClipboardKind::Elements) => Ok(()),
        Some(ClipboardKind::Cells) => crate::memo::memo("cell-paste-usable", clip, 0, || {
            let usable = clip.get("items").and_then(Value::as_array).is_some_and(|items| {
                items.iter().any(|it| {
                    it.get("elementId").and_then(Value::as_str).is_some_and(|s| Id::parse(s).is_ok())
                        && it.get("frameOffset").and_then(Value::as_u64).is_some()
                })
            });
            if usable { Ok(()) } else { Err(empty()) }
        }),
        _ => {
            let (project, rev) = crate::memo::document_version(cx);
            crate::memo::memo(&format!("cell-paste-cells:{project}"), clip, rev, || clipboard_cells(cx).map(|_| ()))
        }
    }
}
