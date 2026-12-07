//! Pegs and the element hierarchy (05 §7.1-§7.2, §19.3; M6 C6.1; design note 3 §5): `anim.peg.create`,
//! `anim.hierarchy.attach`, `.detach`, `.get`, `.select`, `.changed`.
//!
//! One operation per change for both families (plan §9; SI-230): these commands resolve and check their targets with
//! 05's rules and codes, then run the 04 command's own operation (`element.create`, `element.parentPeg.create`,
//! `element.parent.set`, `element.parent.remove`, `element.hierarchy.select`), so the two families cannot produce
//! different documents. `keepWorld` (05 line 531) is the 05 family's addition, staged in the same step (SI-233).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_anim::hierarchy as h;
use tt_anim::matrix::Mat4;
use tt_model::Id;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::element::{ElementType, PivotSet, Transform};
use tt_registry::{CommandError, codes, command};

use super::anim_common::{eval_error, evaluator, scene_frame};
use super::anim_node::noun;
use super::timing::{Changes, err, internal, op, parentable, to_json};
use crate::cx::Cx;

fn bad(pointer: &str, message: impl Into<String>) -> CommandError {
    err(codes::ARG_INVALID, message, json!({ "pointer": pointer }))
}

fn resolve(cx: &Cx, r: &str, pointer: &str) -> Result<Id, CommandError> {
    super::timing::element_id(cx, r, pointer)
}

fn params<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, CommandError> {
    serde_json::from_value(v).map_err(|e| internal(e.to_string()))
}

/// The closest peg or effect above `id` in the Timeline at its level (05 line 528), `None` when there is none.
pub(crate) fn next_object(doc: &Document, id: &Id) -> Option<Id> {
    let sc = doc.scene_of(id).and_then(|s| doc.scene(s))?;
    let parent = h::parents(sc.tree()).get(id).cloned().flatten();
    let level = h::level_ids(sc.tree(), parent.as_ref());
    let i = level.iter().position(|x| x == id)?;
    level[..i]
        .iter()
        .rev()
        .find(|e| doc.element(e).is_some_and(|x| *x.element_type() == ElementType::Peg || x.element_type().is_effect()))
        .cloned()
}

// ----- keepWorld ------------------------------------------------------------------------------------------------------

/// A node's world matrix and effective local values at a frame, before a reparenting.
pub(crate) struct Before {
    id: Id,
    world: Mat4,
}

pub(crate) fn worlds(doc: &Document, ids: &[Id], frame: f64) -> Result<Vec<Before>, CommandError> {
    let mut ev = evaluator(doc, "keeping the world placement");
    ids.iter().map(|id| Ok(Before { id: id.clone(), world: ev.world(id, frame).map_err(eval_error)? })).collect()
}

fn wrap(d: f64) -> f64 {
    let mut x = d % 360.0;
    if x > 180.0 {
        x -= 360.0;
    } else if x <= -180.0 {
        x += 360.0;
    }
    x
}

