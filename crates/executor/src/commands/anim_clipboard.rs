//! The motion-point and channel clipboard (05 §15; M6 C6.2a, design note 8): `anim.point.copy` / `.paste` (paste, paste
//! special, paste special again) and `anim.channel.copy` / `.cut` / `.paste` (cut special; the Timeline's paste of
//! channel keys). The generic commands share these: `edit.copy` of a motion point builds its clipboard with
//! [`point_item`], and `edit.paste` / `edit.pasteSpecial` of a motion point run [`paste_point`]; the remembered choice
//! is the one store of `edit.pasteSpecial` (`pasteSpecialMotionPoint`, the `edit.pasteSpecial.motionPoint` preference).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::node::NodeData;
use tt_model::document::{Document, EntryKey, Target};
use tt_model::entities::element::{ApplyPivotTo, PivotSet};
use tt_model::{Id, ObjectType};
use tt_registry::{CommandError, codes, command};

use super::anim_common::{
    ChannelEdit, also_changed, channel_names, data_of, emit_changed, frame_invalid, frame_of, key_frame, node, node_id,
    nodes, not_found, unsupported,
};
use super::anim_path::{path_result, put_motion_key, remove_point};
use super::edit::{Clipboard, ClipboardKind, store_clipboard};
use super::edit_ops::MotionPointPasteOptions;
use super::timing::{Budget, Changes, as_u32, err, internal, to_json};
use crate::cx::Cx;

// ----- the properties of a motion point paste ------------------------------------------------------------------------

/// A property of a motion point paste (05 §15's table, spec A line 588).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Property {
    /// Position X.
    X,
    /// Position Y.
    Y,
    /// Position Z.
    Z,
    /// TCB tension.
    Tension,
    /// TCB continuity.
    Continuity,
    /// TCB bias.
    Bias,
    /// The rotation at the keyframe.
    Rotation,
    /// The pivot, where it applies to rotation.
    RotationPivot,
    /// The horizontal scale at the keyframe.
    ScaleX,
    /// The vertical scale at the keyframe.
    ScaleY,
    /// The pivot, where it applies to scaling.
    ScalePivot,
}

/// Every property, in the table's order.
pub(crate) const ALL: [Property; 11] = [
    Property::X,
    Property::Y,
    Property::Z,
    Property::Tension,
    Property::Continuity,
    Property::Bias,
    Property::Rotation,
    Property::RotationPivot,
    Property::ScaleX,
    Property::ScaleY,
    Property::ScalePivot,
];

impl Property {
    /// Its name in parameters and results.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
            Self::Tension => "tension",
            Self::Continuity => "continuity",
            Self::Bias => "bias",
            Self::Rotation => "rotation",
            Self::RotationPivot => "rotationPivot",
            Self::ScaleX => "scaleX",
            Self::ScaleY => "scaleY",
            Self::ScalePivot => "scalePivot",
        }
    }

    /// The copied value names it needs (`values` of the clipboard item), empty for the point's own fields.
    fn values(self) -> &'static [&'static str] {
        match self {
            Self::Rotation => &["rotation"],
            Self::ScaleX => &["scaleX"],
            Self::ScaleY => &["scaleY"],
            Self::RotationPivot | Self::ScalePivot => &["pivotX", "pivotY"],
            _ => &[],
        }
    }

    /// The channels it writes on the target.
    fn channels(self) -> &'static [&'static str] {
        match self {
            Self::Rotation => &["rotation"],
            Self::ScaleX => &["scale.x"],
            Self::ScaleY => &["scale.y"],
            Self::RotationPivot | Self::ScalePivot => &["pivot.x", "pivot.y"],
            _ => &[],
        }
    }
}

/// The copied channel values of a keyframe: the clipboard item's `values` member and its source channel.
const VALUES: [(&str, &str); 5] = [
    ("rotation", "rotation"),
    ("scaleX", "scale.x"),
    ("scaleY", "scale.y"),
    ("pivotX", "pivot.x"),
    ("pivotY", "pivot.y"),
];

/// The names of [`VALUES`], for the clipboard's validation.
pub(crate) const VALUE_NAMES: [&str; 5] = ["rotation", "scaleX", "scaleY", "pivotX", "pivotY"];

/// Whether a copied value is inside its channel's domain (`anim.path.point.set`'s bounds, 05 §2.1), for the
/// clipboard's validation: `None` for a name that is not a copied value, else the domain's text when outside it.
pub(crate) fn copied_value_outside(name: &str, v: f64) -> Option<Option<String>> {
    use super::anim_common::{MAX_DISTANCE, MAX_SCALE, MAX_VALUE, MIN_SCALE};
    let (inside, domain) = match name {
        "rotation" => (v.abs() <= MAX_VALUE, format!("|rotation| ≤ {MAX_VALUE}")),
        "scaleX" | "scaleY" => {
            ((MIN_SCALE..=MAX_SCALE).contains(&v.abs()), format!("{MIN_SCALE} ≤ |{name}| ≤ {MAX_SCALE}"))
        }
        "pivotX" | "pivotY" => (v.abs() <= MAX_DISTANCE, format!("|{name}| ≤ {MAX_DISTANCE}")),
        _ => return None,
    };
    Some((!inside).then_some(domain))
}

/// Why a property was not written on a target (design note 8 §2's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SkipReason {
    /// The copied point is a control point: it has no rotation, scale or pivot values.
    CopiedControlPoint,
    /// The source node kind has no such channel.
    NotCopied,
    /// The target is a control point: its keys need a frame.
    TargetControlPoint,
    /// The target node kind has no such channel.
    TargetChannel,
    /// The target's pivot does not apply to rotation.
    PivotNotForRotation,
    /// The target's pivot does not apply to scaling.
    PivotNotForScaling,
}

