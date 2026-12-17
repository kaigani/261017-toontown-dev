//! Effects: reading them, their parameters, keyframes and timing (06 §2, §3, §8; M7 C7.2a). Creating one is in
//! [`super::fx_create`], parameter elements and display switches in [`super::fx_slots`], presets in
//! [`super::fx_preset`], the parameter table in [`super::fx_params`] and the storing of values in [`super::fx_values`].

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::matrix::Mat4;
use tt_anim::num::{atan_deg, tan_deg, tidy};
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::channel::CurveType;
use tt_model::entities::effect::{AxesTransform, DropShadowParams, ShakeParams};
use tt_model::entities::element::{Element, ElementType, ParamSlot};
use tt_model::entities::scene::TreeNode;
use tt_model::value::Point2;
use tt_registry::{CommandError, codes, command};

use super::anim_common::{ChannelEdit, eval_error, evaluator, frame_of};
use super::fx_block::BlockOut;
use super::fx_block_values as block;
use super::fx_params::{BLOCK_VALUES, FxType, Param, check_axes};
use super::fx_values::{At, Frames, Fx, Given, Reading, effect_id, given, own_parameters, store, write, wrong_type};
use super::render_tree::{Look, in_span, look, shadow_map, shift_above};
use super::timing::{Budget, element, element_id, err, internal, scene_id, scene_of};
use crate::cx::Cx;

/// The most runs of an effect (06 §2.6).
pub(crate) const MAX_LOOPS: i64 = 999;
/// The frames a bar may lie in.
pub(crate) const FRAMES: (i64, i64) = (1, 100_000);

// ----- fx.list ------------------------------------------------------------------------------------------------------

/// `fx.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListParams {
    /// The scene (default: the current one).
    #[serde(default)]
    scene_id: Option<String>,
    /// Only this type.
    #[serde(default, rename = "type")]
    ty: Option<FxType>,
    /// Only the effects somewhere under this element.
    #[serde(default)]
    under_element_id: Option<String>,
}

/// One effect of `fx.list`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ListedEffect {
    /// The effect.
    id: String,
    /// Its name.
    name: String,
    /// Its type.
    #[serde(rename = "type")]
    ty: FxType,
    /// The element it is under (`null` at the top level).
    parent_id: Option<String>,
    /// First frame.
    start_frame: u32,
    /// Frames of one run of its animation; the bar is `duration × loops`.
    duration: u32,
    /// Runs.
    loops: u32,
    /// Whether a parameter has a keyframe.
    animated: bool,
    /// Its parameter elements.
    param_element_ids: Vec<String>,
}

/// `{effects}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ListResult {
    /// The effects in Timeline order.
    effects: Vec<ListedEffect>,
}

/// One run of an effect's animation, in frames.
pub(crate) fn run_length(e: &Element) -> u32 {
    tt_anim::timing::cycle_length(e, e.duration().unwrap_or(1))
}

/// The parameter elements of an effect's tree node, as `(slot, node)`.
pub(crate) fn slot_nodes<'a>(doc: &Document, node: &'a TreeNode) -> Vec<(ParamSlot, &'a TreeNode)> {
    node.children
        .iter()
        .filter_map(|c| {
            let e = doc.element(&c.id).filter(|e| *e.element_type() == ElementType::EffectParameter)?;
            Some(((*e.slot())?, c))
        })
        .collect()
}

#[command(
    id = "fx.list",
    kind = query,
    label = "List effects",
    scopes = [read],
    needs_project,
    example(title = "The effects of the Intro scene", params = r#"{"sceneId": "scene:\"Intro\""}"#),
    example(title = "Only its Colour Transforms", params = r#"{"sceneId": "scene:\"Intro\"", "type": "colourTransform"}"#),
    agent_only = "agents survey a scene's effects (06 §8.1 item 9); the Timeline reads its rows with timeline.rows.list",
)]
pub(crate) fn fx_list(cx: &mut Cx, p: ListParams) -> Result<ListResult, CommandError> {
    let under = p.under_element_id.as_ref().map(|r| element_id(cx, r, "/underElementId")).transpose()?;
    let doc = cx.document()?.clone();
    let scene = match (&p.scene_id, under.as_ref().and_then(|u| doc.scene_of(u))) {
        (None, Some(s)) => s.clone(),
        (s, _) => scene_id(cx, s.as_deref())?,
    };
    let sc = doc.scene(&scene).ok_or_else(|| internal("scene"))?;
    let mut budget = Budget::new("listing effects");
    budget.spend(tt_anim::hierarchy::count(sc.tree()))?;
    let mut effects = Vec::new();
    let mut stack: Vec<(&TreeNode, Option<&Id>, bool)> =
        sc.tree().iter().rev().map(|n| (n, None, under.is_none())).collect();
    while let Some((n, parent, listed)) = stack.pop() {
        let inside = listed || under.as_ref() == Some(&n.id);
        stack.extend(n.children.iter().rev().map(|c| (c, Some(&n.id), inside)));
        let e = element(&doc, &n.id)?;
        let Some(ty) = FxType::of(*e.element_type()).filter(|t| listed && p.ty.is_none_or(|w| w == *t)) else {
            continue;
        };
        effects.push(ListedEffect {
            id: n.id.as_str().to_owned(),
            name: e.name().clone(),
            ty,
            parent_id: parent.map(|i| i.as_str().to_owned()),
            start_frame: e.start().unwrap_or(1),
            duration: run_length(e),
            loops: (*e.loops()).max(1),
            animated: e.channels().as_ref().is_some_and(|c| !c.is_empty())
                || super::fx_blocks::Blocks::read(e.blocks().as_ref())?.list.iter().any(|b| !b.keyed().is_empty()),
            param_element_ids: slot_nodes(&doc, n).iter().map(|(_, c)| c.id.as_str().to_owned()).collect(),
        });
    }
    Ok(ListResult { effects })
}

// ----- fx.get -------------------------------------------------------------------------------------------------------

/// `fx.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetParams {
    /// The effect.
    effect_id: String,
    /// Include the stored curve of each animated parameter.
    #[serde(default)]
    include_curves: bool,
}

/// A keyframe of one parameter.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ParamKey {
    /// Scene frame, in the first run.
    frame: i64,
    /// Its value.
    value: Value,
    /// The way to the next keyframe: an easing's name, or `curve` for handles set in the function editor.
    interpolation: String,
}

/// An animatable parameter: a constant, or its keyframes.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Dynamic {
    /// The same at every frame.
    Constant {
        /// The value.
        value: Value,
    },
    /// Animated.
    Keyframes {
        /// In order.
        keyframes: Vec<ParamKey>,
    },
}

