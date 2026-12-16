//! `fx.create` (06 §2.5, §8.1 item 2; M7 C7.2a): one or more effects with their place, children, timing, preset and
//! parameters in one undo step.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::exposure as x;
use tt_anim::hierarchy as h;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::element::ElementType;
use tt_registry::{CommandError, codes, command};

use super::element::{
    MAX_EFFECT_NAME, NewEffects, create_effects, creation_names, default_place, extent, not_parentable, scene_len,
};
use super::fx::{check_timing, slots_out};
use super::fx_block::{self, BlockSpec};
use super::fx_block_values as block;
use super::fx_params::FxType;
use super::fx_preset::{self, Preset};
use super::fx_preset_block;
use super::fx_values::{At, Frames, Fx, Reading, given, own_parameters, write, wrong_type};
use super::timing::{Budget, element, element_id, err, internal, parentable, scene_id, scene_names};
use crate::app::Mode;
use crate::cx::Cx;

fn one() -> u32 {
    1
}

/// `fx.create` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CreateParams {
    /// The effect type.
    #[serde(rename = "type")]
    ty: FxType,
    /// Name, 1 to 20 characters, unique in the scene (default: the type's default name).
    #[serde(default)]
    name: Option<String>,
    /// How many effects, 1 to 99 (`element.countOutOfRange` otherwise).
    #[serde(default = "one")]
    count: u32,
    /// The scene (default: that of the parent or the children, else the current one).
    #[serde(default)]
    scene_id: Option<String>,
    /// The element to create it under: a peg, effect, skeleton or camera.
    #[serde(default)]
    parent_id: Option<String>,
    /// Position among the parent's children, 0 the top; without a parent, at the scene's top level.
    #[serde(default)]
    index: Option<u32>,
    /// Elements to attach under the effect, in this order (with one effect only). Without `parentId` and `index` the
    /// effect goes where the first of them was. A skeleton takes drawing and image elements into its skin.
    #[serde(default)]
    child_ids: Vec<String>,
    /// First frame (default: the children's first frame, else 1).
    #[serde(default)]
    start_frame: Option<i64>,
    /// Frames of one run of its animation (default: to the children's last frame, else the scene's length).
    #[serde(default)]
    duration: Option<i64>,
    /// Runs, 1 to 999.
    #[serde(default)]
    loops: Option<i64>,
    /// Parameter values as in `fx.params.set`; a plain value stands over a preset's animation.
    #[serde(default)]
    params: Map<String, Value>,
    /// A preset to start from; of a particle effect without `blocks`, its one block's.
    #[serde(default)]
    preset_id: Option<String>,
    /// The blocks of a particle effect, one after the other from its first frame (default: one block of the type's first
    /// particle type over the whole bar, which `params` then sets).
    #[serde(default)]
    blocks: Option<Vec<BlockSpec>>,
}

/// `{effectIds, paramElementIds, warnings}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateResult {
    /// The effects, the first one current.
    effect_ids: Vec<String>,
    /// The first effect's parameter elements by slot.
    param_element_ids: BTreeMap<String, String>,
    /// The codes of the call's warnings (`fx.notVisibleInDrawingMode`).
    warnings: Vec<String>,
}

/// A checked call.
struct Plan {
    scene: Id,
    parent: Option<Id>,
    index: Option<usize>,
    children: Vec<Id>,
    names: Vec<String>,
    start: u32,
    run: u32,
    loops: u32,
    preset: Option<Preset>,
}

fn bad(pointer: &str, why: &str) -> CommandError {
    err(codes::ARG_INVALID, why, json!({ "pointer": pointer }))
}

