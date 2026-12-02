//! Node read and options, the per-node path display, flip, depth nudge, reset and stretch (05 §4, §6.3, §6.4, §8,
//! §19.3; M6 C6.1; design note 3 §3-§4): `anim.node.get`, `anim.node.options.set`, `anim.node.pathDisplay.set`,
//! `anim.flip.apply`, `anim.depth.move`, `anim.reset.apply`, `anim.stretch.apply`.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_anim::hierarchy as h;
use tt_model::Id;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::element::{ElementType, PivotSet, Transform};
use tt_registry::{CommandError, codes, command};

use super::anim_common::{
    ChannelEdit, MAX_DISTANCE, check_value, data_of, emit_changed, emit_static, eval_error, evaluator, key_frame,
    node_id, nodes, out_of_range, scene_frame, transformable,
};
use super::anim_function::put_key;
use super::timing::{Budget, Changes, err, internal, op, to_json};
use crate::cx::Cx;

/// The node kind's noun in undo labels (05 §17; SI-144), plural for several of one kind, `Nodes` for several kinds.
pub(crate) fn noun(doc: &Document, ids: &[Id]) -> String {
    let kind = |id: &Id| match doc.element(id).map(|e| *e.element_type()) {
        Some(ElementType::Peg) => "Peg",
        Some(ElementType::Camera) => "Camera",
        Some(ElementType::Skeleton) => "Skeleton",
        _ => "Element",
    };
    let mut kinds: Vec<&str> = ids.iter().map(kind).collect();
    kinds.sort_unstable();
    kinds.dedup();
    match (kinds.as_slice(), ids.len()) {
        ([k], 1) => (*k).to_owned(),
        ([k], _) => format!("{k}s"),
        _ => "Nodes".to_owned(),
    }
}

/// The parent and children of a node in its scene tree.
pub(crate) fn relations(doc: &Document, id: &Id) -> (Option<Id>, Vec<Id>) {
    let Some(sc) = doc.scene_of(id).and_then(|s| doc.scene(s)) else { return (None, Vec::new()) };
    let parent = h::parents(sc.tree()).get(id).cloned().flatten();
    let children =
        h::find(sc.tree(), id).map(|n| n.children.iter().map(|c| c.id.clone()).collect()).unwrap_or_default();
    (parent, children)
}

fn unsupported_option(option: &str, kind: ElementType, why: &str) -> CommandError {
    err(
        "anim.channelUnsupported",
        format!("`{option}` is not an option of a {} ({why})", kind.as_str()),
        json!({ "option": option, "kind": kind.as_str(), "pointer": format!("/{option}") }),
    )
}

/// The element's raw transform block, or the kind's default when it has none yet.
fn transform_json(doc: &Document, id: &Id, set: PivotSet) -> Result<Value, CommandError> {
    let raw = doc.entry_raw_json(&EntryKey::Element(id.clone())).map_err(internal)?;
    match raw.get("transform") {
        Some(t) if !t.is_null() => Ok(t.clone()),
        _ => to_json(&Transform::default_for(set)),
    }
}

// ----- anim.node.get ------------------------------------------------------------------------------------------------

/// `anim.node.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct NodeGetParams {
    /// The node.
    node_id: String,
    /// Scene frame of the channels' values (default: the current frame).
    #[serde(default)]
    frame: Option<i64>,
}

/// One channel of a node.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChannelInfo {
    /// Channel id (05 §1.6).
    channel: String,
    /// Its keys (for `position`, its keyframes).
    key_count: usize,
    /// Its control points (`position` only).
    #[serde(skip_serializing_if = "Option::is_none")]
    control_points: Option<usize>,
    /// Its animated value at `frame` (`position`: `{x, y, z}`; `null` where the evaluator gives none).
    value: Value,
}

/// `loop` of `anim.node.get` (05 §8.4).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoopInfo {
    loops: u32,
    loop_type: Value,
    position_loop: Value,
    /// The cycle length in frames, `null` when not looped (05 line 633: "looped over L frames").
    cycle_length: Option<u32>,
}

/// `anim.node.get` result (A line 574).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NodeGetResult {
    id: String,
    /// The element type.
    kind: String,
    /// The static values (the transform block: offset, rotation, skew, scale and the kind's pivots).
    #[serde(rename = "static")]
    statics: Value,
    /// The options `anim.node.options.set` sets, with role and deformable.
    options: Value,
    /// The channels present.
    channels: Vec<ChannelInfo>,
    #[serde(rename = "loop")]
    loop_info: LoopInfo,
    parent_id: Option<String>,
    child_ids: Vec<String>,
}