/// Stages the static corrections that keep each node's world matrix at `frame` (05 line 531; SI-233: the correction goes
/// to the static values only). Returns whether any node could only be approximated.
pub(crate) fn keep_world(cx: &mut Cx, before: &[Before], frame: f64) -> Result<bool, CommandError> {
    let doc = cx.document()?.clone();
    let mut ev = evaluator(&doc, "keeping the world placement");
    let mut changes = Changes::default();
    let mut approximated = false;
    for b in before {
        let e = doc.element(&b.id).ok_or_else(|| internal("node"))?;
        let Some(set) = PivotSet::of(*e.element_type()) else { continue };
        let parent = ev.parent_world(&b.id, frame).map_err(eval_error)?;
        let inv = parent.inverse().ok_or_else(|| {
            err("anim.valueOutOfRange", "the new parent's world matrix is singular", json!({ "nodeId": b.id.as_str() }))
        })?;
        let want = inv.mul(&b.world);
        let l = ev.local(&b.id, frame).map_err(eval_error)?;
        let d = want.decompose();
        let camera = set == PivotSet::Camera;
        let (mut theta, mut kappa, mut s) = (d.rotation, d.skew, [d.sx, d.sy]);
        if camera {
            // A camera is rigid (05 §2.6): it keeps scale 1 and skew 0.
            kappa = 0.0;
            s = [1.0, 1.0];
        }
        if kappa.abs() > 89.0 {
            kappa = kappa.clamp(-89.0, 89.0);
        }
        let (cr, cs) = (l.rotation_pivot, l.scale_pivot);
        let t0 = tt_anim::node::local_matrix([0.0, 0.0, 0.0], theta, kappa, s, cr, cs).translation();
        let tw = want.translation();
        let p = [tw[0] - t0[0], tw[1] - t0[1], tw[2] - t0[2]];
        let got = tt_anim::node::local_matrix(p, theta, kappa, s, cr, cs);
        if got.0.iter().zip(want.0.iter()).any(|(a, w)| (a - w).abs() > 1e-9) {
            approximated = true;
        }
        theta = wrap(theta - l.rotation);
        let mut t = {
            let raw = doc.entry_raw_json(&EntryKey::Element(b.id.clone())).map_err(internal)?;
            match raw.get("transform") {
                Some(t) if !t.is_null() => t.clone(),
                _ => to_json(&Transform::default_for(set))?,
            }
        };
        let num = |v: &Value| v.as_f64().unwrap_or(0.0);
        for (i, axis) in ["x", "y", "z"].iter().enumerate() {
            t["offset"][axis] = json!(num(&t["offset"][axis]) + (p[i] - l.position[i]));
        }
        t["rotation"] = json!(num(&t["rotation"]) + theta);
        if !camera {
            t["skew"] = json!((num(&t["skew"]) + (kappa - l.skew)).clamp(-89.0, 89.0));
            for (i, axis) in ["x", "y"].iter().enumerate() {
                let ratio = if l.scale[i] == 0.0 { 1.0 } else { s[i] / l.scale[i] };
                let next = num(&t["scale"][axis]) * ratio;
                if !next.is_finite() || next.abs() < crate::gesture::MIN_SCALE {
                    approximated = true;
                } else {
                    t["scale"][axis] = json!(next);
                }
            }
        }
        changes.push(EntryKey::Element(b.id.clone()), vec![op("replace", "/transform", Some(t))]);
    }
    changes.stage(cx)?;
    for b in before {
        super::anim_common::emit_static(cx, &b.id, &["transform"]);
    }
    Ok(approximated)
}

/// `anim.peg.create`: a scene to create the peg in (`element.create`'s rule), or with `wrapIds` the nodes' own.
pub(crate) fn precheck_peg(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    if let Some(w) = v.get("wrapIds").filter(|w| !w.is_null()) {
        // The handler's own refusal of an empty list (the Animation menu's Add Parent Peg with nothing selected).
        if w.as_array().is_some_and(Vec::is_empty) {
            return Err(bad("/wrapIds", "`wrapIds` names no node"));
        }
        return Ok(());
    }
    super::timing::scene_id(cx, None).map(|_| ())
}

// ----- anim.peg.create ------------------------------------------------------------------------------------------------

/// `anim.peg.create` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PegParams {
    /// Name (default: the peg's default name; with `wrapIds`, `<first node>-P`).
    #[serde(default)]
    name: Option<String>,
    /// Create the peg under this parent.
    #[serde(default)]
    parent_id: Option<String>,
    /// Insert directly above this node at its level (default: above the selected node, else the top of the scene).
    #[serde(default)]
    above_id: Option<String>,
    /// Add a parent peg around these nodes (it takes the place of the top-most one, 05 line 527).
    #[serde(default)]
    wrap_ids: Option<Vec<String>>,
}

/// `{pegId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PegResult {
    peg_id: String,
}