/// A parameter element with what is attached to it.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SlotOut {
    /// What it is for.
    pub slot: ParamSlot,
    /// The parameter element.
    pub element_id: String,
    /// The elements attached to it, in Timeline order.
    pub attached_ids: Vec<String>,
}

/// An effect (06 §8.3).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EffectOut {
    /// The effect.
    id: String,
    /// Its name.
    name: String,
    /// Its type.
    #[serde(rename = "type")]
    ty: FxType,
    /// The scene it is in.
    scene_id: String,
    /// The element it is under (`null` at the top level).
    parent_id: Option<String>,
    /// First frame.
    start_frame: u32,
    /// Frames of one run of its animation; the bar is `duration × loops`.
    duration: u32,
    /// Runs.
    loops: u32,
    /// Shown in the scene.
    visible: bool,
    /// Locked.
    locked: bool,
    /// Its rows folded in the Timeline.
    collapsed: bool,
    /// Whether a parameter has a keyframe.
    animated: bool,
    /// Whether the elements under it are made one picture before it acts.
    compositing: bool,
    /// The values of the parameters that take no keyframes.
    #[serde(rename = "static")]
    fixed: Map<String, Value>,
    /// The parameters that do.
    dynamic: BTreeMap<String, Dynamic>,
    /// Its parameter elements.
    slots: Vec<SlotOut>,
    /// A particle effect's blocks; `null` for every other type.
    blocks: Option<Vec<BlockOut>>,
    /// With `includeCurves`: the stored channel of each animated parameter, its keys in local frames.
    #[serde(skip_serializing_if = "Option::is_none")]
    curves: Option<Map<String, Value>>,
}

/// The interpolation name of a stored key.
fn interpolation(channel: &Value, key: &Value) -> String {
    if key.get("constantSegment") == Some(&json!(true)) {
        return "constant".to_owned();
    }
    if channel.get("curveType") == Some(&json!(CurveType::Spline)) {
        return "curve".to_owned();
    }
    key.get("easing").and_then(Value::as_str).unwrap_or("curve").to_owned()
}

/// A parameter as `fx.get` gives it.
fn dynamic(fx: &Fx, edit: &ChannelEdit, p: &Param) -> Dynamic {
    let channel = edit.channel_json(p.name).unwrap_or(Value::Null);
    let keyframes: Vec<ParamKey> = channel
        .get("keys")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|k| {
            Some(ParamKey {
                frame: fx.scene_frame(frame_of(k)?),
                value: p.number(k.get("value")?.as_f64()?),
                interpolation: interpolation(&channel, k),
            })
        })
        .collect();
    if keyframes.is_empty() {
        Dynamic::Constant { value: fx.constants.get(p.name).cloned().unwrap_or(Value::Null) }
    } else {
        Dynamic::Keyframes { keyframes }
    }
}

#[command(
    id = "fx.get",
    precheck = precheck_effect,
    kind = query,
    label = "Read an effect",
    scopes = [read],
    needs_project,
    example(title = "Everything about the Fade effect", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\""}"#),
    gui = "Properties: an effect's page (06 §2.11; M7 C7.2b)",
)]
pub(crate) fn fx_get(cx: &mut Cx, p: GetParams) -> Result<EffectOut, CommandError> {
    let mut budget = Budget::new("reading an effect");
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    let (doc, e) = (&fx.doc, fx.element()?);
    let edit = ChannelEdit::read(doc, &fx.id)?;
    let sc = scene_of(doc, &fx.id)?;
    let node = tt_anim::hierarchy::find(sc.tree(), &fx.id).ok_or_else(|| internal("tree node"))?;
    let curves = p
        .include_curves
        .then(|| edit.names().into_iter().filter_map(|n| edit.channel_json(&n).map(|c| (n, c))).collect::<Map<_, _>>());
    let blocks = match e.blocks() {
        Some(_) => {
            let b = super::fx_blocks::Blocks::read(e.blocks().as_ref())?;
            Some(b.list.iter().enumerate().map(|(i, b)| BlockOut::of(b, i)).collect::<Result<Vec<_>, _>>()?)
        }
        None => None,
    };
    let in_blocks = blocks.iter().flatten().any(BlockOut::animated);
    Ok(EffectOut {
        id: fx.id.as_str().to_owned(),
        name: e.name().clone(),
        ty: fx.ty,
        scene_id: sc.id().as_str().to_owned(),
        parent_id: super::anim_bone::parent_of(doc, &fx.id).map(|i| i.as_str().to_owned()),
        start_frame: e.start().unwrap_or(1),
        duration: run_length(e),
        loops: (*e.loops()).max(1),
        visible: *e.visible_in_scene(),
        locked: *e.locked(),
        collapsed: *e.collapsed(),
        animated: in_blocks || !fx.keyed().is_empty(),
        compositing: matches!(fx.ty, FxType::Clipping | FxType::Blur)
            || fx.constants.get("flatten") == Some(&Value::Bool(true)),
        fixed: fx
            .ty
            .params()
            .iter()
            .filter(|q| !q.animatable)
            .filter_map(|q| Some((q.name.to_owned(), fx.constants.get(q.name)?.clone())))
            .collect(),
        dynamic: fx.ty.animatable().map(|q| (q.name.to_owned(), dynamic(&fx, &edit, q))).collect(),
        slots: slots_out(doc, node),
        blocks,
        curves,
    })
}

/// An effect's parameter elements as the reads give them.
pub(crate) fn slots_out(doc: &Document, node: &TreeNode) -> Vec<SlotOut> {
    slot_nodes(doc, node)
        .into_iter()
        .map(|(slot, n)| SlotOut {
            slot,
            element_id: n.id.as_str().to_owned(),
            attached_ids: n.children.iter().map(|c| c.id.as_str().to_owned()).collect(),
        })
        .collect()
}

// ----- prechecks ----------------------------------------------------------------------------------------------------

/// The type of the effect a call names (`None` while it names none).
fn named(cx: &Cx, v: &Value) -> Result<Option<FxType>, CommandError> {
    v.get("effectId").and_then(Value::as_str).map(|r| effect_id(cx, r, "/effectId").map(|(_, t)| t)).transpose()
}

/// The commands on one effect: it exists.
pub(crate) fn precheck_effect(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    named(cx, v).map(|_| ())
}