fn options_of(e: &tt_model::entities::element::Element, t: &Value) -> Value {
    let mut o = serde_json::Map::new();
    let kind = *e.element_type();
    o.insert("role".into(), to_json(e.role()).unwrap_or(Value::Null));
    o.insert("deformable".into(), json!(*e.deformable()));
    if kind != ElementType::Camera {
        o.insert("keepProportions".into(), t.get("keepProportions").cloned().unwrap_or(json!(false)));
        o.insert("orientToPath".into(), t.get("orientToPath").cloned().unwrap_or(json!(false)));
    }
    o.insert("lockDepth".into(), t.get("lockDepth").cloned().unwrap_or(json!(false)));
    match PivotSet::of(kind) {
        Some(PivotSet::Element) => {
            o.insert("rotateAboutPivot".into(), t.get("rotateAboutPivot").cloned().unwrap_or(json!(false)));
        }
        Some(PivotSet::Peg) => {
            o.insert("pivotAppliesTo".into(), t.get("applyPivotTo").cloned().unwrap_or(json!("rotation")));
            o.insert("useChildDrawingPivot".into(), t.get("useChildDrawingPivot").cloned().unwrap_or(json!(false)));
            let g = e.export_group();
            o.insert("groupOnExport".into(), json!(g.as_ref().is_some_and(|g| g.group_on_vector_export)));
            o.insert("compositeForExportGroup".into(), json!(g.as_ref().is_some_and(|g| g.add_composite)));
        }
        Some(PivotSet::Skeleton) => {
            o.insert("pivotAppliesTo".into(), t.get("applyPivotTo").cloned().unwrap_or(json!("rotation")));
        }
        _ => {}
    }
    Value::Object(o)
}

#[command(
    id = "anim.node.get",
    kind = query,
    label = "Get a node's animation properties",
    scopes = [read],
    needs_project,
    example(title = "Bob's static values, options, channels and loop", params = r#"{"nodeId": "scene:\"Intro\"/element:\"Bob\""}"#),
    gui = "read by the Properties panel's Element and Peg pages (M6 C6.1)",
)]
pub(crate) fn anim_node_get(cx: &mut Cx, p: NodeGetParams) -> Result<NodeGetResult, CommandError> {
    let doc = cx.document()?.clone();
    let id = node_id(cx, &p.node_id)?;
    let e = transformable(&doc, &id)?;
    let frame = scene_frame(cx, p.frame.map(|f| f as f64))?;
    let set = PivotSet::of(*e.element_type()).unwrap_or(PivotSet::Camera);
    let t = transform_json(&doc, &id, set)?;
    let mut statics = serde_json::Map::new();
    for k in ["offset", "rotation", "skew", "scale"] {
        if let Some(v) = t.get(k) {
            statics.insert(if k == "offset" { "position".into() } else { k.into() }, v.clone());
        }
    }
    for k in ["pivot", "rotationPivot", "scalePivot"] {
        if let Some(v) = t.get(k).filter(|v| !v.is_null()) {
            statics.insert(k.into(), v.clone());
        }
    }
    let mut ev = evaluator(&doc, "reading a node");
    let l = if *e.element_type() == ElementType::Bone { None } else { Some(ev.local(&id, frame).map_err(eval_error)?) };
    let edit = ChannelEdit::read(&doc, &id)?;
    let mut channels = Vec::new();
    for (name, c) in &edit.channels {
        let count = |k: &str| c.get(k).and_then(Value::as_array).map(Vec::len);
        let (keys, controls) = if name == "position" {
            let pts = c.get("points").and_then(Value::as_array).cloned().unwrap_or_default();
            let keys = pts.iter().filter(|q| q.get("frame").is_some_and(|f| !f.is_null())).count();
            (keys, Some(pts.len() - keys))
        } else {
            (count("keys").unwrap_or(0), None)
        };
        let value = l.map_or(Value::Null, |l| {
            let a = l.animated;
            match name.as_str() {
                "position" => json!({ "x": a.position[0], "y": a.position[1], "z": a.position[2] }),
                "rotation" => json!(a.rotation),
                "skew" => json!(a.skew),
                "scale.x" => json!(a.scale[0]),
                "scale.y" => json!(a.scale[1]),
                "pivot.x" => json!(a.pivot[0]),
                "pivot.y" => json!(a.pivot[1]),
                "velocity" => json!(a.velocity),
                _ => Value::Null,
            }
        });
        channels.push(ChannelInfo { channel: name.clone(), key_count: keys, control_points: controls, value });
    }
    let (parent, children) = relations(&doc, &id);
    let looped = *e.loops() > 1;
    Ok(NodeGetResult {
        id: id.as_str().to_owned(),
        kind: e.element_type().as_str().to_owned(),
        statics: Value::Object(statics),
        options: options_of(e, &t),
        channels,
        loop_info: LoopInfo {
            loops: *e.loops(),
            loop_type: to_json(e.loop_type())?,
            position_loop: to_json(e.position_loop())?,
            cycle_length: if looped { *e.cycle_length() } else { None },
        },
        parent_id: parent.map(|p| p.as_str().to_owned()),
        child_ids: children.iter().map(|c| c.as_str().to_owned()).collect(),
    })
}

