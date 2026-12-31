//! Parameter elements, the display of their Timeline rows, and the all-effects switch (06 §2.3, §2.8, §2.9; M7 C7.2a).
//!
//! The rows' display is the one state `timeline.effectParameterRows.set` writes, and the switch the one the interactive
//! views and drafts read: each has two ways in and one answer (ruling E-4).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_anim::hierarchy as h;
use tt_model::Id;
use tt_model::entities::element::{ElementType, ParamSlot};
use tt_model::entities::scene::TreeNode;
use tt_registry::{CommandError, codes, command};

use super::common::{NoParams, event_not_invocable};
use super::fx::{SlotOut, precheck_effect, slots_out};
use super::fx_params::FxType;
use super::fx_values::effect_id;
use super::timing::{Budget, element, element_id, err, internal, parentable, scene_id, scene_of};
use crate::cx::Cx;

/// The most elements one call attaches or detaches.
const MAX_ELEMENTS: usize = 10_000;

/// A parameter slot as the commands name it.
pub(crate) const fn slot_name(s: ParamSlot) -> &'static str {
    match s {
        ParamSlot::Mask => "mask",
        ParamSlot::Sprites => "sprites",
        ParamSlot::Bones => "bones",
        ParamSlot::Skin => "skin",
    }
}

/// Whether an element of type `t` goes into a slot (06 §2.3): a mask takes what has a picture or holds such elements.
pub(crate) fn fits(slot: ParamSlot, t: ElementType) -> bool {
    match slot {
        ParamSlot::Mask => {
            matches!(t, ElementType::Drawing | ElementType::Image | ElementType::Media | ElementType::Peg)
                || t.is_effect()
        }
        ParamSlot::Sprites | ParamSlot::Skin => matches!(t, ElementType::Drawing | ElementType::Image),
        ParamSlot::Bones => matches!(t, ElementType::Bone),
    }
}

// ----- fx.paramElement.list -----------------------------------------------------------------------------------------

/// `fx.paramElement.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SlotListParams {
    /// The effect.
    effect_id: String,
}

/// `{slots}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SlotList {
    /// The effect's parameter elements (empty for a type with none).
    slots: Vec<SlotOut>,
}

/// An effect's parameter elements.
fn slots_of(cx: &Cx, effect: &Id) -> Result<Vec<SlotOut>, CommandError> {
    let doc = cx.document()?;
    let sc = scene_of(doc, effect)?;
    let node = h::find(sc.tree(), effect).ok_or_else(|| internal("tree node"))?;
    Ok(slots_out(doc, node))
}

#[command(
    id = "fx.paramElement.list",
    precheck = precheck_effect,
    kind = query,
    label = "List an effect's parameter elements and the elements attached to each",
    scopes = [read],
    needs_project,
    example(title = "The bones and skin of the Rig", params = r#"{"effectId": "scene:\"Intro\"/element:\"Rig\""}"#),
    agent_only = "agents check a mask or a sprite set (06 §8.1 item 1); the window reads fx.get and the Timeline's rows",
)]
pub(crate) fn fx_param_element_list(cx: &mut Cx, p: SlotListParams) -> Result<SlotList, CommandError> {
    let (effect, _) = effect_id(cx, &p.effect_id, "/effectId")?;
    Ok(SlotList { slots: slots_of(cx, &effect)? })
}

// ----- fx.paramElement.add / .remove --------------------------------------------------------------------------------

/// The slot a call names: the effect, its type, and the parameter element.
fn slot(cx: &Cx, effect: &str, slot: ParamSlot) -> Result<(Id, FxType, SlotOut), CommandError> {
    let (id, ty) = effect_id(cx, effect, "/effectId")?;
    let found = slots_of(cx, &id)?.into_iter().find(|s| s.slot == slot).ok_or_else(|| {
        err(
            "fx.slotNotFound",
            format!("a {} effect has no `{}` parameter element", ty.as_str(), slot_name(slot)),
            json!({ "pointer": "/slot", "slot": slot_name(slot), "effectType": ty.as_str(),
                    "slots": ty.slots().iter().map(|s| slot_name(*s)).collect::<Vec<_>>() }),
        )
    })?;
    Ok((id, ty, found))
}

fn misfit(pointer: &str, id: &Id, why: String) -> CommandError {
    err("fx.invalidAttachment", why, json!({ "pointer": pointer, "elementId": id.as_str() }))
}

