//! An effect as the `fx` commands read and write it (06 §2.6, §2.10; M7 C7.2a): its values at a frame, the values a call
//! gives for it, and the one function that stores them.
//!
//! A command's frames are scene frames. An effect's `duration` is one run of its animation, the bar `duration × loops`
//! (06 §2.6); a frame in a repeated run names the same frame of the first one, where the keys are (SI-265).

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tt_anim::function::KeyView;
use tt_anim::node::NodeData;
use tt_model::Id;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::channel::{CurveType, Easing};
use tt_model::entities::element::Element;
use tt_registry::{CommandError, codes};

use super::anim_common::{ChannelEdit, data_of, emit_changed, emit_static, new_key};
use super::anim_function::put_key;
use super::fx_params::{FxType, Param, constants, value_at, values_at};
use super::timing::{Budget, Changes, element, element_id, err, op};
use crate::cx::Cx;

/// The most keyframes one parameter takes in one call: one per frame of the longest bar.
const MAX_KEYS: usize = 100_000;

/// An effect as the commands read it.
pub(crate) struct Fx {
    pub doc: Document,
    pub id: Id,
    pub ty: FxType,
    pub data: NodeData,
    /// The stored constant of every parameter.
    pub constants: Map<String, Value>,
    /// The easing a keyframe given without one gets.
    shape: Easing,
}

/// An effect reference.
///
/// # Errors
/// `fx.notFound`, also for an element that is not an effect.
pub(crate) fn effect_id(cx: &Cx, r: &str, pointer: &str) -> Result<(Id, FxType), CommandError> {
    let missing = |why: &str, details: Value| err("fx.notFound", format!("no effect `{r}`: {why}"), details);
    let id = element_id(cx, r, pointer)
        .map_err(|_| missing("there is no such element", json!({ "pointer": pointer, "ref": r })))?;
    let t = *element(cx.document()?, &id)?.element_type();
    match FxType::of(t) {
        Some(ty) => Ok((id, ty)),
        None => Err(missing(
            &format!("a {} element is not an effect", t.as_str()),
            json!({ "pointer": pointer, "ref": r, "elementType": t.as_str() }),
        )),
    }
}

/// `fx.wrongType`.
pub(crate) fn wrong_type(ty: FxType, pointer: &str, why: &str) -> CommandError {
    err("fx.wrongType", why.to_owned(), json!({ "pointer": pointer, "effectType": ty.as_str() }))
}

/// A particle effect's parameters belong to its blocks, which come with the particle engine.
pub(crate) fn blocks_later(ty: FxType, pointer: &str) -> CommandError {
    err(
        codes::COMMAND_NOT_IMPLEMENTED,
        "the blocks of a particle effect arrive with the particle engine (M7 C7.3)",
        json!({ "owner": "M7 C7.3", "pointer": pointer, "effectType": ty.as_str() }),
    )
}

/// Refuses an effect with no parameters of its own (06 §3.1, §3.8), and a block of one that has none.
///
/// # Errors
/// `fx.wrongType`; `command.notImplemented` for a particle effect.
pub(crate) fn own_parameters(ty: FxType, block: Option<&str>) -> Result<(), CommandError> {
    if ty.is_particles() {
        return Err(blocks_later(ty, if block.is_some() { "/blockId" } else { "/effectId" }));
    }
    if ty == FxType::Skeleton {
        return Err(wrong_type(ty, "/effectId", "a skeleton's settings are read and set with the anim.* commands"));
    }
    if block.is_some() {
        return Err(wrong_type(ty, "/blockId", "only particle effects have blocks"));
    }
    Ok(())
}

impl Fx {
    pub(crate) fn open(cx: &Cx, r: &str, budget: &mut Budget) -> Result<Self, CommandError> {
        let (id, ty) = effect_id(cx, r, "/effectId")?;
        Self::of(cx, id, ty, budget)
    }

    pub(crate) fn of(cx: &Cx, id: Id, ty: FxType, budget: &mut Budget) -> Result<Self, CommandError> {
        let doc = cx.document()?.clone();
        let data = data_of(&doc, &id, budget)?;
        let constants = constants(element(&doc, &id)?, ty);
        Ok(Self { doc, id, ty, data, constants, shape: super::anim_common::default_shape(cx) })
    }

    pub(crate) fn element(&self) -> Result<&Element, CommandError> {
        element(&self.doc, &self.id)
    }

    /// The local frames of its keyframes: where any parameter has a key.
    pub(crate) fn keyed(&self) -> BTreeSet<u32> {
        let curves = self.ty.animatable().filter_map(|p| self.data.curves.get(p.name));
        curves.flat_map(|c| c.keys.iter().map(|k| k.frame as u32)).collect()
    }