#[command(
    id = "anim.peg.create",
    precheck = precheck_peg,
    kind = action,
    label = "Add a peg",
    scopes = [edit],
    undo = "Add Peg",
    needs_project,
    example(title = "A peg at the top of the scene", params = "{}"),
    example(title = "A parent peg around Bob", params = r#"{"wrapIds": ["scene:\"Intro\"/element:\"Bob\""], "name": "Bob master"}"#),
    gui = "Animation menu: Add Peg, Add Parent Peg; the scene views' context (M6 C6.1)",
)]
pub(crate) fn anim_peg_create(cx: &mut Cx, p: PegParams) -> Result<PegResult, CommandError> {
    if let Some(wrap) = p.wrap_ids {
        if p.parent_id.is_some() || p.above_id.is_some() {
            return Err(bad("/wrapIds", "a parent peg takes the place of the nodes it wraps: give `wrapIds` alone"));
        }
        if wrap.is_empty() {
            return Err(bad("/wrapIds", "`wrapIds` names no node"));
        }
        let r = super::element::element_parent_peg_create(cx, params(json!({ "elementIds": wrap, "name": p.name }))?)?;
        cx.set_label("Add Parent Peg".to_owned());
        let v = to_json(&r)?;
        return Ok(PegResult { peg_id: v["pegId"].as_str().unwrap_or_default().to_owned() });
    }
    let mut v = json!({ "type": "peg" });
    if let Some(n) = p.name {
        v["name"] = json!(n);
    }
    if let Some(r) = p.parent_id {
        v["parentId"] = json!(r);
    }
    if let Some(r) = p.above_id {
        v["above"] = json!(r);
    }
    let r = super::element::element_create(cx, params(v)?)?;
    cx.set_label("Add Peg".to_owned());
    let id = r.element_ids.first().cloned().ok_or_else(|| internal("no peg"))?;
    Ok(PegResult { peg_id: id })
}

// ----- anim.hierarchy.attach -------------------------------------------------------------------------------------------

/// `anim.hierarchy.attach` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct AttachParams {
    /// The nodes to attach. A bone keeps its rest place and direction (its rest converted as `anim.bone.parent.set` converts it; ruling F-123); its keyed rotation, relative to its parent, is left as it is.
    #[schemars(length(min = 1, max = 100_000))]
    child_ids: Vec<String>,
    /// The parent, or `"next"`: the closest peg or effect above the first child at its level (05 line 528).
    parent_id: String,
    /// Position among the parent's children (default: the bottom).
    #[serde(default)]
    index: Option<u32>,
    /// Keep each node's world placement at the current frame (05 line 531).
    #[serde(default)]
    keep_world: bool,
}

/// `{childIds, parentId, approximated}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AttachResult {
    child_ids: Vec<String>,
    parent_id: String,
    /// `keepWorld` could only approximate a node's placement (a shear the single skew channel cannot hold).
    approximated: bool,
}

/// The children and the parent an attach names, checked with 05's rules (the precheck and the handler share it).
fn resolve_attach(cx: &Cx, v: &AttachParams) -> Result<(Vec<Id>, Id), CommandError> {
    let doc = cx.document()?;
    let mut ids = Vec::new();
    for (i, r) in v.child_ids.iter().enumerate() {
        let id = resolve(cx, r, &format!("/childIds/{i}"))?;
        if doc.element(&id).is_some_and(|e| *e.element_type() == ElementType::EffectParameter) {
            return Err(bad(&format!("/childIds/{i}"), "parameter elements stay under their effect"));
        }
        ids.push(id);
    }
    let scene = doc.scene_of(&ids[0]).cloned();
    if ids.iter().any(|i| doc.scene_of(i).cloned() != scene) {
        return Err(bad("/childIds", "the nodes are in different scenes"));
    }
    let parent = if v.parent_id == "next" {
        next_object(doc, &ids[0]).ok_or_else(|| {
            err(
                "anim.noAttachTarget",
                "there is no peg or effect above this node at its level (attach to next object)",
                json!({ "nodeId": ids[0].as_str(), "pointer": "/parentId" }),
            )
        })?
    } else {
        resolve(cx, &v.parent_id, "/parentId")?
    };
    if doc.scene_of(&parent).cloned() != scene {
        return Err(bad("/parentId", "the parent is in another scene"));
    }
    let pe = doc.element(&parent).ok_or_else(|| internal("parent"))?;
    if !parentable(*pe.element_type()) || *pe.element_type() == ElementType::EffectParameter {
        return Err(bad(
            "/parentId",
            format!("a {} element does not take attached nodes (04 §9.2)", pe.element_type().as_str()),
        ));
    }
    let sc = scene.as_ref().and_then(|s| doc.scene(s)).ok_or_else(|| internal("scene"))?;
    // A node makes a cycle when the new parent is the node or one of its descendants, that is when the node is on the
    // parent's chain of ancestors (the parent included): the chain once, then a lookup per node (O-24: the precheck
    // runs on every availability pass with the staging selection completed in).
    let ps = h::parents(sc.tree());
    let mut chain = std::collections::BTreeSet::new();
    let mut at = Some(parent.clone());
    while let Some(c) = at {
        at = ps.get(&c).cloned().flatten();
        chain.insert(c);
    }
    for id in &ids {
        if chain.contains(id) {
            return Err(err(
                "anim.hierarchyCycle",
                "a node cannot be attached to itself or to one of its descendants",
                json!({ "nodeId": id.as_str(), "parentId": parent.as_str() }),
            ));
        }
    }
    Ok((ids, parent))
}