// ----- anim.node.options.set ----------------------------------------------------------------------------------------

/// What the pivot applies to (05 §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PivotAppliesTo {
    Rotation,
    Scaling,
    Both,
}

/// The roles this command sets (A line 575; 04's four roles are `element.properties.set`'s).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum NodeRole {
    Normal,
    Background,
}

/// `anim.node.options.set` parameters.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct OptionsParams {
    /// Nodes; default: the selection.
    #[serde(default)]
    node_ids: Option<Vec<String>>,
    #[serde(default)]
    orient_to_path: Option<bool>,
    #[serde(default)]
    keep_proportions: Option<bool>,
    /// *Use rotation pivot* (elements).
    #[serde(default)]
    rotate_about_pivot: Option<bool>,
    /// Pegs and skeletons.
    #[serde(default)]
    pivot_applies_to: Option<PivotAppliesTo>,
    /// Constant Z of the motion path (05 §9.3).
    #[serde(default)]
    lock_depth: Option<bool>,
    /// Pegs.
    #[serde(default)]
    use_child_drawing_pivot: Option<bool>,
    #[serde(default)]
    deformable: Option<bool>,
    #[serde(default)]
    role: Option<NodeRole>,
    /// Pegs: group the subtree on vector export.
    #[serde(default)]
    group_on_export: Option<bool>,
    /// Pegs: add a composite for the export group.
    #[serde(default)]
    composite_for_export_group: Option<bool>,
}

/// `{nodeIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NodeIdsResult {
    node_ids: Vec<String>,
}