    /// The first and last scene frame of its span.
    pub(crate) fn span(&self) -> (f64, f64) {
        (self.data.bar.start, self.data.bar.start + self.data.bar.duration - 1.0)
    }

    /// The frames of one run.
    fn run(&self) -> f64 {
        self.data.bar.cycle.unwrap_or(self.data.bar.duration).min(self.data.bar.duration)
    }

    /// The frame of the first run a scene frame shows; outside the span, that of its nearest end (06 §2.11).
    pub(crate) fn shown(&self, scene: f64) -> f64 {
        self.data.bar.cycle_frame(self.data.bar.local(scene)).0
    }

    /// The scene frame, in the first run, of a local frame.
    pub(crate) fn scene_frame(&self, local: u32) -> i64 {
        self.data.bar.scene(f64::from(local)) as i64
    }

    /// The local frame an edit at `given`, or else at the current frame, writes its keys at. A frame given outside the
    /// span is refused; `hold` takes the current one outside it as the nearest inside, as the properties show it.
    ///
    /// # Errors
    /// `fx.frameOutsideSpan`.
    pub(crate) fn key_at(&self, cx: &Cx, given: Option<i64>, hold: bool) -> Result<u32, CommandError> {
        let scene = given.map_or_else(|| f64::from(cx.app().frame), |f| f as f64);
        let (first, last) = self.span();
        if !(first..=last).contains(&scene) && (given.is_some() || !hold) {
            return Err(err(
                "fx.frameOutsideSpan",
                format!("frame {scene} is outside the effect's frames {first} to {last}"),
                json!({ "pointer": "/frame", "frame": scene, "startFrame": first, "endFrame": last }),
            ));
        }
        Ok(self.shown(scene) as u32)
    }

    /// An animatable parameter's value at local frame `t`.
    pub(crate) fn value(&self, p: &Param, t: u32) -> f64 {
        value_at(&self.data, &self.constants, p, f64::from(t))
    }

    /// Every parameter's value at local frame `t`.
    pub(crate) fn values(&self, t: u32) -> Map<String, Value> {
        values_at(&self.data, &self.constants, self.ty, f64::from(t))
    }
}

// ----- values given to a command ------------------------------------------------------------------------------------

/// One keyframe given for a parameter.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyGiven {
    frame: f64,
    value: f64,
    #[serde(default)]
    interpolation: Option<Easing>,
}

/// A keyframe in a local frame; without an easing it takes the one new keyframes get.
pub(crate) type LocalKey = (u32, f64, Option<Easing>);

/// A checked value for a parameter.
#[derive(Debug, Clone)]
pub(crate) enum Given {
    /// Of a parameter that takes no keyframes.
    Fixed(Value),
    /// Of one that does: one value.
    Number(f64),
    /// Its whole animation.
    Keys(Vec<LocalKey>),
}

/// How a call counts the frames of the keyframes it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Frames {
    /// Scene frames, each inside the first run.
    Scene,
    /// From the effect's start, 1 its first frame; those past the run's end are dropped (06 §3.7).
    Relative,
}

/// What a call gives an effect, and how it is read.
pub(crate) struct Reading<'a> {
    pub frames: Frames,
    /// Hold numbers to their range instead of refusing them.
    pub clamp: bool,
    /// Where the object is in the call.
    pub pointer: &'a str,
}

/// Checks the members of a parameter object; the names held to their range go into `clamped`. `{value}` is a constant
/// and `{keyframes: [{frame, value, interpolation?}]}` an animation, beside the plain values (06 §8.1 item 2, §8.4).
///
/// # Errors
/// `fx.unknownParameter`, `fx.valueBelowMinimum`, `fx.valueAboveMaximum`, `fx.notAnimatable`, `fx.frameOutsideSpan`;
/// `arg.invalid` for a value of another kind.
pub(crate) fn given(
    fx: &Fx,
    values: &Map<String, Value>,
    how: &Reading<'_>,
    clamped: &mut Vec<String>,
    budget: &mut Budget,
) -> Result<Vec<(&'static Param, Given)>, CommandError> {
    let mut out = Vec::new();
    for (name, v) in values {
        let at = format!("{}/{}", how.pointer, tt_model::pointer::escape(name));
        let p = fx.ty.param(name, &at)?;
        let g = match (p.animatable, v.get("keyframes")) {
            (false, Some(_)) => {
                return Err(err(
                    "fx.notAnimatable",
                    format!("`{name}` takes no keyframes"),
                    json!({ "pointer": at, "param": name }),
                ));
            }
            (false, None) => Given::Fixed(p.check(v, how.clamp, clamped, &at)?),
            (true, None) => {
                let n = v.get("value").unwrap_or(v).as_f64().ok_or_else(|| {
                    err(codes::ARG_INVALID, format!("`{name}` takes a number"), json!({ "pointer": at, "param": name }))
                })?;
                Given::Number(p.check_number(n, how.clamp, clamped, &at)?)
            }
            (true, Some(list)) => keys_given(fx, p, list, how, clamped, &at, budget)?,
        };
        out.push((p, g));
    }
    Ok(out)
}