/// The commands on an effect's parameters: it exists and has some of its own, or a block that has.
pub(crate) fn precheck_parameters(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let text = |k: &str| v.get(k).and_then(Value::as_str);
    match (named(cx, v)?, text("effectId")) {
        (Some(ty), Some(effect)) if ty.is_particles() => {
            block::At::find(cx, effect, text("blockId"), v.get("frame").and_then(Value::as_i64)).map(|_| ())
        }
        (Some(ty), _) => own_parameters(ty, text("blockId")),
        _ => Ok(()),
    }
}

/// The type of the effect a call names, when it is a particle effect: its values are its blocks'.
fn in_blocks(cx: &Cx, effect: &str) -> Result<bool, CommandError> {
    Ok(effect_id(cx, effect, "/effectId")?.1.is_particles())
}

/// The keyframe commands: it has parameters that take keyframes.
pub(crate) fn precheck_keyframes(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    precheck_parameters(cx, v)?;
    named(cx, v)?.filter(|ty| !ty.is_particles()).map_or(Ok(()), takes_keyframes)
}

/// `fx.dropShadow.transform.set`: a Drop Shadow.
pub(crate) fn precheck_shadow(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    named(cx, v)?.map_or(Ok(()), |ty| only(ty, FxType::DropShadow, "the effect is not a Drop Shadow"))
}

/// `fx.shake.displacement.get`: a Shake.
pub(crate) fn precheck_shake(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    named(cx, v)?.map_or(Ok(()), |ty| only(ty, FxType::Shake, "the effect is not a Shake"))
}

fn only(ty: FxType, wanted: FxType, why: &str) -> Result<(), CommandError> {
    if ty == wanted { Ok(()) } else { Err(wrong_type(ty, "/effectId", why)) }
}

fn takes_keyframes(ty: FxType) -> Result<(), CommandError> {
    if ty.animatable().next().is_none() {
        return Err(wrong_type(ty, "/effectId", &format!("a {} effect has nothing to animate", ty.as_str())));
    }
    Ok(())
}

// ----- fx.params.get ------------------------------------------------------------------------------------------------

/// `fx.params.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ParamsGetParams {
    /// The effect.
    effect_id: String,
    /// Scene frame (default: the current one). Outside the effect's frames, the nearest of them is read.
    #[serde(default)]
    frame: Option<i64>,
    /// A block of a particle effect (default: the one that shows the frame).
    #[serde(default)]
    block_id: Option<String>,
}

/// `{values, isKeyframe, derived}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ParamsOut {
    /// Every parameter's value at the frame.
    values: Map<String, Value>,
    /// Whether the frame is a keyframe.
    is_keyframe: bool,
    /// `active`: whether the effect acts at the frame. Colour Transform: `mult` and `add` (red, green, blue, alpha;
    /// `add` from −255 to 255) with the ones above it. Drop Shadow: `matrix`, 16 numbers row-major in the scene's
    /// space, and `parentColourTransformModeApplies`, false where the transforms above change one picture of the shadow
    /// and its elements. Blur: `radiusPixels` at the full output size. Shake: `dx`, `dy`, `dz` in fields. Particles:
    /// `blockId`.
    derived: Value,
}

/// Whether a Drop Shadow's parent mode decides anything (SI-258): not where the colour transforms above it change one
/// picture that holds the shadow and its elements alike.
fn mode_applies(
    ev: &mut tt_anim::eval::Evaluator<'_, CommandError>,
    fx: &Fx,
    frame: f64,
) -> Result<bool, CommandError> {
    let mut one_picture = false;
    for id in super::anim_bone::ancestors(&fx.doc, &fx.id).unwrap_or_default() {
        let above = element(&fx.doc, &id)?;
        if FxType::of(*above.element_type()).is_none() || !in_span(above, frame) {
            continue;
        }
        match look(ev, above, frame)? {
            Look::Colour { flatten, .. } => return Ok(!flatten && !one_picture),
            Look::Blur { .. } | Look::Shadow(_) => one_picture = true,
            Look::Clip { .. } | Look::Shake(_) | Look::Plain => {}
        }
    }
    Ok(true)
}

/// What an effect's values lead to at a scene frame (06 §8.3).
fn derived(fx: &Fx, frame: f64) -> Result<Value, CommandError> {
    let e = fx.element()?;
    let mut ev = evaluator(&fx.doc, "reading an effect's values");
    let mut out = Map::new();
    out.insert("active".into(), json!(in_span(e, frame)));
    match look(&mut ev, e, frame)? {
        Look::Colour { mut transform, .. } => {
            for id in super::anim_bone::ancestors(&fx.doc, &fx.id).unwrap_or_default() {
                let above = element(&fx.doc, &id)?;
                if *above.element_type() == ElementType::ColourTransform
                    && in_span(above, frame)
                    && let Look::Colour { transform: outer, .. } = look(&mut ev, above, frame)?
                {
                    transform = outer.after(&transform);
                }
            }
            out.insert("mult".into(), json!(transform.mult.map(tidy)));
            out.insert("add".into(), json!(transform.add.map(tidy)));
        }
        Look::Shadow(p) => {
            // The place the picture has it at: displaced by the Shakes above (06 §8.3: in scene space).
            let shift = shift_above(&fx.doc, &mut ev, &fx.id, frame)?;
            let world: Mat4 = super::render_list::moved_by(&ev.world(&fx.id, frame).map_err(eval_error)?, shift);
            out.insert("matrix".into(), json!(shadow_map(&world, &p.transform).map(|m| m.0.map(tidy).to_vec())));
            out.insert("parentColourTransformModeApplies".into(), json!(mode_applies(&mut ev, fx, frame)?));
        }
        Look::Blur { radius, .. } => {
            out.insert("radiusPixels".into(), json!(tidy(radius)));
        }
        Look::Shake(d) => {
            let d = if in_span(e, frame) { d } else { [0.0; 3] };
            for (k, v) in ["dx", "dy", "dz"].into_iter().zip(d) {
                out.insert(k.into(), json!(tidy(v)));
            }
        }
        Look::Clip { .. } | Look::Plain => {}
    }
    Ok(Value::Object(out))
}

/// A scene frame to read at: given, else the current one; 1 to 100 000.
pub(crate) fn read_frame(cx: &Cx, given: Option<i64>) -> Result<f64, CommandError> {
    super::anim_common::scene_frame(cx, given.map(|f| f as f64))
}