impl SkipReason {
    /// Its name in results.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::CopiedControlPoint => "copiedControlPoint",
            Self::NotCopied => "notCopied",
            Self::TargetControlPoint => "targetControlPoint",
            Self::TargetChannel => "targetChannel",
            Self::PivotNotForRotation => "pivotNotForRotation",
            Self::PivotNotForScaling => "pivotNotForScaling",
        }
    }
}

fn incompatible(message: impl Into<String>, details: Value) -> CommandError {
    err("anim.pasteIncompatible", message, details)
}

// ----- the motion point clipboard -------------------------------------------------------------------------------------

/// The element and the stored point of a motion point key.
fn point_parts(doc: &Document, key: &str) -> Result<(Id, Value), CommandError> {
    let l = doc.locate(key).ok_or_else(|| not_found("motion point", key))?;
    let EntryKey::Element(e) = &l.entry else { return Err(not_found("motion point", key)) };
    Ok((e.clone(), doc.object_raw_json(key)?.1))
}

/// The clipboard item of a motion point (05 §15 row 2): the point as stored and, for a keyframe, the source node's
/// rotation, scale and pivot values at its frame (the channels its kind has; a channel without keys gives its default;
/// a value outside its domain is left out).
/// Answers the item and whether the point is a keyframe.
pub(crate) fn point_item(doc: &Document, key: &str) -> Result<(Map<String, Value>, bool), CommandError> {
    let (eid, point) = point_parts(doc, key)?;
    let mut item = Map::new();
    item.insert("channel".into(), json!(tt_model::entities::channel::POSITION));
    item.insert("elementId".into(), json!(eid.as_str()));
    let frame = frame_of(&point);
    item.insert("point".into(), point);
    if let Some(f) = frame {
        let allowed = node(doc, &eid)?.element_type().allowed_channels();
        let data = data_of(doc, &eid, &mut Budget::new("copying a motion point"))?;
        let mut values = Map::new();
        for (name, channel) in VALUES {
            if allowed.contains(&channel) {
                // A value outside its channel's domain (a spline through scale 0 between keys) is not copied.
                let v = tt_anim::num::tidy(super::anim_function::pose_value(
                    node(doc, &eid)?,
                    &data,
                    channel,
                    f64::from(f),
                ));
                if copied_value_outside(name, v) == Some(None) {
                    values.insert(name.into(), json!(v));
                }
            }
        }
        item.insert("values".into(), Value::Object(values));
    }
    Ok((item, frame.is_some()))
}

/// The motion point clipboard of one point.
pub(crate) fn point_clipboard(doc: &Document, key: &str, context: &str) -> Result<(Clipboard, bool), CommandError> {
    let (item, keyframe) = point_item(doc, key)?;
    Ok((
        Clipboard {
            kind: ClipboardKind::MotionPoint,
            source_context: Some(context.to_owned()),
            source_project_id: Some(doc.project().id().as_str().to_owned()),
            item_count: 1,
            items: Some(vec![item]),
            options: None,
            payload: None,
        },
        keyframe,
    ))
}

/// A property skipped on some targets, and why (design note 8 §2's table).
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Skipped {
    /// The property.
    pub(crate) property: Property,
    /// Why.
    pub(crate) reason: SkipReason,
    /// The targets it was skipped on.
    pub(crate) point_ids: Vec<String>,
}

/// What a motion point paste did.
pub(crate) struct PointPaste {
    /// The properties written to at least one target, in the table's order.
    pub(crate) applied: Vec<Property>,
    /// The properties skipped, by reason.
    pub(crate) skipped: Vec<Skipped>,
}

/// The motion point keys of paste targets: a reference that is not a motion point does not fit (`anim.pasteIncompatible`).
pub(crate) fn point_targets(cx: &Cx, given: &[String]) -> Result<Vec<String>, CommandError> {
    let mut out = Vec::new();
    for r in given {
        match cx.resolve(r).map_err(|_| not_found("motion point", r))? {
            Target::Object { ty: ObjectType::MotionPoint, key } => {
                if !out.contains(&key) {
                    out.push(key);
                }
            }
            _ => {
                return Err(incompatible(
                    format!("`{r}` is not a motion point: a copied motion point pastes onto motion points"),
                    json!({ "pointId": r }),
                ));
            }
        }
    }
    Ok(out)
}

/// The copied item of a motion point clipboard (`anim.pasteIncompatible` for another kind).
fn copied_point(clip: &Clipboard) -> Result<Map<String, Value>, CommandError> {
    if clip.kind != ClipboardKind::MotionPoint {
        return Err(incompatible(
            format!("the clipboard holds {}, not a motion point", clip.kind.as_str()),
            json!({ "kind": clip.kind.as_str() }),
        ));
    }
    clip.items
        .as_ref()
        .and_then(|i| i.first())
        .cloned()
        .ok_or_else(|| internal("a motion point clipboard without its point"))
}

/// Why `property` cannot be written from the copied item onto a target, if it cannot.
fn unavailable(
    property: Property,
    copied: &Map<String, Value>,
    target_point: &Value,
    data: &NodeData,
    allowed: &[&str],
) -> Option<SkipReason> {
    if property.values().is_empty() {
        return None;
    }
    let values = copied.get("values").and_then(Value::as_object);
    let Some(values) = values else { return Some(SkipReason::CopiedControlPoint) };
    if property.values().iter().any(|v| !values.get(*v).is_some_and(Value::is_number)) {
        return Some(SkipReason::NotCopied);
    }
    if frame_of(target_point).is_none() {
        return Some(SkipReason::TargetControlPoint);
    }
    if property.channels().iter().any(|c| !allowed.contains(c)) {
        return Some(SkipReason::TargetChannel);
    }
    let (rotation, scaling) = pivot_applies(data);
    match property {
        Property::RotationPivot if !rotation => Some(SkipReason::PivotNotForRotation),
        Property::ScalePivot if !scaling => Some(SkipReason::PivotNotForScaling),
        _ => None,
    }
}