#[command(
    id = "anim.node.options.set",
    precheck = super::anim_key::precheck_transformable,
    kind = action,
    label = "Set node options",
    scopes = [edit],
    undo = "Set Options",
    needs_project,
    example(title = "Bob follows its path's direction", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "orientToPath": true}"#),
    gui = "Properties: the Element and Peg pages' options (M6 C6.1)",
)]
pub(crate) fn anim_node_options_set(cx: &mut Cx, p: OptionsParams) -> Result<NodeIdsResult, CommandError> {
    let doc = cx.document()?.clone();
    let ids = nodes(cx, p.node_ids.as_deref())?;
    cx.set_label(format!("Set Options {}", noun(&doc, &ids)));
    let mut changes = Changes::default();
    let mut changed = Vec::new();
    for id in &ids {
        let e = transformable(&doc, id)?;
        let kind = *e.element_type();
        let set = PivotSet::of(kind).ok_or_else(|| {
            err("anim.notTransformable", "this node has no transform", json!({ "nodeId": id.as_str() }))
        })?;
        let camera = set == PivotSet::Camera;
        if camera && p.orient_to_path.is_some() {
            return Err(unsupported_option("orientToPath", kind, "a camera's rotation is its roll, 05 §8.3"));
        }
        if camera && p.keep_proportions.is_some() {
            return Err(unsupported_option("keepProportions", kind, "a camera has no scale, 05 §2.6"));
        }
        if p.rotate_about_pivot.is_some() && set != PivotSet::Element {
            return Err(unsupported_option("rotateAboutPivot", kind, "only elements have a separate rotation pivot"));
        }
        if p.pivot_applies_to.is_some() && !matches!(set, PivotSet::Peg | PivotSet::Skeleton) {
            return Err(unsupported_option("pivotAppliesTo", kind, "only pegs and skeletons have one pivot"));
        }
        if p.use_child_drawing_pivot.is_some() && set != PivotSet::Peg {
            return Err(unsupported_option("useChildDrawingPivot", kind, "a peg option, 05 §8.2"));
        }
        if (p.group_on_export.is_some() || p.composite_for_export_group.is_some()) && set != PivotSet::Peg {
            let o = if p.group_on_export.is_some() { "groupOnExport" } else { "compositeForExportGroup" };
            return Err(unsupported_option(o, kind, "a peg option, 05 §8.2"));
        }
        let mut t = transform_json(&doc, id, set)?;
        let before = t.clone();
        let mut put = |k: &str, v: Option<Value>| {
            if let Some(v) = v {
                t[k] = v;
            }
        };
        put("orientToPath", p.orient_to_path.map(|v| json!(v)));
        put("keepProportions", p.keep_proportions.map(|v| json!(v)));
        put("rotateAboutPivot", p.rotate_about_pivot.map(|v| json!(v)));
        put("applyPivotTo", p.pivot_applies_to.map(|v| json!(v)));
        put("lockDepth", p.lock_depth.map(|v| json!(v)));
        put("useChildDrawingPivot", p.use_child_drawing_pivot.map(|v| json!(v)));
        let mut ops = Vec::new();
        if t != before {
            ops.push(op("replace", "/transform", Some(t)));
        }
        if let Some(r) = p.role {
            let v = to_json(&match r {
                NodeRole::Normal => tt_model::entities::element::Role::Normal,
                NodeRole::Background => tt_model::entities::element::Role::Background,
            })?;
            if to_json(e.role())? != v {
                ops.push(op("replace", "/role", Some(v)));
            }
        }
        if let Some(d) = p.deformable
            && *e.deformable() != d
        {
            ops.push(op("replace", "/deformable", Some(json!(d))));
        }
        if p.group_on_export.is_some() || p.composite_for_export_group.is_some() {
            let g = e.export_group().clone().unwrap_or(tt_model::entities::element::ExportGroup {
                group_on_vector_export: false,
                add_composite: false,
            });
            let next = tt_model::entities::element::ExportGroup {
                group_on_vector_export: p.group_on_export.unwrap_or(g.group_on_vector_export),
                add_composite: p.composite_for_export_group.unwrap_or(g.add_composite),
            };
            if Some(&next) != e.export_group().as_ref() {
                ops.push(op("replace", "/exportGroup", Some(to_json(&next)?)));
            }
        }
        if !ops.is_empty() {
            changes.push(EntryKey::Element(id.clone()), ops);
            changed.push(id.clone());
        }
    }
    changes.stage(cx)?;
    for id in &changed {
        emit_static(cx, id, &["options"]);
    }
    if !changed.is_empty() {
        super::element::state_by_scene(cx, &doc, &changed, "properties");
    }
    Ok(NodeIdsResult { node_ids: ids.iter().map(|i| i.as_str().to_owned()).collect() })
}

// ----- anim.node.pathDisplay.set --------------------------------------------------------------------------------------

/// `anim.node.pathDisplay.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PathDisplayParams {
    /// The nodes.
    #[schemars(length(min = 1, max = 100_000))]
    node_ids: Vec<String>,
    /// Show their paths.
    visible: bool,
}

/// Whether node `id` of scene `scene` shows its path by its own switch (SI-229).
pub(crate) fn path_shown(cx: &Cx, scene: &Id, id: &Id) -> bool {
    cx.session().timeline.path_display.get(scene.as_str()).is_some_and(|s| s.contains(id.as_str()))
}