/// `anim.hierarchy.attach`'s precheck: the handler's own resolution (O-24).
pub(crate) fn precheck_attach(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<AttachParams>(v.clone()) else { return Ok(()) };
    if p.child_ids.is_empty() {
        return Ok(());
    }
    let (project, rev) = crate::memo::document_version(cx);
    crate::memo::memo_rev(&format!("hierarchy.attach:{project}:{v}"), rev, || resolve_attach(cx, &p).map(|_| ()))
}

#[command(
    id = "anim.hierarchy.attach",
    precheck = precheck_attach,
    kind = action,
    label = "Attach nodes",
    scopes = [edit],
    undo = "Attach",
    needs_project,
    example(title = "Attach Bob to Bob-P", params = r#"{"childIds": ["scene:\"Intro\"/element:\"Bob\""], "parentId": "scene:\"Intro\"/element:\"Bob-P\""}"#),
    example(title = "Attach the Background to the next peg above, keeping its placement", params = r#"{"childIds": ["scene:\"Intro\"/element:\"Background\""], "parentId": "next", "keepWorld": true}"#),
    gui = "the scene views' context and the Animation menu: Attach to Next Object (M6 C6.1)",
)]
pub(crate) fn anim_hierarchy_attach(cx: &mut Cx, p: AttachParams) -> Result<AttachResult, CommandError> {
    let (ids, parent) = resolve_attach(cx, &p)?;
    let frame = scene_frame(cx, None)?;
    let before = if p.keep_world { worlds(cx.document()?, &ids, frame)? } else { Vec::new() };
    let strs: Vec<String> = ids.iter().map(|i| i.as_str().to_owned()).collect();
    let mut v = json!({ "elementIds": strs, "parentId": parent.as_str() });
    if let Some(i) = p.index {
        v["index"] = json!(i);
    }
    super::element::element_parent_set(cx, params(v)?)?;
    let approximated = if p.keep_world { keep_world(cx, &before, frame)? } else { false };
    let doc = cx.document()?.clone();
    cx.set_label(format!("Attach {}", noun(&doc, &ids)));
    Ok(AttachResult { child_ids: strs, parent_id: parent.as_str().to_owned(), approximated })
}

// ----- anim.hierarchy.detach -------------------------------------------------------------------------------------------

/// `anim.hierarchy.detach` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DetachParams {
    /// The nodes to detach (each moves up one level, directly above its former parent). A bone keeps its rest place and direction (its rest converted as `anim.bone.parent.set` converts it; ruling F-123); its keyed rotation, relative to its parent, is left as it is.
    #[schemars(length(min = 1, max = 100_000))]
    node_ids: Vec<String>,
    /// Keep each node's world placement at the current frame (05 line 531).
    #[serde(default)]
    keep_world: bool,
}

/// `{nodeIds, approximated}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DetachResult {
    node_ids: Vec<String>,
    approximated: bool,
}