/// Whether a node's pivot applies to rotation and to scaling (05 §2.3, §15's paste-special table): a peg's or a
/// skeleton's one pivot applies to one of them by its *apply pivot to*; an element's two pivots each apply. The paste
/// skips a pivot by this rule, and `motion_points` answers it so the dialog disables a row no target takes (F-87).
pub(crate) fn pivot_applies(data: &NodeData) -> (bool, bool) {
    match data.statics.as_ref().map(|s| (s.pivots, s.apply_pivot_to)) {
        Some((PivotSet::Peg | PivotSet::Skeleton, ApplyPivotTo::Scaling)) => (false, true),
        Some((PivotSet::Peg | PivotSet::Skeleton, ApplyPivotTo::Rotation)) => (true, false),
        _ => (true, true),
    }
}

/// Writes a motion point's own values (`position` members, TCB) and, for a keyframe, the keys of 1-D channels at its
/// frame: the part of `anim.path.point.set` a paste needs (05 §9.4; design note 8 §2).
fn put_values(
    cx: &mut Cx,
    edit: &mut ChannelEdit,
    e: &tt_model::entities::element::Element,
    pid: &str,
    own: &Map<String, Value>,
    keys: &[(&'static str, f64)],
) -> Result<(), CommandError> {
    let mut points = edit.points();
    let Some(q) = points.iter_mut().find(|q| q["id"] == json!(pid)) else { return Err(not_found("motion point", pid)) };
    for (k, v) in own {
        match k.as_str() {
            "x" | "y" | "z" => q["position"][k.as_str()] = v.clone(),
            _ => q[k.as_str()] = v.clone(),
        }
    }
    let frame = frame_of(q);
    if let Some(f) = frame {
        edit.touch(f);
    }
    if !own.is_empty() {
        edit.set_points(cx, points)?;
    }
    if let Some(local) = frame {
        for (channel, v) in keys {
            super::anim_function::put_key(cx, edit, e, channel, local, *v)?;
        }
    }
    Ok(())
}

/// Pastes the chosen properties of the copied motion point onto the target points (keys already resolved,
/// [`point_targets`]): per target the available properties, one channel edit per node, one transaction (design note 8
/// §2).
pub(crate) fn paste_point(
    cx: &mut Cx,
    clip: &Clipboard,
    targets: &[String],
    chosen: &[Property],
) -> Result<PointPaste, CommandError> {
    let copied = copied_point(clip)?;
    let src = copied.get("point").cloned().unwrap_or(Value::Null);
    let values = copied.get("values").cloned().unwrap_or(Value::Null);
    let doc = cx.document()?.clone();
    let mut applied = std::collections::BTreeSet::new();
    let mut skipped: BTreeMap<(Property, SkipReason), Vec<String>> = BTreeMap::new();
    let mut budget = Budget::new("pasting a motion point");
    budget.spend(targets.len())?;
    let mut by_node: BTreeMap<Id, Vec<String>> = BTreeMap::new();
    for key in targets {
        by_node.entry(point_parts(&doc, key)?.0).or_default().push(key.clone());
    }
    let mut changes = Changes::default();
    let mut edits = Vec::new();
    for (eid, keys) in &by_node {
        let e = node(&doc, eid)?;
        let allowed = e.element_type().allowed_channels();
        let data = data_of(&doc, eid, &mut budget)?;
        let mut edit = ChannelEdit::read(&doc, eid)?;
        for key in keys {
            let target_point = doc.object_raw_json(key)?.1;
            let pid = target_point["id"].as_str().unwrap_or_default().to_owned();
            let mut own = Map::new();
            let mut channel_keys: Vec<(&'static str, f64)> = Vec::new();
            for &property in chosen {
                if let Some(reason) = unavailable(property, &copied, &target_point, &data, allowed) {
                    skipped.entry((property, reason)).or_default().push(key.clone());
                    continue;
                }
                let value = |name: &str| values.get(name).and_then(Value::as_f64).unwrap_or(0.0);
                match property {
                    Property::X | Property::Y | Property::Z => {
                        let axis = property.as_str();
                        own.insert(axis.into(), src["position"][axis].clone());
                    }
                    Property::Tension | Property::Continuity | Property::Bias => {
                        own.insert(property.as_str().into(), src[property.as_str()].clone());
                    }
                    _ => {
                        for (name, channel) in property.values().iter().zip(property.channels()) {
                            if !channel_keys.iter().any(|(c, _)| c == channel) {
                                channel_keys.push((channel, value(name)));
                            }
                        }
                    }
                }
                applied.insert(property);
            }
            put_values(cx, &mut edit, e, &pid, &own, &channel_keys)?;
        }
        edit.stage(cx, &mut changes)?;
        edits.push((data, edit));
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    Ok(PointPaste {
        applied: ALL.into_iter().filter(|p| applied.contains(p)).collect(),
        skipped: skipped
            .into_iter()
            .map(|((property, reason), point_ids)| Skipped { property, reason, point_ids })
            .collect(),
    })
}

/// The clipboard as stored (`edit.clipboardEmpty` when empty).
fn clipboard(cx: &Cx) -> Result<Clipboard, CommandError> {
    match &cx.session().clipboard {
        Some(v) => serde_json::from_value(Value::clone(v)).map_err(internal),
        None => Err(err("edit.clipboardEmpty", "the clipboard is empty", json!({}))),
    }
}

// ----- anim.point.copy ---------------------------------------------------------------------------------------------------

/// `anim.point.copy` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PointCopyParams {
    /// The motion point.
    point_id: String,
}

/// `{pointId, isKeyframe}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PointCopyResult {
    point_id: String,
    is_keyframe: bool,
}

fn point_key(cx: &Cx, r: &str) -> Result<String, CommandError> {
    cx.resolve_as(r, ObjectType::MotionPoint).map_err(|_| not_found("motion point", r))
}

/// `anim.point.copy`'s precheck: the handler's resolution.
pub(crate) fn precheck_point_copy(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<PointCopyParams>(v.clone()) else { return Ok(()) };
    point_key(cx, &p.point_id).map(|_| ())
}

#[command(
    id = "anim.point.copy",
    precheck = precheck_point_copy,
    kind = ui,
    label = "Copy motion point",
    scopes = [ui],
    needs_project,
    example(title = "Copy Bob's keyframe at frame 24", params = r#"{"pointId": "scene:\"Intro\"/element:\"Bob\"/channel:\"position\"/key:\"24\""}"#),
    agent_only = "the window copies a selected motion point through Edit › Copy (edit.copy acts on the point, 05 §15; M6 C6.2b); an agent names the point",
)]
pub(crate) fn anim_point_copy(cx: &mut Cx, p: PointCopyParams) -> Result<PointCopyResult, CommandError> {
    let key = point_key(cx, &p.point_id)?;
    let doc = cx.document()?.clone();
    let (clip, is_keyframe) = point_clipboard(&doc, &key, "functionEditor")?;
    store_clipboard(cx, &clip)?;
    Ok(PointCopyResult { point_id: key, is_keyframe })
}

// ----- anim.point.paste --------------------------------------------------------------------------------------------------

/// `anim.point.paste` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PointPasteParams {
    /// The points to paste onto.
    #[schemars(length(max = 100_000))]
    target_point_ids: Vec<String>,
    /// Paste special: only these properties (remembered as the last choice).
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    properties: Option<Vec<Property>>,
    /// Paste special again: the last choice.
    #[serde(default)]
    again: bool,
}