#[command(
    id = "anim.node.pathDisplay.set",
    kind = ui,
    label = "Show or hide a node's motion path",
    scopes = [ui],
    needs_project,
    example(title = "Show Bob's path in the scene views", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "visible": true}"#),
    gui = "the Timeline's per-row motion-path switch and row context: Show / Hide Motion Path (M6 C6.1)",
)]
pub(crate) fn anim_node_path_display_set(cx: &mut Cx, p: PathDisplayParams) -> Result<NodeIdsResult, CommandError> {
    let doc = cx.document()?.clone();
    let mut by_scene: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    for (i, r) in p.node_ids.iter().enumerate() {
        let id = node_id(cx, r).map_err(|mut e| {
            if let Some(m) = e.details.as_object_mut() {
                m.insert("pointer".into(), json!(format!("/nodeIds/{i}")));
            }
            e
        })?;
        transformable(&doc, &id)?;
        let scene = doc.scene_of(&id).cloned().ok_or_else(|| internal("scene"))?;
        by_scene.entry(scene.as_str().to_owned()).or_default().push(id);
    }
    let mut changed = Vec::new();
    for (scene, ids) in by_scene {
        let set = cx.session_mut().timeline.path_display.entry(scene).or_insert_with(BTreeSet::new);
        for id in ids {
            let k = id.as_str().to_owned();
            let did = if p.visible { set.insert(k) } else { set.remove(&k) };
            if did {
                changed.push(id.as_str().to_owned());
            }
        }
    }
    cx.session_mut().timeline.path_display.retain(|_, s| !s.is_empty());
    if !changed.is_empty() {
        cx.emit(
            "anim.display.changed",
            json!({ "option": "pathDisplay", "value": { "nodeIds": changed, "visible": p.visible } }),
        );
    }
    Ok(NodeIdsResult { node_ids: p.node_ids })
}

/// `anim.flip.apply`: the targets with a transformation (as `anim.transform.set`), none of them a camera (rigid).
pub(crate) fn precheck_flip(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    super::anim_key::precheck_transformable(cx, v)?;
    super::element::on_elements(cx, v, "flip", || {
        let ids = nodes(cx, super::anim_key::precheck_node_ids(v).as_deref())?;
        let doc = cx.document()?;
        for id in &ids {
            if doc.element(id).is_some_and(|e| *e.element_type() == ElementType::Camera) {
                return Err(err(
                    "anim.channelUnsupported",
                    "a camera is rigid and cannot be flipped (05 §2.6)",
                    json!({ "nodeId": id.as_str(), "channel": "scale.x" }),
                ));
            }
        }
        Ok(())
    })
}

// ----- anim.flip.apply ------------------------------------------------------------------------------------------------

/// The flip's axis (05 §6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Axis {
    /// Left ↔ right: scale X.
    Horizontal,
    /// Top ↔ bottom: scale Y.
    Vertical,
}

/// Static values or a key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FlipTarget {
    #[default]
    Static,
    Key,
}

/// `anim.flip.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FlipParams {
    /// Nodes; default: the selection.
    #[serde(default)]
    node_ids: Option<Vec<String>>,
    axis: Axis,
    /// `static` negates the static scale; `key` keys the negated animated scale at `frame`.
    #[serde(default)]
    target: FlipTarget,
    /// Scene frame of the key (default: the current frame).
    #[serde(default)]
    frame: Option<i64>,
}