fn resolve_detach(cx: &Cx, v: &DetachParams) -> Result<Vec<Id>, CommandError> {
    let doc = cx.document()?;
    let mut ids = Vec::new();
    for (i, r) in v.node_ids.iter().enumerate() {
        let id = resolve(cx, r, &format!("/nodeIds/{i}"))?;
        if doc.element(&id).is_some_and(|e| *e.element_type() == ElementType::EffectParameter) {
            return Err(bad(&format!("/nodeIds/{i}"), "parameter elements stay under their effect"));
        }
        ids.push(id);
    }
    let scene = doc.scene_of(&ids[0]).cloned();
    if ids.iter().any(|i| doc.scene_of(i).cloned() != scene) {
        return Err(bad("/nodeIds", "the nodes are in different scenes"));
    }
    Ok(ids)
}

/// `anim.hierarchy.detach`'s precheck: the handler's own resolution (O-24).
pub(crate) fn precheck_detach(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<DetachParams>(v.clone()) else { return Ok(()) };
    if p.node_ids.is_empty() {
        return Ok(());
    }
    let (project, rev) = crate::memo::document_version(cx);
    crate::memo::memo_rev(&format!("hierarchy.detach:{project}:{v}"), rev, || resolve_detach(cx, &p).map(|_| ()))
}

#[command(
    id = "anim.hierarchy.detach",
    precheck = precheck_detach,
    kind = action,
    label = "Detach nodes",
    scopes = [edit],
    undo = "Detach",
    needs_project,
    example(title = "Detach Bob from its peg; Bob moves directly above it", params = r#"{"nodeIds": ["scene:\"Intro\"/element:\"Bob\""]}"#),
    gui = "the scene views' context and the Animation menu: Detach from Parent (M6 C6.1)",
)]
pub(crate) fn anim_hierarchy_detach(cx: &mut Cx, p: DetachParams) -> Result<DetachResult, CommandError> {
    let ids = resolve_detach(cx, &p)?;
    let frame = scene_frame(cx, None)?;
    let before = if p.keep_world { worlds(cx.document()?, &ids, frame)? } else { Vec::new() };
    let strs: Vec<String> = ids.iter().map(|i| i.as_str().to_owned()).collect();
    super::element::element_parent_remove(cx, params(json!({ "elementIds": strs }))?)?;
    let approximated = if p.keep_world { keep_world(cx, &before, frame)? } else { false };
    let doc = cx.document()?.clone();
    cx.set_label(format!("Detach {}", noun(&doc, &ids)));
    Ok(DetachResult { node_ids: strs, approximated })
}

// ----- anim.hierarchy.get ----------------------------------------------------------------------------------------------

/// `anim.hierarchy.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetParams {
    /// Scene (default: the current scene).
    #[serde(default)]
    scene_id: Option<String>,
    /// Only this node's subtree (the node first).
    #[serde(default)]
    root_id: Option<String>,
}

/// One node of the tree.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TreeEntry {
    id: String,
    /// The element type.
    kind: String,
    name: String,
    /// `null` at the scene's root level.
    parent_id: Option<String>,
    child_ids: Vec<String>,
}

/// `{nodes}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct GetResult {
    /// Depth-first, in Timeline order.
    nodes: Vec<TreeEntry>,
}

#[command(
    id = "anim.hierarchy.get",
    kind = query,
    label = "Get the scene's node tree",
    scopes = [read],
    needs_project,
    example(title = "The current scene's node tree", params = "{}"),
    agent_only = "the read-back of 05 §19.1 item 5; the window reads the tree through the 04 queries (timeline.rows.list, element.hierarchy.get), and a test shows the answers agree (ruling F-6)",
)]
pub(crate) fn anim_hierarchy_get(cx: &mut Cx, p: GetParams) -> Result<GetResult, CommandError> {
    let doc = cx.document()?.clone();
    let scene = match &p.scene_id {
        Some(r) => super::timing::scene_id(cx, Some(r))?,
        None => crate::camera_view::current_scene(cx)?,
    };
    let sc = doc.scene(&scene).ok_or_else(|| internal("scene"))?;
    let root = p.root_id.as_deref().map(|r| resolve(cx, r, "/rootId")).transpose()?;
    if let Some(r) = &root
        && doc.scene_of(r) != Some(&scene)
    {
        return Err(bad("/rootId", "the node is in another scene"));
    }
    let mut out = Vec::new();
    fn walk(
        doc: &Document,
        nodes: &[tt_model::entities::scene::TreeNode],
        parent: Option<&Id>,
        out: &mut Vec<TreeEntry>,
    ) {
        for n in nodes {
            let e = doc.element(&n.id);
            out.push(TreeEntry {
                id: n.id.as_str().to_owned(),
                kind: e.map(|e| e.element_type().as_str().to_owned()).unwrap_or_default(),
                name: e.map(|e| e.name().clone()).unwrap_or_default(),
                parent_id: parent.map(|p| p.as_str().to_owned()),
                child_ids: n.children.iter().map(|c| c.id.as_str().to_owned()).collect(),
            });
            walk(doc, &n.children, Some(&n.id), out);
        }
    }
    match &root {
        None => walk(&doc, sc.tree(), None, &mut out),
        Some(r) => {
            let parent = h::parents(sc.tree()).get(r).cloned().flatten();
            let node = h::find(sc.tree(), r).ok_or_else(|| internal("node"))?;
            walk(&doc, std::slice::from_ref(node), parent.as_ref(), &mut out);
        }
    }
    Ok(GetResult { nodes: out })
}