/// `{applied, skipped}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PointPasteResult {
    /// The properties written to at least one target.
    applied: Vec<Property>,
    /// The properties skipped, by reason, with the targets.
    skipped: Vec<Skipped>,
}

/// The session's operation name of a motion point paste special (`edit.pasteSpecial`'s).
const OPERATION: &str = "pasteSpecialMotionPoint";

/// What a paste will do: the clipboard, the targets and the chosen properties (the handler's checks, the precheck's).
fn plan_point_paste(cx: &Cx, p: &PointPasteParams) -> Result<(Clipboard, Vec<String>, Vec<Property>), CommandError> {
    if p.again && p.properties.is_some() {
        return Err(err(
            codes::ARG_INVALID,
            "give the properties (paste special) or again (paste special again), not both",
            json!({ "pointer": "/again" }),
        ));
    }
    let clip = clipboard(cx)?;
    copied_point(&clip)?;
    if p.target_point_ids.is_empty() {
        return Err(err(
            codes::ARG_INVALID,
            "name at least one motion point to paste onto",
            json!({ "pointer": "/targetPointIds" }),
        ));
    }
    let targets = point_targets(cx, &p.target_point_ids)?;
    let chosen = if p.again {
        if !cx.session().edit_options.contains_key(OPERATION) {
            return Err(err(
                "edit.noPreviousPasteSpecial",
                "paste special again needs a paste special earlier in the session",
                json!({}),
            ));
        }
        super::edit_ops::merged::<MotionPointPasteOptions>(cx, OPERATION, None)?.chosen()
    } else {
        match &p.properties {
            Some(list) => ALL.into_iter().filter(|q| list.contains(q)).collect(),
            None => ALL.to_vec(),
        }
    };
    Ok((clip, targets, chosen))
}

/// `anim.point.paste`'s precheck: the handler's checks, without pasting.
pub(crate) fn precheck_point_paste(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<PointPasteParams>(v.clone()) else { return Ok(()) };
    plan_point_paste(cx, &p).map(|_| ())
}

#[command(
    id = "anim.point.paste",
    precheck = precheck_point_paste,
    kind = action,
    label = "Paste motion point",
    scopes = [edit],
    undo = "Paste Motion Point",
    needs_project,
    example(title = "Paste a copied point's X and tension onto Bob's first keyframe", params = r#"{"targetPointIds": ["scene:\"Intro\"/element:\"Bob\"/channel:\"position\"/key:\"1\""], "properties": ["x", "tension"]}"#),
    agent_only = "the window pastes onto a selected motion point through Edit › Paste and Paste Special (edit.paste, edit.pasteSpecial with the motion point options, 05 §15; M6 C6.2b); an agent names the target points",
)]
pub(crate) fn anim_point_paste(cx: &mut Cx, p: PointPasteParams) -> Result<PointPasteResult, CommandError> {
    let (clip, targets, chosen) = plan_point_paste(cx, &p)?;
    cx.set_targets(json!({ "targetPointIds": targets }));
    let out = paste_point(cx, &clip, &targets, &chosen)?;
    if p.properties.is_some() {
        let options = MotionPointPasteOptions::of(&chosen);
        let Value::Object(m) = to_json(&options)? else { return Err(internal("paste options")) };
        super::edit_ops::remember(cx, OPERATION, m, None)?;
    }
    Ok(PointPasteResult { applied: out.applied, skipped: out.skipped })
}