/// The elements a call names, each once.
fn named(cx: &Cx, given: &[String]) -> Result<Vec<Id>, CommandError> {
    if given.is_empty() || given.len() > MAX_ELEMENTS {
        return Err(err(
            codes::ARG_INVALID,
            format!("name 1 to {MAX_ELEMENTS} elements"),
            json!({ "pointer": "/elementIds", "maximum": MAX_ELEMENTS }),
        ));
    }
    let mut out: Vec<Id> = Vec::new();
    for (i, r) in given.iter().enumerate() {
        let id = element_id(cx, r, &format!("/elementIds/{i}"))?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

/// `fx.paramElement.add` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SlotAddParams {
    /// The effect.
    effect_id: String,
    /// The parameter element: `mask` takes drawings, images, media, pegs and effects; `sprites` and `skin` drawings and
    /// images; `bones` bones of the same skeleton, which become root bones.
    slot: ParamSlot,
    /// The elements, in the order they take.
    #[schemars(length(min = 1, max = 10_000))]
    element_ids: Vec<String>,
    /// Their place among the elements attached, 0 the top (default: the bottom).
    #[serde(default)]
    index: Option<u32>,
}

/// `{attachedIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Attached {
    /// The elements of the call, attached now.
    attached_ids: Vec<String>,
}

fn plan_add(cx: &Cx, p: &SlotAddParams) -> Result<(Id, Id, Vec<Id>), CommandError> {
    let (effect, _, to) = slot(cx, &p.effect_id, p.slot)?;
    let target = Id::parse(&to.element_id)?;
    let doc = cx.document()?;
    let sc = scene_of(doc, &effect)?;
    let ids = named(cx, &p.element_ids)?;
    for id in &ids {
        let t = *element(doc, id)?.element_type();
        if !fits(p.slot, t) {
            let why = format!("a {} element does not go into `{}`", t.as_str(), slot_name(p.slot));
            return Err(misfit("/elementIds", id, why));
        }
        if doc.scene_of(id) != Some(sc.id()) {
            return Err(misfit("/elementIds", id, "the element is in another scene".to_owned()));
        }
        if h::is_within(sc.tree(), &target, id) {
            return Err(misfit("/elementIds", id, "the effect is this element, or under it".to_owned()));
        }
        if p.slot == ParamSlot::Bones && super::anim_bone::skeleton_of_bone(doc, id).as_ref() != Some(&effect) {
            return Err(misfit("/elementIds", id, "a bone stays in its own skeleton".to_owned()));
        }
    }
    let others = to.attached_ids.iter().filter(|a| !ids.iter().any(|i| i.as_str() == a.as_str())).count();
    if p.index.is_some_and(|i| i as usize > others) {
        return Err(err(
            codes::ARG_INVALID,
            format!("`index` is 0 to {others}"),
            json!({ "pointer": "/index", "maximum": others }),
        ));
    }
    Ok((effect, target, ids))
}

/// `fx.paramElement.add`'s precheck: the handler's own plan.
pub(crate) fn precheck_add(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<SlotAddParams>(v.clone()) else { return Ok(()) };
    plan_add(cx, &p).map(|_| ())
}

#[command(
    id = "fx.paramElement.add",
    precheck = precheck_add,
    kind = action,
    label = "Attach elements to a parameter slot",
    scopes = [edit],
    undo = "Attach elements to a parameter slot",
    needs_project,
    example(title = "Bob into the skin of the Rig", params = r#"{"effectId": "scene:\"Intro\"/element:\"Rig\"", "slot": "skin", "elementIds": ["scene:\"Intro\"/element:\"Bob\""]}"#),
    gui = "the Timeline: drop rows on a parameter element's row (06 §8.1 item 4; M7 C7.2b)",
)]
pub(crate) fn fx_param_element_add(cx: &mut Cx, p: SlotAddParams) -> Result<Attached, CommandError> {
    let (effect, target, ids) = plan_add(cx, &p)?;
    let mut budget = Budget::new("attaching elements");
    budget.spend(h::count(scene_of(cx.document()?, &effect)?.tree()).saturating_mul(ids.len().saturating_add(1)))?;
    let index = p.index.map(|i| i as usize);
    match p.slot {
        // A skeleton's groups are filled by their own commands' rules, then put in order.
        ParamSlot::Skin => super::anim_bone::skin_add(cx, &effect, &ids)?,
        ParamSlot::Bones => super::anim_bone::make_roots(cx, &effect, &ids)?,
        ParamSlot::Mask | ParamSlot::Sprites => super::element::tree_move(cx, &ids, Some(&target), index)?,
    }
    if index.is_some() && matches!(p.slot, ParamSlot::Skin | ParamSlot::Bones) {
        super::element::tree_move(cx, &ids, Some(&target), index)?;
    }
    Ok(Attached { attached_ids: ids.iter().map(|i| i.as_str().to_owned()).collect() })
}