#[command(
    id = "fx.params.get",
    precheck = precheck_parameters,
    kind = query,
    label = "Read an effect's values at a frame",
    scopes = [read],
    needs_project,
    example(title = "The Fade effect at frame 6", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\"", "frame": 6}"#),
    gui = "Properties: an effect's values at the current frame (06 §2.11; M7 C7.2b)",
)]
pub(crate) fn fx_params_get(cx: &mut Cx, p: ParamsGetParams) -> Result<ParamsOut, CommandError> {
    let mut budget = Budget::new("reading an effect's values");
    let frame = read_frame(cx, p.frame)?;
    if in_blocks(cx, &p.effect_id)? {
        let at = block::At::find(cx, &p.effect_id, p.block_id.as_deref(), Some(frame as i64))?;
        let b = at.open.block()?;
        let active = b.shows(frame as i64);
        let (values, is_keyframe) = (block::values(b, at.frame)?, active && b.keyed().contains(&at.frame));
        let open = at.open;
        // The count is a whole simulation up to the frame.
        return cx.read_off(move |cx| {
            let live = super::fx_particles::live_count(cx, &open, frame as i64)?;
            let derived = json!({ "active": active, "blockId": open.block()?.id.as_str(), "liveCount": live });
            Ok(ParamsOut { values, is_keyframe, derived })
        });
    }
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    own_parameters(fx.ty, p.block_id.as_deref())?;
    let t = fx.shown(frame) as u32;
    Ok(ParamsOut {
        values: fx.values(t),
        is_keyframe: in_span(fx.element()?, frame) && fx.keyed().contains(&t),
        derived: derived(&fx, frame)?,
    })
}

// ----- fx.params.set ------------------------------------------------------------------------------------------------

/// How a value is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum KeyMode {
    /// Without keyframes the constant changes; with keyframes the one at the frame, made when there is none.
    #[default]
    Auto,
    /// Every keyframe is removed and the values are constant.
    Static,
}

/// `fx.params.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ParamsSetParams {
    /// The effect.
    effect_id: String,
    /// New values by parameter name (`fx.types.get` lists them). A parameter that takes keyframes also accepts
    /// `{"keyframes": [{"frame", "value", "interpolation"?}]}`, its whole animation in scene frames.
    values: Map<String, Value>,
    /// Scene frame the values are for (default: the current one, or the nearest of the effect's frames).
    #[serde(default)]
    frame: Option<i64>,
    /// A block of a particle effect.
    #[serde(default)]
    block_id: Option<String>,
    /// How the values are written.
    #[serde(default)]
    key_mode: KeyMode,
    /// Hold values outside their range to it instead of refusing them.
    #[serde(default)]
    clamp: bool,
    /// `static` on an animated effect: remove its keyframes (without it the call answers `needs_confirmation`).
    #[serde(default)]
    confirm: bool,
}

/// `{values, keyframeCreated, clamped}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ParamsSetResult {
    /// Every parameter's value at the frame now.
    values: Map<String, Value>,
    /// Whether a keyframe was made.
    keyframe_created: bool,
    /// The parameters held to their range.
    clamped: Vec<String>,
}

/// A call that would discard keyframes asks first (06 §8.1 items 5 and 6).
fn confirm_loss(what: &str, effect: &Id, frames: &[i64]) -> CommandError {
    err(
        "fx.needsConfirmation",
        format!("{what} removes {} keyframe(s)", frames.len()),
        json!({
            "x-needsConfirmation": true,
            "consequences": { "effectId": effect.as_str(), "removedKeyframes": frames },
            "retryWith": { "confirm": true },
        }),
    )
}

#[command(
    id = "fx.params.set",
    precheck = precheck_parameters,
    kind = action,
    label = "Change effect parameters",
    scopes = [edit],
    undo = "Change Effect Parameters",
    needs_project,
    example(title = "Half the opacity under the Fade effect at frame 3", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\"", "values": {"multAlpha": 0.5}, "frame": 3}"#),
    example(title = "Fade out over frames 1 to 12", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\"", "values": {"multAlpha": {"keyframes": [{"frame": 1, "value": 1}, {"frame": 12, "value": 0}]}}}"#),
    gui = "Properties: an effect's fields; the Timeline's parameter rows (06 §2.11; M7 C7.2b)",
)]
pub(crate) fn fx_params_set(cx: &mut Cx, p: ParamsSetParams) -> Result<ParamsSetResult, CommandError> {
    let mut budget = Budget::new("changing effect parameters");
    if in_blocks(cx, &p.effect_id)? {
        return block_params_set(cx, &p, &mut budget);
    }
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    own_parameters(fx.ty, p.block_id.as_deref())?;
    let mut clamped = Vec::new();
    let how = Reading { frames: Frames::Scene, clamp: p.clamp, pointer: "/values" };
    let g = given(&fx, &p.values, &how, &mut clamped, &mut budget)?;
    let keyed = fx.keyed();
    let t = {
        // A constant has no frame: one outside the span is refused only where a keyframe would be written.
        let written = !keyed.is_empty() && g.iter().any(|(_, v)| matches!(v, Given::Number(_)));
        if written || p.key_mode == KeyMode::Static {
            fx.key_at(cx, p.frame, true)?
        } else {
            fx.shown(read_frame(cx, p.frame)?) as u32
        }
    };
    let at = match p.key_mode {
        KeyMode::Auto => At::Frame(t),
        KeyMode::Static => {
            if let Some((q, _)) = g.iter().find(|(_, v)| matches!(v, Given::Keys(_))) {
                return Err(static_takes_constants(q.name));
            }
            if !keyed.is_empty() && !p.confirm {
                let frames: Vec<i64> = keyed.iter().map(|f| fx.scene_frame(*f)).collect();
                return Err(confirm_loss("making the effect static", &fx.id, &frames));
            }
            At::Everywhere(t)
        }
    };
    let keyframe_created = write(cx, &fx, &g, at)?;
    let after = Fx::of(cx, fx.id.clone(), fx.ty, &mut budget)?;
    Ok(ParamsSetResult { values: after.values(t), keyframe_created, clamped })
}

/// `keyMode: static` gives constants only.
fn static_takes_constants(name: &str) -> CommandError {
    err(
        codes::ARG_INVALID,
        "keyMode static takes constant values",
        json!({ "pointer": format!("/values/{name}"), "param": name }),
    )
}