#[command(
    id = "anim.flip.apply",
    precheck = precheck_flip,
    kind = action,
    label = "Flip nodes",
    scopes = [edit],
    undo = "Flip",
    needs_project,
    example(title = "Mirror Bob left to right", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "axis": "horizontal"}"#),
    example(title = "Key a vertical flip of the peg at frame 12", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob-P\""], "axis": "vertical", "target": "key", "frame": 12}"#),
    gui = "Animation menu: Flip Horizontal, Flip Vertical; the scene views' context (M6 C6.1)",
)]
pub(crate) fn anim_flip_apply(cx: &mut Cx, p: FlipParams) -> Result<NodeIdsResult, CommandError> {
    let doc = cx.document()?.clone();
    let ids = nodes(cx, p.node_ids.as_deref())?;
    let frame = scene_frame(cx, p.frame.map(|f| f as f64))?;
    let (axis, i, channel) = match p.axis {
        Axis::Horizontal => ("Horizontal", 0usize, "scale.x"),
        Axis::Vertical => ("Vertical", 1usize, "scale.y"),
    };
    cx.set_label(format!("Flip {axis} {}", noun(&doc, &ids)));
    let mut budget = Budget::new("flipping");
    let mut ev = evaluator(&doc, "flipping");
    let mut changes = Changes::default();
    let mut edits = Vec::new();
    let mut statics = Vec::new();
    for id in &ids {
        let e = transformable(&doc, id)?;
        let set = PivotSet::of(*e.element_type()).unwrap_or(PivotSet::Camera);
        if set == PivotSet::Camera {
            return Err(err(
                "anim.channelUnsupported",
                "a camera is rigid and cannot be flipped (05 §2.6)",
                json!({ "nodeId": id.as_str(), "channel": channel }),
            ));
        }
        let l = ev.local(id, frame).map_err(eval_error)?;
        match p.target {
            FlipTarget::Static => {
                let mut t = transform_json(&doc, id, set)?;
                let axis_key = if i == 0 { "x" } else { "y" };
                t["scale"][axis_key] = json!(-l.statics.scale[i]);
                changes.push(EntryKey::Element(id.clone()), vec![op("replace", "/transform", Some(t))]);
                statics.push(id.clone());
            }
            FlipTarget::Key => {
                let data = data_of(&doc, id, &mut budget)?;
                let local = key_frame(&data, frame)?;
                let mut edit = ChannelEdit::read(&doc, id)?;
                let v = -l.animated.scale[i];
                check_value(channel, v)?;
                put_key(cx, &mut edit, e, channel, local, v)?;
                edit.stage(&mut changes);
                edits.push((data, edit));
            }
        }
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    for id in &statics {
        emit_static(cx, id, &["transform"]);
    }
    Ok(NodeIdsResult { node_ids: ids.iter().map(|i| i.as_str().to_owned()).collect() })
}

// ----- anim.depth.move ------------------------------------------------------------------------------------------------

/// Forward (+Z) or backward (−Z).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Direction {
    Forward,
    Backward,
}

fn one_step() -> u32 {
    1
}

/// `anim.depth.move` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DepthParams {
    /// Nodes; default: the selection.
    #[serde(default)]
    node_ids: Option<Vec<String>>,
    direction: Direction,
    /// Steps of `staging.depthNudgeStep`, 1…1000.
    #[serde(default = "one_step")]
    #[schemars(range(min = 1, max = 1000))]
    steps: u32,
}

/// `{nodeIds, z[]}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DepthResult {
    node_ids: Vec<String>,
    /// Each node's static Z now.
    z: Vec<f64>,
}

#[command(
    id = "anim.depth.move",
    precheck = super::anim_key::precheck_transformable,
    kind = action,
    label = "Depth nudge",
    scopes = [edit],
    undo = "Depth Nudge",
    needs_project,
    example(title = "Bob one step forward", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "direction": "forward"}"#),
    gui = "Animation menu: Move Forward, Move Backward (keys); the scene views' context (M6 C6.1)",
)]
pub(crate) fn anim_depth_move(cx: &mut Cx, p: DepthParams) -> Result<DepthResult, CommandError> {
    if !(1..=1000).contains(&p.steps) {
        return Err(err(
            codes::ARG_INVALID,
            "steps must be 1 to 1000",
            json!({ "pointer": "/steps", "allowed": { "minimum": 1, "maximum": 1000 } }),
        ));
    }
    let doc = cx.document()?.clone();
    let ids = nodes(cx, p.node_ids.as_deref())?;
    let step = cx.pref("staging.depthNudgeStep").and_then(|v| v.as_f64()).unwrap_or(0.01);
    let sign = if p.direction == Direction::Forward { 1.0 } else { -1.0 };
    let dir = if sign > 0.0 { "Forward" } else { "Backward" };
    cx.set_label(format!("Move {dir} {}", noun(&doc, &ids)));
    let mut changes = Changes::default();
    let mut zs = Vec::new();
    for id in &ids {
        let e = transformable(&doc, id)?;
        let set = PivotSet::of(*e.element_type()).ok_or_else(|| {
            err("anim.notTransformable", "this node has no transform", json!({ "nodeId": id.as_str() }))
        })?;
        let mut t = transform_json(&doc, id, set)?;
        let z = t["offset"]["z"].as_f64().unwrap_or(0.0) + sign * step * f64::from(p.steps);
        if !z.is_finite() || z.abs() > MAX_DISTANCE {
            return Err(out_of_range("position", z, -MAX_DISTANCE, MAX_DISTANCE));
        }
        t["offset"]["z"] = json!(z);
        changes.push(EntryKey::Element(id.clone()), vec![op("replace", "/transform", Some(t))]);
        zs.push(z);
    }
    changes.stage(cx)?;
    for id in &ids {
        emit_static(cx, id, &["transform"]);
    }
    Ok(DepthResult { node_ids: ids.iter().map(|i| i.as_str().to_owned()).collect(), z: zs })
}