/// `fx.paramElement.remove` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SlotRemoveParams {
    /// The effect.
    effect_id: String,
    /// The parameter element. Bones stay in their skeleton: `anim.bone.delete` removes them.
    slot: ParamSlot,
    /// Elements attached to it.
    #[schemars(length(min = 1, max = 10_000))]
    element_ids: Vec<String>,
    /// The peg, effect, skeleton or camera they go under, at the bottom (default: directly above the effect, at its
    /// level).
    #[serde(default)]
    new_parent_id: Option<String>,
}

/// `{detachedIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Detached {
    /// The elements detached.
    detached_ids: Vec<String>,
}

fn plan_remove(cx: &Cx, p: &SlotRemoveParams) -> Result<(Id, Vec<Id>, Option<Id>), CommandError> {
    let (effect, _, from) = slot(cx, &p.effect_id, p.slot)?;
    let doc = cx.document()?;
    let sc = scene_of(doc, &effect)?;
    let ids = named(cx, &p.element_ids)?;
    let parent = p.new_parent_id.as_ref().map(|r| element_id(cx, r, "/newParentId")).transpose()?;
    for id in &ids {
        if !from.attached_ids.iter().any(|a| a == id.as_str()) {
            let why = format!("the element is not attached to `{}`", slot_name(p.slot));
            return Err(misfit("/elementIds", id, why));
        }
        if p.slot == ParamSlot::Bones {
            let why = "a bone has no place outside its skeleton; anim.bone.delete removes it".to_owned();
            return Err(misfit("/elementIds", id, why));
        }
        if parent.as_ref().is_some_and(|to| h::is_within(sc.tree(), to, id)) {
            return Err(misfit("/newParentId", id, "the new parent is this element, or under it".to_owned()));
        }
    }
    if let Some(to) = &parent {
        let t = *element(doc, to)?.element_type();
        if !parentable(t) || matches!(t, ElementType::EffectParameter | ElementType::Bone) {
            return Err(super::element::not_parentable(doc, to));
        }
        if doc.scene_of(to) != Some(sc.id()) {
            return Err(misfit("/newParentId", to, "the new parent is in another scene".to_owned()));
        }
    }
    Ok((effect, ids, parent))
}

/// `fx.paramElement.remove`'s precheck: the handler's own plan.
pub(crate) fn precheck_remove(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<SlotRemoveParams>(v.clone()) else { return Ok(()) };
    plan_remove(cx, &p).map(|_| ())
}

#[command(
    id = "fx.paramElement.remove",
    precheck = precheck_remove,
    kind = action,
    label = "Detach elements from a parameter slot",
    scopes = [edit],
    undo = "Detach elements from a parameter slot",
    needs_project,
    example(title = "The Shape out of the mask of the Window effect", params = r#"{"effectId": "scene:\"Intro\"/element:\"Window\"", "slot": "mask", "elementIds": ["scene:\"Intro\"/element:\"Shape\""]}"#),
    gui = "the Timeline: drag a row out of a parameter element (06 §8.1 item 4; M7 C7.2b)",
)]
pub(crate) fn fx_param_element_remove(cx: &mut Cx, p: SlotRemoveParams) -> Result<Detached, CommandError> {
    let (effect, ids, parent) = plan_remove(cx, &p)?;
    let doc = cx.document()?.clone();
    let sc = scene_of(&doc, &effect)?;
    let mut budget = Budget::new("detaching elements");
    budget.spend(h::count(sc.tree()).saturating_mul(ids.len().saturating_add(1)))?;
    if p.slot == ParamSlot::Skin {
        // A skin element keeps its place on screen, whatever it goes under.
        super::anim_bone::skin_remove(cx, &effect, &ids)?;
    }
    match &parent {
        Some(to) => super::element::tree_move(cx, &ids, Some(to), None)?,
        None => {
            let level = super::anim_bone::parent_of(&doc, &effect);
            let at = h::level_ids(sc.tree(), level.as_ref()).iter().position(|i| *i == effect);
            super::element::tree_move(cx, &ids, level.as_ref(), at)?;
        }
    }
    Ok(Detached { detached_ids: ids.iter().map(|i| i.as_str().to_owned()).collect() })
}