/// `fx.params.set` on a block of a particle effect.
fn block_params_set(cx: &mut Cx, p: &ParamsSetParams, budget: &mut Budget) -> Result<ParamsSetResult, CommandError> {
    let mut at = block::At::find(cx, &p.effect_id, p.block_id.as_deref(), p.frame)?;
    let mut clamped = Vec::new();
    let b = at.open.block()?;
    let g = block::given(b, at.open.ty, &p.values, "/values", p.clamp, &mut clamped, budget)?;
    let how = match p.key_mode {
        KeyMode::Auto if block::writes_key(b, &g) => block::Where::Frame(at.key(true)?),
        KeyMode::Auto => block::Where::Frame(at.frame),
        KeyMode::Static => {
            if let Some(name) = block::first_animation(&g) {
                return Err(static_takes_constants(name));
            }
            let keyed: Vec<i64> = b.keyed().into_iter().map(i64::from).collect();
            if !keyed.is_empty() && !p.confirm {
                return Err(confirm_loss("making the block static", &at.open.effect, &keyed));
            }
            block::Where::Everywhere(at.key(true)?)
        }
    };
    let keyframe_created = block::set(cx, &mut at, &g, how, p.clamp, &mut clamped)?;
    let b = at.open.block()?;
    Ok(ParamsSetResult { values: block::values(b, at.frame.clamp(b.first(), b.last()))?, keyframe_created, clamped })
}

// ----- fx.keyframe.add / .remove / .list ----------------------------------------------------------------------------

/// `fx.keyframe.add` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct KeyAddParams {
    /// The effect.
    effect_id: String,
    /// Scene frame (default: the current one), inside the effect's frames.
    #[serde(default)]
    frame: Option<i64>,
    /// A block of a particle effect.
    #[serde(default)]
    block_id: Option<String>,
    /// Values for it; the other parameters keep the value they have at the frame.
    #[serde(default)]
    values: Map<String, Value>,
}

/// `{frame, created}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct KeyAdded {
    /// Its scene frame, in the first run.
    frame: i64,
    /// Whether it is new.
    created: bool,
}

#[command(
    id = "fx.keyframe.add",
    precheck = precheck_keyframes,
    kind = action,
    label = "Add effect keyframe",
    scopes = [edit],
    undo = "Add Effect Keyframe",
    needs_project,
    example(title = "A keyframe of the Fade effect at frame 6", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\"", "frame": 6}"#),
    gui = "Properties: an effect's keyframe button; the Timeline (06 §2.10; M7 C7.2b)",
)]
pub(crate) fn fx_keyframe_add(cx: &mut Cx, p: KeyAddParams) -> Result<KeyAdded, CommandError> {
    let mut budget = Budget::new("adding an effect keyframe");
    if in_blocks(cx, &p.effect_id)? {
        let mut at = block::At::find(cx, &p.effect_id, p.block_id.as_deref(), p.frame)?;
        let t = at.key(false)?;
        let g = block::given(at.open.block()?, at.open.ty, &p.values, "/values", false, &mut Vec::new(), &mut budget)?;
        if let Some((name, code)) = block::first_animation(&g)
            .map(|n| (n, codes::ARG_INVALID))
            .or_else(|| block::first_fixed(&g).map(|n| (n, "fx.notAnimatable")))
        {
            return Err(not_a_key_value(name, code));
        }
        let created = block::set(cx, &mut at, &g, block::Where::Key(t), false, &mut Vec::new())?;
        return Ok(KeyAdded { frame: i64::from(t), created });
    }
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    own_parameters(fx.ty, p.block_id.as_deref())?;
    takes_keyframes(fx.ty)?;
    let t = fx.key_at(cx, p.frame, false)?;
    let how = Reading { frames: Frames::Scene, clamp: false, pointer: "/values" };
    let g = given(&fx, &p.values, &how, &mut Vec::new(), &mut budget)?;
    if let Some((q, _)) = g.iter().find(|(_, v)| !matches!(v, Given::Number(_))) {
        return Err(not_a_key_value(q.name, if q.animatable { codes::ARG_INVALID } else { "fx.notAnimatable" }));
    }
    let created = write(cx, &fx, &g, At::Key(t))?;
    Ok(KeyAdded { frame: fx.scene_frame(t), created })
}

fn not_a_key_value(name: &str, code: &str) -> CommandError {
    err(
        code,
        format!("a keyframe holds one value of each parameter that takes keyframes; `{name}` is not one"),
        json!({ "pointer": format!("/values/{name}"), "param": name }),
    )
}

/// `fx.keyframe.remove` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct KeyRemoveParams {
    /// The effect.
    effect_id: String,
    /// Scene frame of the keyframe.
    frame: i64,
    /// A block of a particle effect.
    #[serde(default)]
    block_id: Option<String>,
}

/// `{removed, nowStatic}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeyRemoved {
    /// Whether there was one.
    removed: bool,
    /// Whether the effect has no keyframe left; it then keeps the values of the last one.
    now_static: bool,
}

#[command(
    id = "fx.keyframe.remove",
    precheck = precheck_keyframes,
    kind = action,
    label = "Remove effect keyframe",
    scopes = [edit],
    undo = "Remove Effect Keyframe",
    needs_project,
    example(title = "The Fade effect's keyframe at frame 1", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\"", "frame": 1}"#),
    gui = "Properties: an effect's keyframe button; the Timeline (06 §2.10; M7 C7.2b)",
)]
pub(crate) fn fx_keyframe_remove(cx: &mut Cx, p: KeyRemoveParams) -> Result<KeyRemoved, CommandError> {
    let mut budget = Budget::new("removing an effect keyframe");
    if in_blocks(cx, &p.effect_id)? {
        let mut at = block::At::find(cx, &p.effect_id, p.block_id.as_deref(), Some(p.frame))?;
        let t = at.key(false)?;
        at.open.block()?.type_here()?;
        let (removed, now_static) = block::remove_key(at.open.block_mut()?, t);
        super::fx_block::store(cx, &at.open.effect, &at.open.blocks)?;
        return Ok(KeyRemoved { removed, now_static });
    }
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    own_parameters(fx.ty, p.block_id.as_deref())?;
    takes_keyframes(fx.ty)?;
    let t = fx.key_at(cx, Some(p.frame), false)?;
    let keyed = fx.keyed();
    if !keyed.contains(&t) {
        return Ok(KeyRemoved { removed: false, now_static: keyed.is_empty() });
    }
    let mut edit = ChannelEdit::read(&fx.doc, &fx.id)?;
    for q in fx.ty.animatable() {
        if edit.has_key_at(q.name, t) {
            let mut keys = edit.keys(q.name);
            keys.retain(|k| frame_of(k) != Some(t));
            edit.touch(t);
            edit.set_keys(cx, q.name, keys)?;
        }
    }
    store(cx, &fx, &mut edit, &[])?;
    Ok(KeyRemoved { removed: true, now_static: keyed.len() == 1 })
}