// ----- anim.reset.apply -----------------------------------------------------------------------------------------------

/// `anim.reset.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ResetParams {
    /// Nodes; default: the selection.
    #[serde(default)]
    node_ids: Option<Vec<String>>,
}

#[command(
    id = "anim.reset.apply",
    precheck = super::anim_key::precheck_transformable,
    kind = action,
    label = "Reset nodes",
    scopes = [edit],
    undo = "Reset",
    needs_project,
    example(title = "Reset Bob: no keys, identity, pivots at 0", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob\""]}"#),
    gui = "Animation menu: Reset; the Timeline's row context: Reset; the scene views' context (M6 C6.1)",
)]
pub(crate) fn anim_reset_apply(cx: &mut Cx, p: ResetParams) -> Result<NodeIdsResult, CommandError> {
    let doc = cx.document()?.clone();
    let ids = nodes(cx, p.node_ids.as_deref())?;
    cx.set_label(format!("Reset {}", noun(&doc, &ids)));
    let mut budget = Budget::new("resetting");
    let mut changes = Changes::default();
    let mut edits = Vec::new();
    for id in &ids {
        let e = transformable(&doc, id)?;
        let set = PivotSet::of(*e.element_type()).ok_or_else(|| {
            err("anim.notTransformable", "this node has no transform", json!({ "nodeId": id.as_str() }))
        })?;
        // 05 §8.5: identity, pivots 0, flags off; `default_for` gives a camera its default position (05 §2.7).
        let t = to_json(&Transform::default_for(set))?;
        changes.push(EntryKey::Element(id.clone()), vec![op("replace", "/transform", Some(t))]);
        let data = data_of(&doc, id, &mut budget)?;
        let mut edit = ChannelEdit::read(&doc, id)?;
        let names: Vec<String> = edit.channels.keys().cloned().collect();
        for name in names {
            budget.spend(1)?;
            if name == "position" {
                edit.set_points(cx, Vec::new())?;
            } else {
                edit.set_keys(cx, &name, Vec::new())?;
            }
        }
        edit.stage(&mut changes);
        edits.push((data, edit));
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        if !edit.changed.is_empty() {
            emit_changed(cx, data, edit);
        }
    }
    for id in &ids {
        emit_static(cx, id, &["transform"]);
    }
    Ok(NodeIdsResult { node_ids: ids.iter().map(|i| i.as_str().to_owned()).collect() })
}

// ----- anim.stretch.apply ---------------------------------------------------------------------------------------------

/// `anim.stretch.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StretchParams {
    /// The node.
    node_id: String,
    /// The new duration in frames, 1 or more.
    #[schemars(range(min = 1))]
    duration: i64,
}

/// `{nodeId, movedKeys, mergedKeys}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StretchResult {
    node_id: String,
    /// Keys whose frame changed.
    moved_keys: usize,
    /// Keys dropped by a collision (the later key wins, 05 line 624).
    merged_keys: usize,
}

/// 05 §8.4: a key at local frame k maps to round(1 + (k − 1)·(D' − 1)/(D − 1)); with D = 1 every key stays at 1.
pub(crate) fn stretch_frame(k: u32, old: u32, new: u32) -> u32 {
    if old <= 1 {
        return 1;
    }
    let r = 1.0 + (f64::from(k) - 1.0) * (f64::from(new) - 1.0) / (f64::from(old) - 1.0);
    // Rounded half away from zero (f64::round), in 1…new.
    (r.round().max(1.0) as u32).min(new.max(1))
}