// ----- the channel clipboard ---------------------------------------------------------------------------------------------

/// The channel names of a `channels` parameter on a node (`scale` and `pivot` stand for their axes; the motion path is
/// `position`, its projections are not channels here).
fn checked_channels(doc: &Document, id: &Id, given: &[String]) -> Result<Vec<String>, CommandError> {
    let e = node(doc, id)?;
    let names = channel_names(given);
    if names.is_empty() {
        return Err(err(codes::ARG_INVALID, "name at least one channel", json!({ "pointer": "/channels" })));
    }
    for c in &names {
        if !e.element_type().allowed_channels().contains(&c.as_str()) {
            return Err(unsupported(c, e, "not a channel of this node kind (the motion path is `position`)"));
        }
    }
    Ok(names)
}

/// The local frame range of `from` / `to` scene frames on a node (default: everything).
fn local_range(data: &NodeData, from: Option<i64>, to: Option<i64>) -> Result<(f64, f64), CommandError> {
    if let (Some(a), Some(b)) = (from, to)
        && a > b
    {
        return Err(err(codes::ARG_INVALID, format!("from {a} is after to {b}"), json!({ "pointer": "/from" })));
    }
    let lo = from.map_or(f64::NEG_INFINITY, |f| f as f64 - data.bar.start + 1.0);
    let hi = to.map_or(f64::INFINITY, |f| f as f64 - data.bar.start + 1.0);
    Ok((lo, hi))
}

/// The clipboard items of a node's channels in a local range: 1-D keys as `{channel, elementId, key}`, the motion
/// path's keyframes in the range and the control points between the first and the last of them as `{channel,
/// elementId, point}` (design note 8 §3).
fn channel_items(
    doc: &Document,
    id: &Id,
    names: &[String],
    (lo, hi): (f64, f64),
) -> Result<Vec<Map<String, Value>>, CommandError> {
    let edit = ChannelEdit::read(doc, id)?;
    let inside = |v: &Value| frame_of(v).is_some_and(|f| (lo..=hi).contains(&f64::from(f)));
    let mut items = Vec::new();
    for name in names {
        let item = |what: &str, v: Value| -> Map<String, Value> {
            let mut m = Map::new();
            m.insert("channel".into(), json!(name));
            m.insert("elementId".into(), json!(id.as_str()));
            m.insert(what.into(), v);
            m
        };
        if name == tt_model::entities::channel::POSITION {
            let points = edit.points();
            let keyed: Vec<usize> = (0..points.len()).filter(|i| inside(&points[*i])).collect();
            if let (Some(&a), Some(&b)) = (keyed.first(), keyed.last()) {
                items.extend(points[a..=b].iter().map(|q| item("point", q.clone())));
            }
        } else {
            items.extend(edit.keys(name).into_iter().filter(|k| inside(k)).map(|k| item("key", k)));
        }
    }
    Ok(items)
}

fn nothing_to_copy(channels: &[String]) -> CommandError {
    err(
        "anim.notFound",
        "the chosen channels have no keys in the range: nothing was copied",
        json!({ "what": "keys", "channels": channels }),
    )
    .hint("widen from / to, or choose keyed channels (anim.key.list)")
}

fn keyframes_clipboard(doc: &Document, items: Vec<Map<String, Value>>) -> Clipboard {
    Clipboard {
        kind: ClipboardKind::Keyframes,
        source_context: Some("timeline".into()),
        source_project_id: Some(doc.project().id().as_str().to_owned()),
        item_count: u32::try_from(items.len()).unwrap_or(u32::MAX),
        items: Some(items),
        options: None,
        payload: None,
    }
}

/// `anim.channel.copy` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ChannelCopyParams {
    /// The node.
    node_id: String,
    /// The channels (`scale` and `pivot` stand for both axes).
    #[schemars(length(max = 100_000))]
    channels: Vec<String>,
    /// First scene frame (default: the first key).
    #[serde(default)]
    from: Option<i64>,
    /// Last scene frame (default: the last key).
    #[serde(default)]
    to: Option<i64>,
}

/// `{keyCount}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeyCountResult {
    /// Keys and motion points copied, cut or pasted.
    key_count: u32,
    /// The effect's other functions that changed with it: its keyframes hold every parameter together (06 §2.10).
    #[serde(skip_serializing_if = "Option::is_none")]
    also_changed: Option<Vec<String>>,
}

fn plan_channel_copy(cx: &Cx, p: &ChannelCopyParams) -> Result<Vec<Map<String, Value>>, CommandError> {
    let doc = cx.document()?;
    let id = node_id(cx, &p.node_id)?;
    let names = checked_channels(doc, &id, &p.channels)?;
    let data = data_of(doc, &id, &mut Budget::new("copying channel keys"))?;
    let items = channel_items(doc, &id, &names, local_range(&data, p.from, p.to)?)?;
    if items.is_empty() {
        return Err(nothing_to_copy(&names));
    }
    Ok(items)
}

/// `anim.channel.copy`'s precheck: the handler's checks.
pub(crate) fn precheck_channel_copy(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<ChannelCopyParams>(v.clone()) else { return Ok(()) };
    plan_channel_copy(cx, &p).map(|_| ())
}