/// `fx.keyframe.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct KeyListParams {
    /// The effect.
    effect_id: String,
    /// A block of a particle effect.
    #[serde(default)]
    block_id: Option<String>,
}

/// One keyframe of an effect.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct FxKey {
    /// Scene frame, in the first run.
    frame: i64,
    /// The value there of every parameter that takes keyframes.
    values: Map<String, Value>,
}

/// `{keyframes}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct KeyListResult {
    /// In order.
    keyframes: Vec<FxKey>,
}

#[command(
    id = "fx.keyframe.list",
    precheck = precheck_parameters,
    kind = query,
    label = "List effect keyframes",
    scopes = [read],
    needs_project,
    example(title = "The keyframes of the Fade effect", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\""}"#),
    agent_only = "agents verify an animation without pixels (06 §8.1 item 9); the window reads fx.get",
)]
pub(crate) fn fx_keyframe_list(cx: &mut Cx, p: KeyListParams) -> Result<KeyListResult, CommandError> {
    let mut budget = Budget::new("listing effect keyframes");
    if in_blocks(cx, &p.effect_id)? {
        let at = block::At::find(cx, &p.effect_id, p.block_id.as_deref(), None)?;
        let b = at.open.block()?;
        let keyed = b.keyed();
        budget.spend(keyed.len().saturating_mul(8))?;
        let key = |t: u32| FxKey { frame: i64::from(t), values: block::keyed_values(b, t) };
        return Ok(KeyListResult { keyframes: keyed.into_iter().map(key).collect() });
    }
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    own_parameters(fx.ty, p.block_id.as_deref())?;
    let keyed = fx.keyed();
    budget.spend(keyed.len().saturating_mul(8))?;
    let values = |t: u32| fx.ty.animatable().map(|q| (q.name.to_owned(), q.number(fx.value(q, t)))).collect();
    let keyframes = keyed.into_iter().map(|t| FxKey { frame: fx.scene_frame(t), values: values(t) }).collect();
    Ok(KeyListResult { keyframes })
}

// ----- fx.curve.get -------------------------------------------------------------------------------------------------

/// `fx.curve.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CurveGetParams {
    /// The effect.
    effect_id: String,
    /// A block of a particle effect.
    #[serde(default)]
    block_id: Option<String>,
    /// Only this parameter.
    #[serde(default)]
    param: Option<String>,
}

/// The curve of one parameter.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CurveOut {
    /// The parameter: also the `channel` the `anim.function.*` commands take, with the effect as `nodeId`.
    param: String,
    /// The stored curve (`null` while the parameter is constant, and for every value of a particle block: its
    /// keyframes are the fx.keyframe commands').
    function_id: Option<String>,
}

/// `{curves}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct CurvesResult {
    /// The parameters that take keyframes.
    curves: Vec<CurveOut>,
}

#[command(
    id = "fx.curve.get",
    precheck = precheck_parameters,
    kind = query,
    label = "Find an effect's curves",
    scopes = [read],
    needs_project,
    example(title = "The curves of the Fade effect", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\""}"#),
    agent_only = "agents go from a parameter to the anim.function commands (06 §8.1 item 1); the window opens the function editor by channel",
)]
pub(crate) fn fx_curve_get(cx: &mut Cx, p: CurveGetParams) -> Result<CurvesResult, CommandError> {
    let mut budget = Budget::new("finding an effect's curves");
    if in_blocks(cx, &p.effect_id)? {
        // A block's values are no curves of the function editor (SI-275).
        block::At::find(cx, &p.effect_id, p.block_id.as_deref(), None)?;
        if let Some(name) = &p.param {
            super::fx_block::takes_keyframes(name)?;
        }
        let wanted = BLOCK_VALUES.iter().filter(|q| p.param.as_ref().is_none_or(|n| n == q.name));
        return Ok(CurvesResult {
            curves: wanted.map(|q| CurveOut { param: q.name.to_owned(), function_id: None }).collect(),
        });
    }
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    own_parameters(fx.ty, p.block_id.as_deref())?;
    if let Some(name) = &p.param
        && !fx.ty.param(name, "/param")?.animatable
    {
        return Err(err(
            "fx.notAnimatable",
            format!("`{name}` takes no keyframes"),
            json!({ "pointer": "/param", "param": name }),
        ));
    }
    let channels = fx.element()?.channels().clone().unwrap_or_default();
    let curves = fx
        .ty
        .animatable()
        .filter(|q| p.param.as_ref().is_none_or(|n| n == q.name))
        .map(|q| CurveOut {
            param: q.name.to_owned(),
            function_id: channels.get(q.name).map(|c| c.id().as_str().to_owned()),
        })
        .collect();
    Ok(CurvesResult { curves })
}

// ----- fx.timing.set ------------------------------------------------------------------------------------------------

fn yes() -> bool {
    true
}

/// `fx.timing.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TimingParams {
    /// The effect.
    effect_id: String,
    /// New first frame.
    #[serde(default)]
    start_frame: Option<i64>,
    /// New length of one run of its animation, in frames.
    #[serde(default)]
    duration: Option<i64>,
    /// New number of runs, 1 to 999.
    #[serde(default)]
    loops: Option<i64>,
    /// With a new duration, move the keyframes in proportion; without this they stay and those past the end go.
    #[serde(default = "yes")]
    scale_keys: bool,
    /// Remove keyframes past the new end (without it the call answers `needs_confirmation`).
    #[serde(default)]
    confirm: bool,
}

/// `{startFrame, duration, loops, removedKeyframes}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TimingOut {
    /// First frame.
    start_frame: u32,
    /// Frames of one run.
    duration: u32,
    /// Runs.
    loops: u32,
    /// The scene frames keyframes were removed from.
    removed_keyframes: Vec<i64>,
}

/// Checks an integer argument against its range.
///
/// # Errors
/// `fx.valueBelowMinimum`, `fx.valueAboveMaximum`.
pub(crate) fn ranged(name: &str, v: i64, (min, max): (i64, i64)) -> Result<(), CommandError> {
    if (min..=max).contains(&v) {
        return Ok(());
    }
    let code = if v < min { "fx.valueBelowMinimum" } else { "fx.valueAboveMaximum" };
    Err(err(
        code,
        format!("`{name}` {v} is outside {min} to {max}"),
        json!({ "pointer": format!("/{name}"), "param": name, "value": v, "min": min, "max": max }),
    ))
}