// ----- anim.hierarchy.select -------------------------------------------------------------------------------------------

/// 05 line 1246's relations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Relation {
    Parent,
    Children,
    FirstChild,
    PrevSibling,
    NextSibling,
}

/// `anim.hierarchy.select` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SelectParams {
    /// The node to start from (default: the current element).
    #[serde(default)]
    from_id: Option<String>,
    relation: Relation,
}

/// `{selectedIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SelectResult {
    selected_ids: Vec<String>,
}

/// A refusal of the 04 operation, pointing at this command's member (`fromId`).
fn repoint(mut e: CommandError) -> CommandError {
    if let Some(m) = e.details.as_object_mut()
        && m.get("pointer").and_then(Value::as_str) == Some("/elementId")
    {
        m.insert("pointer".into(), json!("/fromId"));
    }
    e
}

fn select_params(v: &SelectParams) -> Value {
    let relation = match v.relation {
        Relation::Parent => "parent",
        Relation::Children => "children",
        Relation::FirstChild => "firstChild",
        Relation::PrevSibling => "previousSibling",
        Relation::NextSibling => "nextSibling",
    };
    let mut p = json!({ "relation": relation });
    if let Some(f) = &v.from_id {
        p["elementId"] = json!(f);
    }
    p
}

/// `anim.hierarchy.select`'s precheck: `element.hierarchy.select`'s (one operation).
pub(crate) fn precheck_select(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<SelectParams>(v.clone()) else { return Ok(()) };
    super::element_read::precheck_hierarchy_select(cx, &select_params(&p)).map_err(repoint)
}

#[command(
    id = "anim.hierarchy.select",
    precheck = precheck_select,
    kind = ui,
    label = "Select in the hierarchy",
    scopes = [ui],
    needs_project,
    example(title = "Select Bob's parent", params = r#"{"fromId": "scene:\"Intro\"/element:\"Bob\"", "relation": "parent"}"#),
    gui = "the scene views' context and the Animation menu: Select Parent, Children, First Child, Previous / Next Sibling (M6 C6.1)",
)]
pub(crate) fn anim_hierarchy_select(cx: &mut Cx, p: SelectParams) -> Result<SelectResult, CommandError> {
    let r = super::element_read::element_hierarchy_select(cx, params(select_params(&p))?).map_err(repoint)?;
    let v = to_json(&r)?;
    let ids = v
        .get("selectedIds")
        .or_else(|| v.get("elementIds"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    Ok(SelectResult { selected_ids: ids })
}

// ----- anim.hierarchy.changed ------------------------------------------------------------------------------------------

/// `anim.hierarchy.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HierarchyChanged {
    scene_id: String,
    /// The nodes whose attachment or order changed.
    node_ids: Vec<String>,
}

#[command(
    id = "anim.hierarchy.changed",
    kind = event,
    label = "Hierarchy changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn anim_hierarchy_changed(
    _cx: &mut Cx,
    _p: super::common::NoParams,
) -> Result<HierarchyChanged, CommandError> {
    Err(super::common::event_not_invocable("anim.hierarchy.changed"))
}