/// The elements to attach: in one scene, none of them a parameter element or a bone, none above the new effect.
fn children(cx: &Cx, doc: &Document, p: &CreateParams) -> Result<Vec<Id>, CommandError> {
    if p.count != 1 && !p.child_ids.is_empty() {
        return Err(bad("/childIds", "`childIds` goes with one effect"));
    }
    let mut out: Vec<Id> = Vec::new();
    for (i, r) in p.child_ids.iter().enumerate() {
        let at = format!("/childIds/{i}");
        let id = element_id(cx, r, &at)?;
        let t = *element(doc, &id)?.element_type();
        if matches!(t, ElementType::EffectParameter | ElementType::Bone) {
            return Err(err(
                "fx.invalidAttachment",
                format!("a {} element stays in its own effect", t.as_str()),
                json!({ "pointer": at, "elementId": id.as_str(), "elementType": t.as_str() }),
            ));
        }
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

fn plan(cx: &Cx, p: &CreateParams) -> Result<Plan, CommandError> {
    if !(1..=99).contains(&p.count) {
        return Err(err(
            "element.countOutOfRange",
            format!("count {} is outside 1-99", p.count),
            json!({ "pointer": "/count", "count": p.count, "minimum": 1, "maximum": 99 }),
        ));
    }
    check_timing(p.ty, p.start_frame, p.duration, p.loops)?;
    if p.blocks.is_some() && !p.ty.is_particles() {
        return Err(wrong_type(p.ty, "/blocks", "only particle effects have blocks"));
    }
    if p.blocks.is_some() && !p.params.is_empty() {
        return Err(bad("/params", "with `blocks` each block has its own values"));
    }
    if !p.params.is_empty() && !p.ty.is_particles() {
        own_parameters(p.ty, None).map_err(|mut e| {
            e.details["pointer"] = json!("/params");
            e
        })?;
    }
    if p.blocks.is_some() && p.preset_id.is_some() {
        return Err(bad("/presetId", "with `blocks` each block has its own `presetId`"));
    }
    let preset = p.preset_id.as_ref().map(|r| fx_preset::for_type(cx, r, p.ty, "/presetId")).transpose()?;
    let doc = cx.document()?;
    let parent = p.parent_id.as_ref().map(|r| element_id(cx, r, "/parentId")).transpose()?;
    let children = children(cx, doc, p)?;
    let scene = match (&p.scene_id, parent.as_ref().or(children.first())) {
        (Some(s), _) => scene_id(cx, Some(s))?,
        (None, Some(e)) => doc.scene_of(e).cloned().ok_or_else(|| internal("scene"))?,
        (None, None) => scene_id(cx, None)?,
    };
    let sc = doc.scene(&scene).ok_or_else(|| internal("scene"))?;
    if parent.as_ref().is_some_and(|e| doc.scene_of(e) != Some(&scene)) {
        return Err(bad("/parentId", "the parent is in another scene"));
    }
    if children.iter().any(|e| doc.scene_of(e) != Some(&scene)) {
        return Err(bad("/childIds", "an element is in another scene"));
    }
    if let Some(pid) = &parent {
        let t = *element(doc, pid)?.element_type();
        if !parentable(t) || matches!(t, ElementType::EffectParameter | ElementType::Bone) {
            return Err(not_parentable(doc, pid));
        }
        if let Some(c) = children.iter().find(|c| h::is_within(sc.tree(), pid, c)) {
            return Err(err(
                "fx.invalidAttachment",
                "the effect's parent is one of the elements to attach, or under one",
                json!({ "pointer": "/childIds", "elementId": c.as_str(), "parentId": pid.as_str() }),
            ));
        }
    }
    let (parent, index) = match (parent, p.index, children.first()) {
        (None, None, Some(c)) => above(doc, &scene, c, p.ty.element_type())?,
        (None, None, None) => default_place(cx, doc, &scene, p.scene_id.is_some(), p.ty.element_type())?,
        (pid, i, _) => {
            let len = h::level(sc.tree(), pid.as_ref()).map_or(0, <[_]>::len);
            let i = i.unwrap_or(0) as usize;
            if i > len {
                return Err(bad("/index", &format!("`index` is 0 to {len}")));
            }
            (pid, Some(i))
        }
    };
    let taken = scene_names(doc, sc);
    let names = creation_names(p.name.as_deref(), p.ty.element_type(), &taken, p.count as usize, MAX_EFFECT_NAME)?;
    let (start, mut run, loops) = span(doc, &scene, &children, p)?;
    if let Some(specs) = &p.blocks {
        run = fx_block::laid_out(cx, specs, p.ty, start, p.duration.is_some().then_some(run))?.1;
    }
    Ok(Plan { scene, parent, index, children, names, start, run, loops, preset })
}

/// The place of an element for an effect of type `ty`: in a mask too, but beside the effect whose parameter element
/// does not take one (a skeleton's skin, a particle effect's sprites).
fn above(doc: &Document, scene: &Id, child: &Id, ty: ElementType) -> Result<(Option<Id>, Option<usize>), CommandError> {
    let sc = doc.scene(scene).ok_or_else(|| internal("scene"))?;
    let mut at = child.clone();
    if let Some(up) = super::anim_bone::parent_of(doc, child)
        && element(doc, &up)?.slot().is_some_and(|slot| !super::fx_slots::fits(slot, ty))
    {
        at = super::anim_bone::parent_of(doc, &up).unwrap_or(up);
    }
    let level = super::anim_bone::parent_of(doc, &at);
    let index = h::level_ids(sc.tree(), level.as_ref()).iter().position(|i| *i == at);
    Ok((level, index))
}

/// Start, run and loops: given, else the children's span, else the scene's (06 §2.5).
fn span(doc: &Document, scene: &Id, children: &[Id], p: &CreateParams) -> Result<(u32, u32, u32), CommandError> {
    let spans: Vec<(u32, u32)> = children.iter().filter_map(|c| extent(doc, c)).collect();
    let first = spans.iter().map(|s| s.0).min().unwrap_or(1);
    let last = spans.iter().map(|s| s.1).max().unwrap_or_else(|| scene_len(doc, scene));
    let start = p.start_frame.unwrap_or_else(|| i64::from(first));
    let run = p.duration.unwrap_or_else(|| (i64::from(last) - start + 1).max(1));
    let loops = p.loops.unwrap_or(1);
    let end = start.saturating_add(run.saturating_mul(loops)).saturating_sub(1);
    let small = |v: i64| u32::try_from(v).ok();
    match (small(start), small(run), small(loops)) {
        (Some(s), Some(r), Some(l)) if end <= x::MAX_FRAMES as i64 => Ok((s, r, l)),
        _ => Err(err(
            "cell.frameOutOfRange",
            format!("the bar would span frames {start}-{end}; bars lie within 1-{}", x::MAX_FRAMES),
            json!({ "pointer": "/duration", "start": start, "duration": run, "loops": loops }),
        )),
    }
}

/// `fx.create`'s precheck: the handler's own plan.
pub(crate) fn precheck_create(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<CreateParams>(v.clone()) else { return Ok(()) };
    plan(cx, &p).map(|_| ())
}

#[command(
    id = "fx.create",
    precheck = precheck_create,
    kind = action,
    label = "Create Effect",
    scopes = [edit],
    undo = "Create Effect",
    needs_project,
    example(title = "A Colour Transform over Bob that halves its opacity", params = r#"{"type": "colourTransform", "name": "Half", "childIds": ["scene:\"Intro\"/element:\"Bob\""], "params": {"multAlpha": 0.5}}"#),
    example(title = "A Shake from frame 5 with the medium preset", params = r#"{"type": "shake", "startFrame": 5, "presetId": "builtin.shake.medium"}"#),
    example(title = "A Blur that clears over twelve frames", params = r#"{"type": "blur", "params": {"radius": {"keyframes": [{"frame": 1, "value": 20}, {"frame": 12, "value": 0}]}}}"#),
    gui = "Element menu: Add an effect; the Timeline's add control; the Exposure Sheet's context menu (06 §2.5; M7 C7.2b)",
)]
pub(crate) fn fx_create(cx: &mut Cx, p: CreateParams) -> Result<CreateResult, CommandError> {
    let plan = plan(cx, &p)?;
    let mut budget = Budget::new("creating effects");
    if p.ty == FxType::Skeleton {
        cx.set_label("Add Skeleton");
    }
    let new = NewEffects {
        element_type: p.ty.element_type(),
        names: &plan.names,
        scene: &plan.scene,
        parent: plan.parent.as_ref(),
        index: plan.index,
        bar: (plan.start, plan.run.saturating_mul(plan.loops)),
        loops: plan.loops,
    };
    let ids = create_effects(cx, &new, &mut budget)?;
    let first = ids.first().cloned().ok_or_else(|| internal("no effect created"))?;
    attach(cx, p.ty, &first, &plan.children)?;
    for id in ids.iter().filter(|_| p.ty.is_particles()) {
        set_blocks(cx, &p, plan.preset.as_ref(), id, plan.start, &mut budget)?;
    }
    for id in ids.iter().filter(|_| !p.ty.params().is_empty()) {
        if plan.preset.is_none() && p.params.is_empty() {
            continue;
        }
        let fx = Fx::of(cx, id.clone(), p.ty, &mut budget)?;
        let how = Reading { frames: Frames::Scene, clamp: false, pointer: "/params" };
        let own = given(&fx, &p.params, &how, &mut Vec::new(), &mut budget)?;
        // What the call gives a parameter stands in place of what the preset does.
        let mut all = match &plan.preset {
            Some(preset) => fx_preset::gives(&fx, preset, &mut budget)?,
            None => Vec::new(),
        };
        all.retain(|(p, _)| !own.iter().any(|(q, _)| q == p));
        all.extend(own);
        write(cx, &fx, &all, At::Whole)?;
    }
    let effect_ids: Vec<String> = ids.iter().map(|i| i.as_str().to_owned()).collect();
    if cx.ui().mode() == Mode::Drawing {
        cx.warn(
            "fx.notVisibleInDrawingMode",
            "effects are seen and edited in scene-planning mode only; switch to it with app.mode.set",
            effect_ids.clone(),
        );
    }
    let doc = cx.document()?;
    let sc = doc.scene(&plan.scene).ok_or_else(|| internal("scene"))?;
    let node = h::find(sc.tree(), &first).ok_or_else(|| internal("tree node"))?;
    let mut param_element_ids = BTreeMap::new();
    for s in slots_out(doc, node) {
        param_element_ids.insert(super::fx_slots::slot_name(s.slot).to_owned(), s.element_id);
    }
    let warnings = cx.peek_warnings().into_iter().map(|w| w.code).collect();
    Ok(CreateResult { effect_ids, param_element_ids, warnings })
}

/// Gives a new particle effect the blocks of the call, or its one block the call's values.
fn set_blocks(
    cx: &mut Cx,
    p: &CreateParams,
    preset: Option<&Preset>,
    effect: &Id,
    start: u32,
    budget: &mut Budget,
) -> Result<(), CommandError> {
    if let Some(specs) = &p.blocks {
        let blocks = fx_block::from_specs(cx, specs, p.ty, start, budget)?;
        return fx_block::store(cx, effect, &blocks);
    }
    let mut at = block::At::find(cx, effect.as_str(), None, Some(i64::from(start)))?;
    if let Some(preset) = preset {
        fx_preset_block::put(at.open.block_mut()?, preset)?;
        let g = block::given(at.open.block()?, p.ty, &p.params, "/params", false, &mut Vec::new(), budget)?;
        block::settle(&mut at, &g)?;
    }
    fx_preset_block::install_all(cx, &at.open.blocks)?;
    if preset.is_some() {
        return fx_block::store(cx, effect, &at.open.blocks);
    }
    if p.params.is_empty() {
        return Ok(());
    }
    let how = block::Where::Frame(start);
    let g = block::given(at.open.block()?, p.ty, &p.params, "/params", false, &mut Vec::new(), budget)?;
    block::set(cx, &mut at, &g, how, false, &mut Vec::new()).map(|_| ())
}

/// Attaches the children to the new effect; a skeleton's drawing and image elements go into its skin, as
/// `anim.skeleton.create` puts them (06 §2.4).
fn attach(cx: &mut Cx, ty: FxType, effect: &Id, children: &[Id]) -> Result<(), CommandError> {
    let doc = cx.document()?.clone();
    let skin = |id: &Id| {
        ty == FxType::Skeleton
            && doc.element(id).is_some_and(|e| matches!(*e.element_type(), ElementType::Drawing | ElementType::Image))
    };
    let (skins, others): (Vec<Id>, Vec<Id>) = children.iter().cloned().partition(skin);
    if !others.is_empty() {
        super::element::tree_move(cx, &others, Some(effect), None)?;
    }
    if !skins.is_empty() {
        super::anim_bone::skin_add(cx, effect, &skins)?;
    }
    Ok(())
}