#[command(
    id = "anim.channel.copy",
    precheck = precheck_channel_copy,
    kind = ui,
    label = "Copy channel keys",
    scopes = [ui],
    needs_project,
    example(title = "Copy Bob's rotation keys", params = r#"{"nodeId": "scene:\"Intro\"/element:\"Bob\"", "channels": ["rotation"]}"#),
    gui = "the Timeline's copy of channel keys (04 §11; window M6 C6.2b)",
)]
pub(crate) fn anim_channel_copy(cx: &mut Cx, p: ChannelCopyParams) -> Result<KeyCountResult, CommandError> {
    let items = plan_channel_copy(cx, &p)?;
    let doc = cx.document()?.clone();
    let clip = keyframes_clipboard(&doc, items);
    let summary = store_clipboard(cx, &clip)?;
    Ok(KeyCountResult { key_count: summary.item_count, also_changed: None })
}

/// `anim.channel.cut` parameters. On an effect the keyframes the channels are cut from go for every
/// animatable parameter (06 §2.10); `alsoChanged` names those not given.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ChannelCutParams {
    /// The nodes (default: the selected rows, else the current element).
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    node_ids: Option<Vec<String>>,
    /// The channels (`scale` and `pivot` stand for both axes).
    #[schemars(length(max = 100_000))]
    channels: Vec<String>,
    /// First scene frame (default: the first key).
    #[serde(default)]
    from: Option<i64>,
    /// Last scene frame (default: the last key).
    #[serde(default)]
    to: Option<i64>,
}

/// The items of each node a cut takes.
/// The clipboard items of one node.
type NodeItems = (Id, Vec<Map<String, Value>>);

fn plan_channel_cut(cx: &Cx, p: &ChannelCutParams) -> Result<Vec<NodeItems>, CommandError> {
    let doc = cx.document()?;
    let ids = nodes(cx, p.node_ids.as_deref())?;
    let mut budget = Budget::new("cutting channel keys");
    let mut out = Vec::new();
    let mut all = Vec::new();
    for id in ids {
        let names = checked_channels(doc, &id, &p.channels)?;
        let data = data_of(doc, &id, &mut budget)?;
        let items = channel_items(doc, &id, &names, local_range(&data, p.from, p.to)?)?;
        budget.spend(items.len())?;
        all.extend(names);
        out.push((id, items));
    }
    if out.iter().all(|(_, items)| items.is_empty()) {
        all.dedup();
        return Err(nothing_to_copy(&all));
    }
    Ok(out)
}

/// `anim.channel.cut`'s precheck: the handler's checks.
pub(crate) fn precheck_channel_cut(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<ChannelCutParams>(v.clone()) else { return Ok(()) };
    plan_channel_cut(cx, &p).map(|_| ())
}

#[command(
    id = "anim.channel.cut",
    precheck = precheck_channel_cut,
    kind = action,
    label = "Cut Special (channels)",
    scopes = [edit],
    undo = "Cut Special",
    needs_project,
    example(title = "Cut Bob's rotation and scale keys", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "channels": ["rotation", "scale"]}"#),
    gui = "Edit › Cut Special on pegs or elements (the channel dialog, 05 §15; window M6 C6.2b)",
)]
pub(crate) fn anim_channel_cut(cx: &mut Cx, p: ChannelCutParams) -> Result<KeyCountResult, CommandError> {
    let plan = plan_channel_cut(cx, &p)?;
    let doc = cx.document()?.clone();
    let mut budget = Budget::new("cutting channel keys");
    let mut changes = Changes::default();
    let mut warnings = Vec::new();
    let mut edits = Vec::new();
    let mut copied = Vec::new();
    for (id, items) in plan {
        if items.is_empty() {
            continue;
        }
        let data = data_of(&doc, &id, &mut budget)?;
        let mut edit = ChannelEdit::read(&doc, &id)?;
        // Control points first: a keyframe removed before them would convert them at the path's end.
        let mut points: Vec<&Value> = items.iter().filter_map(|i| i.get("point")).collect();
        points.sort_by_key(|q| frame_of(q).is_some());
        let mut node_warnings = Vec::new();
        for q in points {
            let pid = q["id"].as_str().unwrap_or_default();
            if edit.points().iter().any(|o| o["id"] == q["id"]) {
                remove_point(cx, &mut edit, &data, pid, &mut node_warnings, &mut budget)?;
            }
        }
        let mut by_channel: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
        for i in &items {
            if let (Some(c), Some(k)) = (i.get("channel").and_then(Value::as_str), i.get("key")) {
                by_channel.entry(c).or_default().push(k);
            }
        }
        for (c, cut) in by_channel {
            let mut keys = edit.keys(c);
            for k in &cut {
                if let Some(f) = frame_of(k) {
                    edit.touch(f);
                }
            }
            keys.retain(|k| !cut.iter().any(|o| o["id"] == k["id"]));
            edit.set_keys(cx, c, keys)?;
        }
        edit.stage(cx, &mut changes)?;
        warnings.extend(node_warnings.into_iter().map(|w| (id.clone(), w)));
        edits.push((data, edit));
        copied.extend(items);
    }
    let clip = keyframes_clipboard(&doc, copied);
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    for (id, w) in warnings {
        cx.warn("anim.pathEndConverted", w, vec![id.as_str().to_owned()]);
    }
    let summary = store_clipboard(cx, &clip)?;
    Ok(KeyCountResult { key_count: summary.item_count, also_changed: also_changed(edits.iter().map(|(_, e)| e)) })
}

/// `anim.channel.paste`'s mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PasteMode {
    /// A pasted key replaces a key at its frame; other keys stay.
    #[default]
    Merge,
    /// The target's keys over the pasted span are removed first.
    Replace,
}