#[command(
    id = "anim.stretch.apply",
    kind = action,
    label = "Stretch a node's animation",
    scopes = [edit],
    undo = "Stretch",
    needs_project,
    example(title = "Re-time the peg's channels to 48 frames", params = r#"{"nodeId": "scene:\"Intro\"/element:\"Bob-P\"", "duration": 48}"#),
    gui = "Animation menu: Stretch… (M6 C6.1)",
)]
pub(crate) fn anim_stretch_apply(cx: &mut Cx, p: StretchParams) -> Result<StretchResult, CommandError> {
    let max = tt_anim::exposure::MAX_FRAMES as i64;
    if !(1..=max).contains(&p.duration) {
        return Err(err(
            "anim.valueOutOfRange",
            format!("the duration must be 1 to {max} frames"),
            json!({ "pointer": "/duration", "what": "duration", "value": p.duration, "minimum": 1, "maximum": max }),
        ));
    }
    let new = u32::try_from(p.duration).unwrap_or(1);
    let doc = cx.document()?.clone();
    let id = node_id(cx, &p.node_id)?;
    let e = transformable(&doc, &id)?;
    cx.set_label(format!("Stretch {}", noun(&doc, std::slice::from_ref(&id))));
    let mut ev = evaluator(&doc, "stretching");
    let bar = ev.node(&id).map_err(eval_error)?.bar;
    // The re-timed span: the cycle when looped (05 §8.4), else the bar.
    let looped = *e.loops() > 1 && e.cycle_length().is_some();
    let old = if looped { e.cycle_length().unwrap_or(1) } else { bar.duration.max(1.0) as u32 };
    let factor = if old > 1 { (f64::from(new) - 1.0) / (f64::from(old) - 1.0) } else { 0.0 };
    let mut edit = ChannelEdit::read(&doc, &id)?;
    let mut moved = 0;
    let mut merged = 0;
    let mut budget = Budget::new("stretching");
    let names: Vec<String> = edit.channels.keys().cloned().collect();
    for name in names {
        if name == "position" {
            let pts = edit.points();
            budget.spend(pts.len())?;
            // Keyframes move; control points keep their place in the path (their passage time is derived, 05 §1.7). A
            // keyframe that lands on the frame of an earlier one replaces it (the later wins).
            let mut out: Vec<Value> = Vec::new();
            let mut last_key: Option<(u32, usize)> = None;
            for mut q in pts {
                if let Some(k) = q.get("frame").and_then(Value::as_u64).and_then(|f| u32::try_from(f).ok()) {
                    let f = stretch_frame(k, old, new);
                    if f != k {
                        moved += 1;
                    }
                    q["frame"] = json!(f);
                    if let Some((lf, at)) = last_key
                        && lf == f
                    {
                        // Drop the earlier keyframe and the control points between the two.
                        out.truncate(at);
                        merged += 1;
                    }
                    last_key = Some((f, out.len()));
                }
                out.push(q);
            }
            edit.set_points(cx, out)?;
        } else {
            let keys = edit.keys(&name);
            budget.spend(keys.len())?;
            let mut by_frame: BTreeMap<u32, Value> = BTreeMap::new();
            for mut k in keys {
                let Some(f0) = k.get("frame").and_then(Value::as_u64).and_then(|f| u32::try_from(f).ok()) else {
                    continue;
                };
                let f = stretch_frame(f0, old, new);
                if f != f0 {
                    moved += 1;
                }
                k["frame"] = json!(f);
                for side in ["left", "right"] {
                    if let Some(dt) = k["handles"][side]["dt"].as_f64() {
                        k["handles"][side]["dt"] = json!(dt * factor);
                    }
                }
                if by_frame.insert(f, k).is_some() {
                    merged += 1;
                }
            }
            edit.set_keys(cx, &name, by_frame.into_values().collect())?;
        }
    }
    let mut changes = Changes::default();
    edit.stage(&mut changes);
    // The node's duration (pegs, cameras, effects, skeletons, bones have a bar; a drawing element's timing is its
    // cells, 04, and stays).
    let mut ops = Vec::new();
    if looped {
        ops.push(op("replace", "/cycleLength", Some(json!(new))));
        if *e.loop_type() == tt_model::entities::element::LoopType::Count && e.duration().is_some() {
            ops.push(op("replace", "/duration", Some(json!(new.saturating_mul(*e.loops())))));
        }
    } else if e.duration().is_some() {
        ops.push(op("replace", "/duration", Some(json!(new))));
    }
    if !ops.is_empty() {
        changes.push(EntryKey::Element(id.clone()), ops);
    }
    changes.stage(cx)?;
    let data = data_of(&doc, &id, &mut budget)?;
    if !edit.changed.is_empty() {
        emit_changed(cx, &data, &edit);
    }
    super::element::state_by_scene(cx, &doc, std::slice::from_ref(&id), "timing");
    Ok(StretchResult { node_id: id.as_str().to_owned(), moved_keys: moved, merged_keys: merged })
}