// ----- fx.paramRows.set / .get --------------------------------------------------------------------------------------

/// Which effects a call is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RowScope {
    /// The ones named, else the selected ones.
    #[default]
    Effects,
    /// Every effect of the scene, and the ones made later.
    All,
}

/// `fx.paramRows.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RowsSetParams {
    /// Which effects.
    #[serde(default)]
    scope: RowScope,
    /// With `effects`: the effects (default: the selected rows' effects with parameter elements).
    #[serde(default)]
    effect_ids: Option<Vec<String>>,
    /// Shown or hidden. The effects act alike either way.
    visible: bool,
}

/// `{changedEffectIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RowsSet {
    /// The effects whose rows changed.
    changed_effect_ids: Vec<String>,
}

/// The effects of a scene that have parameter elements, in Timeline order.
fn with_rows(cx: &Cx, scene: &Id) -> Result<Vec<Id>, CommandError> {
    let doc = cx.document()?;
    let sc = doc.scene(scene).ok_or_else(|| internal("scene"))?;
    let mut budget = Budget::new("listing parameter rows");
    budget.spend(h::count(sc.tree()))?;
    let mut out = Vec::new();
    let mut stack: Vec<&TreeNode> = sc.tree().iter().rev().collect();
    while let Some(n) = stack.pop() {
        stack.extend(n.children.iter().rev());
        if FxType::of(*element(doc, &n.id)?.element_type()).is_some_and(|t| !t.slots().is_empty()) {
            out.push(n.id.clone());
        }
    }
    Ok(out)
}

/// Whether an effect's parameter rows are shown.
fn rows_shown(cx: &Cx, effect: &Id) -> bool {
    let t = &cx.session().timeline;
    t.parameter_rows.get(effect.as_str()).copied().unwrap_or(!t.parameter_rows_hidden)
}

/// The effects a call with the scope `effects` is for.
fn row_targets(cx: &Cx, given: Option<&[String]>) -> Result<Vec<Id>, CommandError> {
    let none = |pointer: &str, id: Option<&Id>| {
        err(
            "fx.noParameterElements",
            "no effect with parameter elements is named or selected",
            json!({ "pointer": pointer, "effectId": id.map(Id::as_str) }),
        )
    };
    if let Some(list) = given {
        if list.is_empty() {
            return Err(none("/effectIds", None));
        }
        return list
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let at = format!("/effectIds/{i}");
                let (id, ty) = effect_id(cx, r, &at)?;
                if ty.slots().is_empty() { Err(none(&at, Some(&id))) } else { Ok(id) }
            })
            .collect();
    }
    let doc = cx.document()?;
    let selected = super::element::targets(cx, None).unwrap_or_default();
    let has =
        |id: &Id| doc.element(id).and_then(|e| FxType::of(*e.element_type())).is_some_and(|t| !t.slots().is_empty());
    let out: Vec<Id> = selected.into_iter().filter(has).collect();
    if out.is_empty() { Err(none("/effectIds", None)) } else { Ok(out) }
}

/// `fx.paramRows.set`'s precheck: its effects have parameter elements.
pub(crate) fn precheck_rows(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    if v.get("scope").and_then(Value::as_str) == Some("all") {
        return Ok(());
    }
    let given: Option<Vec<String>> = v.get("effectIds").and_then(|l| serde_json::from_value(l.clone()).ok());
    row_targets(cx, given.as_deref()).map(|_| ())
}