/// `anim.channel.paste` parameters. On an effect the pasted keys are keyframes of every animatable
/// parameter (06 §2.10): the others get a key at each new frame with the value they have there; `alsoChanged` names
/// them.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ChannelPasteParams {
    /// The nodes to paste onto.
    #[schemars(length(max = 100_000))]
    node_ids: Vec<String>,
    /// The scene frame the earliest copied key lands on.
    frame: i64,
    /// Only these of the copied channels (default: all).
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    channels: Option<Vec<String>>,
    /// Merge with the target's keys, or replace them over the pasted span.
    #[serde(default)]
    mode: PasteMode,
}

/// One target of a channel paste: the node, its items (filtered) and the local frame the earliest lands on.
struct PasteTarget {
    id: Id,
    items: Vec<Map<String, Value>>,
    base: u32,
    /// The earliest local frame on the clipboard (lands on `base`).
    first: u32,
    mode: PasteMode,
}

fn plan_channel_paste(cx: &Cx, p: &ChannelPasteParams) -> Result<Vec<PasteTarget>, CommandError> {
    let clip = clipboard(cx)?;
    if !matches!(clip.kind, ClipboardKind::Keyframes | ClipboardKind::FunctionPoints) {
        return Err(incompatible(
            format!("the clipboard holds {}, not channel keys", clip.kind.as_str()),
            json!({ "kind": clip.kind.as_str() }),
        ));
    }
    if p.node_ids.is_empty() {
        return Err(err(codes::ARG_INVALID, "name at least one node to paste onto", json!({ "pointer": "/nodeIds" })));
    }
    let wanted = p.channels.as_deref().map(channel_names);
    let mut groups: Vec<(String, Vec<Map<String, Value>>)> = Vec::new();
    for item in clip.items.clone().unwrap_or_default() {
        let channel = item.get("channel").and_then(Value::as_str).unwrap_or_default().to_owned();
        if wanted.as_ref().is_some_and(|w| !w.contains(&channel)) {
            continue;
        }
        let source = item.get("elementId").and_then(Value::as_str).unwrap_or_default().to_owned();
        match groups.iter_mut().find(|(s, _)| *s == source) {
            Some((_, list)) => list.push(item),
            None => groups.push((source, vec![item])),
        }
    }
    if groups.is_empty() {
        return Err(incompatible("the clipboard holds none of the chosen channels", json!({ "channels": wanted })));
    }
    let first = groups
        .iter()
        .flat_map(|(_, items)| items.iter())
        .filter_map(|i| i.get("key").or_else(|| i.get("point")).and_then(frame_of))
        .min()
        .unwrap_or(1);
    let doc = cx.document()?;
    let ids = nodes(cx, Some(&p.node_ids))?;
    if groups.len() != 1 && groups.len() != ids.len() {
        return Err(incompatible(
            format!("the clipboard holds keys of {} nodes: paste them onto 1 or {} nodes", groups.len(), groups.len()),
            json!({ "sources": groups.len(), "targets": ids.len() }),
        ));
    }
    let mut budget = Budget::new("pasting channel keys");
    let mut out = Vec::new();
    for (n, id) in ids.into_iter().enumerate() {
        let items = groups.get(if groups.len() == 1 { 0 } else { n }).map(|g| g.1.clone()).unwrap_or_default();
        let e = node(doc, &id)?;
        for i in &items {
            let c = i.get("channel").and_then(Value::as_str).unwrap_or_default();
            let fits = e.element_type().allowed_channels().contains(&c)
                && (i.contains_key("point") == (c == tt_model::entities::channel::POSITION));
            if !fits {
                return Err(incompatible(
                    format!("{} `{}` has no `{c}` channel for the copied keys", e.element_type().as_str(), e.name()),
                    json!({ "nodeId": id.as_str(), "channel": c }),
                ));
            }
        }
        let data = data_of(doc, &id, &mut budget)?;
        let base = key_frame(&data, p.frame as f64)?;
        let last = items
            .iter()
            .filter_map(|i| i.get("key").or_else(|| i.get("point")).and_then(frame_of))
            .map(|f| u64::from(base) + u64::from(f - first))
            .max()
            .unwrap_or(u64::from(base));
        let end = data.bar.scene(last as f64);
        if !data.bar.keyable(last as f64) {
            return Err(frame_invalid(end, "the pasted keys would end outside the node's range"));
        }
        budget.spend(items.len())?;
        out.push(PasteTarget { id, items, base, first, mode: p.mode });
    }
    Ok(out)
}

/// `anim.channel.paste`'s precheck: the handler's checks.
pub(crate) fn precheck_channel_paste(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<ChannelPasteParams>(v.clone()) else { return Ok(()) };
    plan_channel_paste(cx, &p).map(|_| ())
}

/// The copied fields a pasted keyframe takes over from the clipboard (its position goes in through `put_motion_key`).
const POINT_FIELDS: [&str; 5] = ["tension", "continuity", "bias", "constantSegment", "lockDepth"];