/// Checks the keyframe list of one parameter, sorted by frame.
fn keys_given(
    fx: &Fx,
    p: &Param,
    list: &Value,
    how: &Reading<'_>,
    clamped: &mut Vec<String>,
    at: &str,
    budget: &mut Budget,
) -> Result<Given, CommandError> {
    let bad = |pointer: &str, why: String| {
        err(codes::ARG_INVALID, why, json!({ "pointer": pointer, "param": p.name, "maximum": MAX_KEYS }))
    };
    let rows = list
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= MAX_KEYS)
        .ok_or_else(|| bad(at, format!("`keyframes` is a list of 1 to {MAX_KEYS} keyframes")))?;
    budget.spend(rows.len())?;
    let (start, run) = (fx.data.bar.start, fx.run());
    let mut kept: Vec<LocalKey> = Vec::with_capacity(rows.len());
    let mut first: Option<(f64, f64)> = None;
    // The first keyframe past the end of the run.
    let mut past: Option<(f64, f64)> = None;
    for (i, row) in rows.iter().enumerate() {
        let here = format!("{at}/keyframes/{i}");
        let k: KeyGiven = serde_json::from_value(row.clone())
            .map_err(|e| bad(&here, format!("a keyframe is {{frame, value, interpolation?}}: {e}")))?;
        if k.frame != k.frame.floor() {
            return Err(bad(&format!("{here}/frame"), "a keyframe's frame is a whole number".to_owned()));
        }
        let value = p.check_number(k.value, how.clamp, clamped, &format!("{here}/value"))?;
        let local = if how.frames == Frames::Scene { k.frame - start + 1.0 } else { k.frame };
        if first.is_none_or(|(f, _)| local < f) {
            first = Some((local, value));
        }
        if how.frames == Frames::Relative && local > run {
            if past.is_none_or(|(f, _)| local < f) {
                past = Some((local, value));
            }
            continue;
        }
        if !(1.0..=run).contains(&local) {
            return Err(err(
                "fx.frameOutsideSpan",
                format!("keyframe {} is outside the effect's first run", k.frame),
                json!({ "pointer": format!("{here}/frame"), "param": p.name, "frame": k.frame,
                        "startFrame": start, "endFrame": start + run - 1.0 }),
            ));
        }
        kept.push((local as u32, value, k.interpolation));
    }
    kept.sort_by_key(|k| k.0);
    if kept.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(bad(at, "two keyframes of one parameter are at the same frame".to_owned()));
    }
    // Cropped between two keyframes: the curve's own value at the run's last frame (SI-089), except that a Shake's
    // keyframe is a jolt of its own and none is added.
    if let (Some((frame, value)), Some(&(at, from, shape))) = (past, kept.last())
        && f64::from(at) < run
        && p.name != "amplitude"
    {
        let easing = shape.unwrap_or(fx.shape);
        let a = KeyView {
            easing: Some(easing),
            constant: easing == Easing::Constant,
            ..KeyView::plain(f64::from(at), from)
        };
        let keys = [a, KeyView::plain(frame, value)];
        if let Some(v) = tt_anim::function::evaluate(CurveType::Interpolation, &keys, run, None) {
            kept.push((run as u32, p.stored(v), Some(Easing::Linear)));
        }
    }
    Ok(match (kept.is_empty(), first) {
        // The animation starts after the effect ends: what it holds until then.
        (true, Some((_, value))) => Given::Number(value),
        _ => Given::Keys(kept),
    })
}

// ----- storing them -------------------------------------------------------------------------------------------------

/// Where [`write`] puts plain numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum At {
    /// At a local frame, by the rule of 06 §2.10: constants while there is no keyframe, else the frame's keyframe,
    /// made when there is none.
    Frame(u32),
    /// On the keyframe at a local frame, made when there is none, also the first one.
    Key(u32),
    /// Everywhere: every keyframe goes, and a parameter not given keeps its value of the local frame.
    Everywhere(u32),
    /// In place of the whole animation of the parameters given; the others stay as they are (06 §3.7).
    Whole,
}