/// Checks a start, a duration and a loop count given for an effect type.
pub(crate) fn check_timing(
    ty: FxType,
    start: Option<i64>,
    duration: Option<i64>,
    loops: Option<i64>,
) -> Result<(), CommandError> {
    for (name, v, range) in
        [("startFrame", start, FRAMES), ("duration", duration, FRAMES), ("loops", loops, (1, MAX_LOOPS))]
    {
        v.map_or(Ok(()), |v| ranged(name, v, range))?;
    }
    if loops.is_some_and(|n| n != 1) && !ty.loopable() {
        return Err(wrong_type(ty, "/loops", "a particle effect does not loop; its blocks set its length"));
    }
    Ok(())
}

#[command(
    id = "fx.timing.set",
    precheck = precheck_effect,
    kind = action,
    label = "Change effect timing",
    scopes = [edit],
    undo = "Change Effect Timing",
    needs_project,
    example(title = "The Fade effect 24 frames long, its keyframes in proportion", params = r#"{"effectId": "scene:\"Intro\"/element:\"Fade\"", "duration": 24}"#),
    agent_only = "agents set an effect's run, loops and confirmation in one call (06 §8.1 item 5); the Timeline's bars use element.timing.set",
)]
pub(crate) fn fx_timing_set(cx: &mut Cx, p: TimingParams) -> Result<TimingOut, CommandError> {
    let mut budget = Budget::new("changing effect timing");
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    check_timing(fx.ty, p.start_frame, p.duration, p.loops)?;
    let e = fx.element()?;
    let (run, loops) = (i64::from(run_length(e)), i64::from((*e.loops()).max(1)));
    let (new_run, new_loops) = (p.duration.unwrap_or(run), p.loops.unwrap_or(loops));
    let mut removed = Vec::new();
    if new_run < run && !p.scale_keys {
        removed.extend(fx.keyed().into_iter().filter(|f| i64::from(*f) > new_run).map(|f| fx.scene_frame(f)));
        if fx.ty.is_particles() {
            let start =
                u32::try_from(p.start_frame.unwrap_or_else(|| e.start().map_or(1, i64::from))).map_err(internal)?;
            let length = u32::try_from(new_run).map_err(internal)?;
            let cut = super::fx_block::retimed(e, (start, length), false, false)?;
            removed.extend(cut.dropped.iter().flat_map(|d| d.frames.iter().map(|f| i64::from(*f))));
        }
        if !removed.is_empty() && !p.confirm {
            return Err(confirm_loss("the shorter duration", &fx.id, &removed));
        }
    }
    let resized = p.duration.is_some() || p.loops.is_some();
    super::element::retime(
        cx,
        &fx.id,
        p.start_frame,
        resized.then(|| new_run.saturating_mul(new_loops)),
        (resized && fx.ty.loopable()).then_some(new_loops),
        p.scale_keys,
    )?;
    let e = element(cx.document()?, &fx.id)?;
    Ok(TimingOut {
        start_frame: e.start().unwrap_or(1),
        duration: run_length(e),
        loops: (*e.loops()).max(1),
        removed_keyframes: removed,
    })
}

// ----- fx.dropShadow.transform.set ----------------------------------------------------------------------------------

/// `fx.dropShadow.transform.set` parameters: `matrix`, or `reset`, or any of `offset`, `scale` and `skew`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ShadowTransformParams {
    /// The Drop Shadow effect.
    effect_id: String,
    /// The whole transform: the images of the two axes, and the origin in fields.
    #[serde(default)]
    matrix: Option<AxesTransform>,
    /// Fields right and up from the elements.
    #[serde(default)]
    offset: Option<Point2>,
    /// Scale along the two axes.
    #[serde(default)]
    scale: Option<Point2>,
    /// Slant in degrees, −89 to 89.
    #[serde(default)]
    skew: Option<f64>,
    /// Back to the default place.
    #[serde(default)]
    reset: bool,
}

/// `{transform}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ShadowTransformResult {
    /// The shadow's transform now.
    transform: AxesTransform,
}

#[command(
    id = "fx.dropShadow.transform.set",
    precheck = precheck_shadow,
    kind = action,
    label = "Change drop shadow",
    scopes = [edit],
    undo = "Change Drop Shadow",
    needs_project,
    example(title = "The shadow half a field right and down", params = r#"{"effectId": "scene:\"Intro\"/element:\"Shadow\"", "offset": {"x": 0.5, "y": -0.5}}"#),
    example(title = "Back to the default place", params = r#"{"effectId": "scene:\"Intro\"/element:\"Shadow\"", "reset": true}"#),
    gui = "the Camera view: the shadow's handles; Properties: Reset Position (06 §3.4; M7 C7.2b)",
)]
pub(crate) fn fx_drop_shadow_transform_set(
    cx: &mut Cx,
    p: ShadowTransformParams,
) -> Result<ShadowTransformResult, CommandError> {
    let mut budget = Budget::new("changing a drop shadow");
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    only(fx.ty, FxType::DropShadow, "the effect is not a Drop Shadow")?;
    let parts = p.offset.is_some() || p.scale.is_some() || p.skew.is_some();
    if [p.matrix.is_some(), parts, p.reset].into_iter().filter(|b| *b).count() != 1 {
        return Err(err(
            codes::ARG_INVALID,
            "give `matrix`, or `reset: true`, or any of `offset`, `scale` and `skew`",
            json!({ "pointer": "/matrix" }),
        ));
    }
    let default: AxesTransform = DropShadowParams::default().transform;
    let now: AxesTransform =
        fx.constants.get("transform").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or(default);
    let mut t = if p.reset { default } else { p.matrix.unwrap_or(now) };
    if let Some(o) = p.offset {
        t.origin = o;
    }
    if p.scale.is_some() || p.skew.is_some() {
        // What is not given stays as the axes have it; a turn a matrix gave them has no name here and goes.
        let slant = if now.y_axis.y == 0.0 { 0.0 } else { atan_deg(now.y_axis.x / now.y_axis.y) };
        let skew = match p.skew {
            Some(s) if !(-89.0..=89.0).contains(&s) => {
                let code = if s < 0.0 { "fx.valueBelowMinimum" } else { "fx.valueAboveMaximum" };
                return Err(err(
                    code,
                    format!("`skew` {s} is outside -89 to 89"),
                    json!({ "pointer": "/skew", "param": "skew", "value": s, "min": -89.0, "max": 89.0 }),
                ));
            }
            s => s.unwrap_or(slant),
        };
        let s = p.scale.unwrap_or(Point2 { x: now.x_axis.x, y: now.y_axis.y });
        t.x_axis = Point2 { x: s.x, y: 0.0 };
        t.y_axis = Point2 { x: tan_deg(skew) * s.y, y: s.y };
    }
    let t = check_axes(t, false, if p.matrix.is_some() { "/matrix" } else { "" })?;
    let param = fx.ty.param("transform", "/matrix")?;
    write(cx, &fx, &[(param, Given::Fixed(json!(t)))], At::Frame(1))?;
    Ok(ShadowTransformResult { transform: t })
}