/// Pastes one target's motion points (design note 8 §3): `replace` clears the span first; keyframes go in by
/// `put_motion_key`; the copied control points go between their two pasted keyframes when those are neighbours.
fn paste_points(
    cx: &mut Cx,
    doc: &Document,
    edit: &mut ChannelEdit,
    data: &NodeData,
    t: &PasteTarget,
    budget: &mut Budget,
    warnings: &mut Vec<String>,
) -> Result<usize, CommandError> {
    let copied: Vec<&Value> = t.items.iter().filter_map(|i| i.get("point")).collect();
    if copied.is_empty() {
        return Ok(0);
    }
    let (first, mode) = (t.first, t.mode);
    let local = |q: &Value| frame_of(q).map(|f| t.base + (f - first));
    let span = copied.iter().filter_map(|q| local(q)).fold((u32::MAX, 0), |(a, b), f| (a.min(f), b.max(f)));
    if mode == PasteMode::Replace && span.0 <= span.1 {
        let (lo, hi) = (data.bar.scene(f64::from(span.0)), data.bar.scene(f64::from(span.1)));
        let mut gone: Vec<(bool, String)> = path_result(doc, &edit.id)?
            .points
            .iter()
            .filter(|q| (lo..=hi).contains(&q.frame))
            .filter_map(|q| q.id.rsplit_once('/').map(|(_, pid)| (q.kind == "key", pid.to_owned())))
            .collect();
        gone.sort_by_key(|(key, _)| *key);
        for (_, pid) in gone {
            if edit.points().iter().any(|o| o["id"] == json!(pid)) {
                remove_point(cx, edit, data, &pid, warnings, budget)?;
            }
        }
    }
    let mut count = 0;
    // Keyframes, remembering each one's ID in the target.
    let mut placed: Vec<Option<String>> = Vec::with_capacity(copied.len());
    for q in &copied {
        let Some(f) = local(q) else {
            placed.push(None);
            continue;
        };
        let pos = |a: &str| q["position"][a].as_f64();
        let id = put_motion_key(cx, edit, data, f, [pos("x"), pos("y"), pos("z")])?;
        let mut points = edit.points();
        if let Some(target) = points.iter_mut().find(|o| o["id"] == json!(id)) {
            for k in POINT_FIELDS {
                if let Some(v) = q.get(k) {
                    target[k] = v.clone();
                }
            }
        }
        edit.set_points(cx, points)?;
        placed.push(Some(id));
        count += 1;
    }
    // Control points between two pasted keyframes that are neighbours in the result.
    let mut i = 0;
    while i < copied.len() {
        let Some(a) = placed[i].clone() else {
            i += 1;
            continue;
        };
        let Some(j) = (i + 1..copied.len()).find(|j| placed[*j].is_some()) else { break };
        let b = placed[j].clone().unwrap_or_default();
        let mut points = edit.points();
        let ia = points.iter().position(|o| o["id"] == json!(a));
        let ib = points.iter().position(|o| o["id"] == json!(b));
        if let (Some(ia), Some(ib)) = (ia, ib)
            && ib == ia + 1
            && j > i + 1
        {
            for (n, q) in copied[i + 1..j].iter().enumerate() {
                let id = cx.new_id(ObjectType::MotionPoint)?;
                let mut c = (*q).clone();
                c["id"] = json!(id.as_str());
                c["rev"] = json!(0);
                points.insert(ia + 1 + n, c);
                count += 1;
            }
            edit.set_points(cx, points)?;
        }
        i = j;
    }
    Ok(count)
}

#[command(
    id = "anim.channel.paste",
    precheck = precheck_channel_paste,
    kind = action,
    label = "Paste channel keys",
    scopes = [edit],
    undo = "Paste Keyframes",
    needs_project,
    example(title = "Paste copied keys onto Bob from frame 20", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 20}"#),
    gui = "the Timeline's paste of channel keys (04 §11; window M6 C6.2b)",
)]
pub(crate) fn anim_channel_paste(cx: &mut Cx, p: ChannelPasteParams) -> Result<KeyCountResult, CommandError> {
    let targets = plan_channel_paste(cx, &p)?;
    let doc = cx.document()?.clone();
    let mut budget = Budget::new("pasting channel keys");
    let mut changes = Changes::default();
    let mut edits = Vec::new();
    let mut warnings = Vec::new();
    let mut count = 0usize;
    for t in &targets {
        let data = data_of(&doc, &t.id, &mut budget)?;
        let mut edit = ChannelEdit::read(&doc, &t.id)?;
        let mut node_warnings = Vec::new();
        count += paste_points(cx, &doc, &mut edit, &data, t, &mut budget, &mut node_warnings)?;
        let mut by_channel: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        for i in &t.items {
            if let (Some(c), Some(k)) = (i.get("channel").and_then(Value::as_str), i.get("key")) {
                by_channel.entry(c).or_default().push(k.clone());
            }
        }
        for (c, mut pasted) in by_channel {
            for k in &mut pasted {
                let f = frame_of(k).unwrap_or(t.first);
                let local = t.base + (f - t.first);
                let id = cx.new_id(ObjectType::Key)?;
                k["id"] = json!(id.as_str());
                k["rev"] = json!(0);
                k["frame"] = json!(local);
                edit.touch(local);
            }
            let frames: Vec<u32> = pasted.iter().filter_map(frame_of).collect();
            let (lo, hi) = (frames.iter().min().copied().unwrap_or(0), frames.iter().max().copied().unwrap_or(0));
            let mut keys: Vec<Value> = edit
                .keys(c)
                .into_iter()
                .filter(|k| {
                    let f = frame_of(k).unwrap_or(0);
                    match p.mode {
                        PasteMode::Merge => !frames.contains(&f),
                        PasteMode::Replace => !(lo..=hi).contains(&f),
                    }
                })
                .collect();
            count += pasted.len();
            keys.extend(pasted);
            keys.sort_by_key(|k| frame_of(k).unwrap_or(0));
            edit.whole.insert(c.to_owned(), None);
            edit.set_keys(cx, c, keys)?;
        }
        edit.stage(cx, &mut changes)?;
        warnings.extend(node_warnings.into_iter().map(|w| (t.id.clone(), w)));
        edits.push((data, edit));
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    for (id, w) in warnings {
        cx.warn("anim.pathEndConverted", w, vec![id.as_str().to_owned()]);
    }
    Ok(KeyCountResult { key_count: as_u32(count), also_changed: also_changed(edits.iter().map(|(_, e)| e)) })
}