/// Stages `given` in effect `fx` and answers whether it made a keyframe.
///
/// # Errors
/// The staging's refusals.
pub(crate) fn write(cx: &mut Cx, fx: &Fx, given: &[(&'static Param, Given)], at: At) -> Result<bool, CommandError> {
    let e = fx.element()?;
    let mut edit = ChannelEdit::read(&fx.doc, &fx.id)?;
    let mut fixed: Vec<(&'static str, Value)> = Vec::new();
    let mut numbers: Vec<(&'static Param, f64)> = Vec::new();
    for (p, g) in given {
        match g {
            Given::Fixed(v) => fixed.push((p.name, v.clone())),
            Given::Number(v) => numbers.push((p, *v)),
            Given::Keys(list) => set_animation(cx, &mut edit, p, list)?,
        }
    }
    let keyed = fx.keyed();
    let (key, created) = match at {
        At::Frame(_) if numbers.is_empty() => (None, false),
        At::Frame(_) if keyed.is_empty() => {
            fixed.extend(numbers.iter().map(|(p, v)| (p.name, p.constant(*v))));
            (None, false)
        }
        At::Frame(t) | At::Key(t) => (Some(t), !keyed.contains(&t)),
        At::Whole => {
            for (p, v) in &numbers {
                if edit.has(p.name) {
                    edit.remove(p.name);
                }
                // While the others have keyframes this one has them too, each with its value.
                edit.whole.insert(p.name.to_owned(), Some(*v));
                fixed.push((p.name, p.constant(*v)));
            }
            (None, false)
        }
        At::Everywhere(t) => {
            for p in fx.ty.animatable().filter(|p| !given.iter().any(|(q, g)| q == p && matches!(g, Given::Keys(_)))) {
                if edit.has(p.name) {
                    edit.remove(p.name);
                }
                let v = numbers.iter().find(|(q, _)| *q == p).map_or_else(|| fx.value(p, t), |(_, v)| *v);
                edit.whole.insert(p.name.to_owned(), Some(v));
                fixed.push((p.name, p.constant(v)));
            }
            (None, false)
        }
    };
    if let Some(t) = key {
        if created {
            // The parameters not given take the values they have there (06 §2.10 rule 3).
            edit.keyframes.insert(t);
        }
        for (p, v) in &numbers {
            put_key(cx, &mut edit, e, p.name, t, *v)?;
        }
    }
    store(cx, fx, &mut edit, &fixed)?;
    Ok(created)
}

/// Replaces the whole animation of a parameter.
fn set_animation(cx: &mut Cx, edit: &mut ChannelEdit, p: &Param, list: &[LocalKey]) -> Result<(), CommandError> {
    let mut keys = Vec::with_capacity(list.len());
    for (local, v, shape) in list {
        let easing = shape.unwrap_or_else(|| super::anim_common::default_shape(cx));
        let mut k = new_key(cx, *local, *v, easing)?;
        if easing == Easing::Constant {
            k["constantSegment"] = json!(true);
        }
        edit.touch(*local);
        keys.push(k);
    }
    edit.whole.insert(p.name.to_owned(), None);
    edit.set_keys(cx, p.name, keys)
}

/// Whether a stored constant is `v`: numbers by value, whatever their JSON form.
fn same(stored: Option<&Value>, v: &Value) -> bool {
    stored == Some(v) || stored.and_then(Value::as_f64).is_some_and(|a| v.as_f64() == Some(a))
}

/// Stages the curves of `edit` and the constants `fixed`, and announces them.
///
/// # Errors
/// The staging's refusals.
pub(crate) fn store(
    cx: &mut Cx,
    fx: &Fx,
    edit: &mut ChannelEdit,
    fixed: &[(&'static str, Value)],
) -> Result<(), CommandError> {
    let mut changes = Changes::default();
    edit.stage(cx, &mut changes)?;
    // The curves first: a constant given here stands over the one a removed curve leaves.
    let ops: Vec<_> = fixed
        .iter()
        .filter(|(name, v)| !same(fx.constants.get(*name), v) || edit.changed.contains(*name))
        .map(|(name, v)| op("add", &format!("/params/{name}"), Some(v.clone())))
        .collect();
    let constants = !ops.is_empty();
    changes.push(EntryKey::Element(fx.id.clone()), ops);
    changes.stage(cx)?;
    emit_changed(cx, &fx.data, edit);
    if constants {
        emit_static(cx, &fx.id, &["params"]);
    }
    Ok(())
}