// ----- fx.shake.displacement.get ------------------------------------------------------------------------------------

/// `fx.shake.displacement.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DisplacementParams {
    /// The Shake effect.
    effect_id: String,
    /// First scene frame (default: the effect's first).
    #[serde(default)]
    start_frame: Option<i64>,
    /// Last scene frame (default: the effect's last).
    #[serde(default)]
    end_frame: Option<i64>,
}

/// The displacement at one frame, in fields of the effect's space.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Displacement {
    /// Scene frame.
    frame: i64,
    /// East.
    dx: f64,
    /// North.
    dy: f64,
    /// Front.
    dz: f64,
}

/// `{samples}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct DisplacementResult {
    /// One per frame; zero where the effect does not act.
    samples: Vec<Displacement>,
}

#[command(
    id = "fx.shake.displacement.get",
    precheck = precheck_shake,
    kind = query,
    label = "Read a shake's displacement",
    scopes = [read],
    needs_project,
    example(title = "The first twelve frames of the Quake effect", params = r#"{"effectId": "scene:\"Intro\"/element:\"Quake\"", "startFrame": 1, "endFrame": 12}"#),
    agent_only = "agents verify a shake without pixels (06 §8.1 item 9); the views draw it",
)]
pub(crate) fn fx_shake_displacement_get(
    cx: &mut Cx,
    p: DisplacementParams,
) -> Result<DisplacementResult, CommandError> {
    let mut budget = Budget::new("reading a shake");
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    only(fx.ty, FxType::Shake, "the effect is not a Shake")?;
    let (first, last) = fx.span();
    let from = p.start_frame.unwrap_or(first as i64);
    ranged("startFrame", from, FRAMES)?;
    let to = p.end_frame.unwrap_or((last as i64).max(from));
    ranged("endFrame", to, (from, FRAMES.1))?;
    let keys = fx.data.curves.get("amplitude").map_or(0, |c| c.keys.len());
    let frames = usize::try_from(to - from + 1).unwrap_or(usize::MAX);
    budget.spend(frames.saturating_mul(keys + 1))?;
    let e = fx.element()?;
    let shake = super::render_tree::params::<ShakeParams>(e);
    let samples = (from..=to)
        .map(|frame| {
            let f = frame as f64;
            let d = if in_span(e, f) { super::render_tree::shake(&fx.data, &shake, fx.shown(f)) } else { [0.0; 3] };
            Displacement { frame, dx: tidy(d[0]), dy: tidy(d[1]), dz: tidy(d[2]) }
        })
        .collect();
    Ok(DisplacementResult { samples })
}

// ----- fx.changed ---------------------------------------------------------------------------------------------------

/// What of an effect changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum What {
    /// A constant value.
    Params,
    /// Keyframes.
    Keyframes,
    /// Start, duration or loops.
    Timing,
    /// The elements attached to a parameter element.
    Slots,
    /// A particle effect's blocks.
    Blocks,
}

/// `fx.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Changed {
    /// The effect.
    effect_id: String,
    /// The block, when one block changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    block_id: Option<String>,
    /// What changed.
    what: What,
}

#[command(
    id = "fx.changed",
    kind = event,
    label = "An effect's parameters, keyframes, timing or slots changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn fx_changed(_cx: &mut Cx, _p: super::common::NoParams) -> Result<Changed, CommandError> {
    Err(super::common::event_not_invocable("fx.changed"))
}

/// The `fx.changed` events of a committed step, an undo or a redo: read from the effects that differ between `before`
/// and `after`, so every command that changes an effect announces it alike. Effects created or deleted are the element
/// events' (06 §8.3). One event per effect and kind of change.
pub(crate) fn changed_events(
    changes: &[crate::types::ChangeRecord],
    before: &Document,
    after: &Document,
) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut push = |id: &Id, what: What| out.push(json!({ "effectId": id.as_str(), "what": what }));
    let modified = |c: &&crate::types::ChangeRecord| c.op != "created" && c.op != "deleted";
    // The elements whose entry a record lies in: a keyframe set in the function editor is a change of a key or a channel.
    let mut elements: Vec<Id> = Vec::new();
    for c in changes {
        let Some(l) = after.locate(&c.id).or_else(|| before.locate(&c.id)) else { continue };
        if let tt_model::document::EntryKey::Element(id) = &l.entry
            && !elements.contains(id)
        {
            elements.push(id.clone());
        }
    }
    for id in elements {
        let (Some(b), Some(a)) = (before.element(&id), after.element(&id)) else { continue };
        if FxType::of(*a.element_type()).is_none() {
            continue;
        }
        let bar = |e: &Element| (*e.start(), *e.duration(), *e.loops(), *e.cycle_length());
        for (differs, what) in [
            (b.params() != a.params(), What::Params),
            (b.channels() != a.channels(), What::Keyframes),
            (bar(b) != bar(a), What::Timing),
            (b.blocks() != a.blocks(), What::Blocks),
        ] {
            if differs {
                push(&id, what);
            }
        }
    }
    for c in changes.iter().filter(|c| c.ty == "scene").filter(modified) {
        let Ok(id) = Id::parse(&c.id) else { continue };
        let (Some(b), Some(a)) = (before.scene(&id), after.scene(&id)) else { continue };
        if b.tree() == a.tree() {
            continue;
        }
        let (was, now) = (attached(before, b.tree()), attached(after, a.tree()));
        for (effect, slots) in &now {
            if was.get(effect).is_some_and(|w| w != slots) {
                push(effect, What::Slots);
            }
        }
    }
    out
}

/// The children of every parameter element in a tree, by effect.
fn attached(doc: &Document, tree: &[TreeNode]) -> BTreeMap<Id, Vec<Vec<Id>>> {
    let mut out = BTreeMap::new();
    let mut stack: Vec<&TreeNode> = tree.iter().collect();
    while let Some(n) = stack.pop() {
        stack.extend(&n.children);
        let slots = slot_nodes(doc, n);
        if !slots.is_empty() {
            let lists = slots.iter().map(|(_, s)| s.children.iter().map(|c| c.id.clone()).collect()).collect();
            out.insert(n.id.clone(), lists);
        }
    }
    out
}