#[command(
    id = "fx.paramRows.set",
    precheck = precheck_rows,
    kind = ui,
    label = "Show or hide parameter rows in the Timeline for given effects or all effects",
    scopes = [ui],
    needs_project,
    example(title = "Hide the Rig's bone and skin rows", params = r#"{"effectIds": ["scene:\"Intro\"/element:\"Rig\""], "visible": false}"#),
    example(title = "Show every effect's rows", params = r#"{"scope": "all", "visible": true}"#),
    agent_only = "agents name several effects in one call (06 §2.8); the Timeline's menus use timeline.effectParameterRows.set on the same state",
)]
pub(crate) fn fx_param_rows_set(cx: &mut Cx, p: RowsSetParams) -> Result<RowsSet, CommandError> {
    let ids = match p.scope {
        RowScope::All if p.effect_ids.is_some() => {
            return Err(err(
                codes::ARG_INVALID,
                "`effectIds` goes with the scope `effects`",
                json!({ "pointer": "/effectIds" }),
            ));
        }
        RowScope::All => with_rows(cx, &scene_id(cx, None)?)?,
        RowScope::Effects => row_targets(cx, p.effect_ids.as_deref())?,
    };
    let changed: Vec<String> =
        ids.iter().filter(|i| rows_shown(cx, i) != p.visible).map(|i| i.as_str().to_owned()).collect();
    let t = &mut cx.session_mut().timeline;
    if p.scope == RowScope::All {
        t.parameter_rows.clear();
        t.parameter_rows_hidden = !p.visible;
    } else {
        for id in &ids {
            t.parameter_rows.insert(id.as_str().to_owned(), p.visible);
        }
    }
    Ok(RowsSet { changed_effect_ids: changed })
}

/// `fx.paramRows.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RowsGetParams {
    /// The scene (default: the current one).
    #[serde(default)]
    scene_id: Option<String>,
}

/// One effect's rows.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RowState {
    /// The effect.
    effect_id: String,
    /// Whether its parameter rows are listed in the Timeline.
    visible: bool,
}

/// `{effects}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct RowsGet {
    /// The scene's effects that have parameter elements, in Timeline order.
    effects: Vec<RowState>,
}

#[command(
    id = "fx.paramRows.get",
    kind = query,
    label = "Parameter-row visibility per effect",
    scopes = [read],
    needs_project,
    example(title = "The rows of the Intro scene's effects", params = r#"{"sceneId": "scene:\"Intro\""}"#),
    agent_only = "agents read the state fx.paramRows.set writes (06 §2.8); the window reads it with timeline.rows.list",
)]
pub(crate) fn fx_param_rows_get(cx: &mut Cx, p: RowsGetParams) -> Result<RowsGet, CommandError> {
    let scene = scene_id(cx, p.scene_id.as_deref())?;
    let state = |id: Id| RowState { effect_id: id.as_str().to_owned(), visible: rows_shown(cx, &id) };
    Ok(RowsGet { effects: with_rows(cx, &scene)?.into_iter().map(state).collect() })
}

// ----- fx.allEffects.* ----------------------------------------------------------------------------------------------

/// `{enabled}`.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AllEffects {
    /// Whether the interactive views draw effects. Previews, final renders and exports always do.
    enabled: bool,
}

#[command(
    id = "fx.allEffects.set",
    kind = toggle,
    label = "Enable or disable effect display in interactive views",
    scopes = [ui],
    needs_project,
    example(title = "Draw the scene without its effects", params = r#"{"enabled": false}"#),
    gui = "View > Staging Display: All Effects; the Camera view's toolbar (06 §2.9; M7 C7.2b)",
)]
pub(crate) fn fx_all_effects_set(cx: &mut Cx, p: AllEffects) -> Result<AllEffects, CommandError> {
    if super::anim_display::effects_shown(cx) != p.enabled {
        super::anim_display::show_effects(cx, p.enabled);
        cx.emit("fx.allEffects.changed", json!({ "enabled": p.enabled }));
    }
    Ok(p)
}

#[command(
    id = "fx.allEffects.get",
    kind = query,
    label = "Current all-effects display state",
    scopes = [read],
    needs_project,
    example(title = "Whether the views draw effects", params = "{}"),
    agent_only = "agents read the switch alone (06 §2.9); the window reads it with anim.display.get",
)]
pub(crate) fn fx_all_effects_get(cx: &mut Cx, _p: NoParams) -> Result<AllEffects, CommandError> {
    Ok(AllEffects { enabled: super::anim_display::effects_shown(cx) })
}

#[command(
    id = "fx.allEffects.changed",
    kind = event,
    label = "All-effects display switch changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn fx_all_effects_changed(_cx: &mut Cx, _p: NoParams) -> Result<AllEffects, CommandError> {
    Err(event_not_invocable("fx.allEffects.changed"))
}
