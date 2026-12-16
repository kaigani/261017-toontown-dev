//! Shared parts of the `anim.*` commands (05 §19; M3 C3.2; ADR-0019): node and frame resolution, numeric bounds, the
//! staged edit of an element's `channels`, and evaluator set-up. Command frames are scene frames (05 §19.1.4); keys are
//! stored in local frames (05 §1.6).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_anim::eval::{EvalError, Evaluator};
use tt_anim::exposure as x;
use tt_anim::node::NodeData;
use tt_model::change::PatchOp;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::channel::{CurveType, Easing, Key, MotionPoint};
use tt_model::entities::element::{Element, ElementType, Transform};
use tt_model::{Id, ObjectType};
use tt_registry::CommandError;

use super::timing::{Budget, Changes, err, internal, op, to_json};
use crate::cx::Cx;

/// Largest position or pivot magnitude, in fields (SI-101).
pub(crate) const MAX_DISTANCE: f64 = 1e6;
/// Largest scale magnitude (SI-101).
pub(crate) const MAX_SCALE: f64 = 1e6;
/// Smallest scale magnitude (05 §2.1).
pub(crate) const MIN_SCALE: f64 = 0.001;

/// A bone's length is more than this (05 line 989: "Length | distance > 0.01").
pub(crate) const MIN_BONE_LENGTH: f64 = 0.01;
/// Largest rotation magnitude and largest generic 1-D value (SI-101).
pub(crate) const MAX_VALUE: f64 = 1e9;

/// `anim.notFound`.
pub(crate) fn not_found(what: &str, reference: &str) -> CommandError {
    err("anim.notFound", format!("no {what} `{reference}`"), json!({ "ref": reference, "what": what }))
}

/// `anim.valueOutOfRange`, with the limits.
pub(crate) fn out_of_range(what: &str, value: f64, minimum: f64, maximum: f64) -> CommandError {
    err(
        "anim.valueOutOfRange",
        format!("{what} {value} is outside {minimum}…{maximum}"),
        json!({ "what": what, "value": value, "minimum": minimum, "maximum": maximum }),
    )
}

/// `anim.frameInvalid`.
pub(crate) fn frame_invalid(frame: f64, why: &str) -> CommandError {
    err("anim.frameInvalid", format!("frame {frame}: {why}"), json!({ "frame": frame, "reason": why }))
}

/// `anim.channelUnsupported`.
pub(crate) fn unsupported(channel: &str, e: &Element, why: &str) -> CommandError {
    err(
        "anim.channelUnsupported",
        format!("`{channel}` on {} `{}`: {why}", e.element_type().as_str(), e.name()),
        json!({ "channel": channel, "elementId": e.id().as_str(), "elementType": e.element_type().as_str() }),
    )
}

/// A node reference; an unknown one is `anim.notFound`.
pub(crate) fn node_id(cx: &Cx, r: &str) -> Result<Id, CommandError> {
    let key = cx.resolve_as(r, ObjectType::Element).map_err(|_| not_found("node", r))?;
    Id::parse(&key).map_err(|_| not_found("node", r))
}

/// The nodes of a `nodeIds?` parameter: given, else the selected rows, else the current element (05 §19.1.3).
pub(crate) fn nodes(cx: &Cx, given: Option<&[String]>) -> Result<Vec<Id>, CommandError> {
    let Some(list) = given else { return super::element::targets(cx, None) };
    let mut out = Vec::new();
    for r in list {
        let id = node_id(cx, r)?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

/// The element of a node ID.
pub(crate) fn node<'a>(doc: &'a Document, id: &Id) -> Result<&'a Element, CommandError> {
    doc.element(id).ok_or_else(|| not_found("node", id.as_str()))
}

/// Refuses nodes without a transform block (05 §18 `anim.notTransformable`).
pub(crate) fn transformable<'a>(doc: &'a Document, id: &Id) -> Result<&'a Element, CommandError> {
    let e = node(doc, id)?;
    if e.transform().is_none() {
        return Err(err(
            "anim.notTransformable",
            format!("{} element `{}` has no transformation", e.element_type().as_str(), e.name()),
            json!({ "elementId": id.as_str(), "elementType": e.element_type().as_str() }),
        ));
    }
    Ok(e)
}

/// A scene frame parameter, or the current frame: 1…100 000.
pub(crate) fn scene_frame(cx: &Cx, given: Option<f64>) -> Result<f64, CommandError> {
    let f = given.unwrap_or_else(|| f64::from(cx.app().frame));
    if !(1.0..=x::MAX_FRAMES as f64).contains(&f) {
        return Err(frame_invalid(f, "outside 1…100000"));
    }
    Ok(f)
}

/// The local frame a key at scene frame `frame` is stored at: an integer inside the bar's first cycle
/// (`anim.frameNotInteger`, `anim.frameInvalid`; 05 §19.1.4).
pub(crate) fn key_frame(data: &NodeData, frame: f64) -> Result<u32, CommandError> {
    if frame != frame.floor() {
        return Err(err(
            "anim.frameNotInteger",
            format!("keyframe frame {frame} has a fractional part"),
            json!({ "frame": frame }),
        ));
    }
    let local = frame - data.bar.start + 1.0;
    if !data.bar.keyable(local) {
        return Err(frame_invalid(frame, "outside the node's range or inside a repeated loop cycle"));
    }
    Ok(local as u32)
}

/// Checks a value of a channel against its domain (05 §2.1, §8, §10; SI-101).
pub(crate) fn check_value(channel: &str, v: f64) -> Result<(), CommandError> {
    let bound = |lo: f64, hi: f64| {
        if v < lo || v > hi { Err(out_of_range(channel, v, lo, hi)) } else { Ok(()) }
    };
    match channel {
        "skew" => bound(-89.0, 89.0),
        "fov" => bound(1.0, 179.0),
        "bone.length" => {
            if v > MIN_BONE_LENGTH && v <= MAX_DISTANCE {
                Ok(())
            } else {
                Err(out_of_range(channel, v, MIN_BONE_LENGTH, MAX_DISTANCE))
            }
        }
        "scale.x" | "scale.y" => {
            if v.abs() < MIN_SCALE || v.abs() > MAX_SCALE {
                Err(out_of_range(channel, v.abs(), MIN_SCALE, MAX_SCALE))
            } else {
                Ok(())
            }
        }
        "pivot.x" | "pivot.y" | "position.x" | "position.y" | "position.z" | "x" | "y" | "z" => {
            bound(-MAX_DISTANCE, MAX_DISTANCE)
        }
        _ => {
            let (lo, hi) = super::fx_params::channel_range(channel).unwrap_or((-MAX_VALUE, MAX_VALUE));
            bound(lo, hi)
        }
    }
}

/// [`check_value`] for a key a call gives a function of `e`: a whole parameter of an effect takes whole numbers (06 §3.2),
/// with the refusal of the `fx.*` commands.
pub(crate) fn check_key(e: &Element, channel: &str, v: f64, pointer: &str) -> Result<(), CommandError> {
    if let Some(p) = super::fx_params::animated_param(*e.element_type(), channel) {
        p.check_whole(v, pointer)?;
    }
    check_value(channel, v)
}

/// Maps a stop of the evaluator to a command error.
pub(crate) fn eval_error(e: EvalError<CommandError>) -> CommandError {
    match e {
        EvalError::Meter(c) => c,
        EvalError::NotFound(id) => not_found("node", id.as_str()),
        EvalError::NonFinite(id) => err(
            "anim.valueOutOfRange",
            format!("the transform of `{id}` left the finite range"),
            json!({ "nodeId": id.as_str(), "reason": "nonFinite" }),
        ),
    }
}

/// An evaluator charged to a work account named `what`.
pub(crate) fn evaluator<'d>(doc: &'d Document, what: &'static str) -> Evaluator<'d, CommandError> {
    let mut budget = Budget::new(what);
    Evaluator::new(doc, move |n| budget.spend(usize::try_from(n).unwrap_or(usize::MAX)))
}

/// A node's data, read outside an evaluator.
pub(crate) fn data_of(doc: &Document, id: &Id, budget: &mut Budget) -> Result<NodeData, CommandError> {
    let scene = super::timing::scene_of(doc, id)?;
    data_in(doc, scene.tree(), doc.scene_length(scene), id, budget)
}

/// [`data_of`] with the scene's tree and length given: a read of many nodes of one scene (`timeline.rows.list`)
/// computes them once, since the scene length walks every element of the scene.
pub(crate) fn data_in(
    doc: &Document,
    tree: &[tt_model::entities::scene::TreeNode],
    scene_length: u64,
    id: &Id,
    budget: &mut Budget,
) -> Result<NodeData, CommandError> {
    let e = node(doc, id)?;
    budget.spend(usize::try_from(NodeData::cost(e)).unwrap_or(usize::MAX))?;
    Ok(NodeData::read(doc, tree, e, scene_length))
}

/// The curve type and easing new keys get (05 §10.2, *create linear spline*: `staging.keyframes.linearVelocity`).
pub(crate) fn default_shape(cx: &Cx) -> Easing {
    let linear = cx.session().env.pref("staging.keyframes.linearVelocity").and_then(|v| v.as_bool()).unwrap_or(true);
    if linear { Easing::Linear } else { Easing::EaseInOut }
}

/// Whether new keyframes start constant segments (05 §10.2).
pub(crate) fn constant_default(cx: &Cx) -> bool {
    cx.session().env.pref("staging.keyframes.constantByDefault").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// The TCB values of new motion points (05 §16).
pub(crate) fn tcb_defaults(cx: &Cx) -> (f64, f64, f64) {
    let at = |k: &str| cx.session().env.pref(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    (
        at("staging.motionPoint.defaultTension"),
        at("staging.motionPoint.defaultContinuity"),
        at("staging.motionPoint.defaultBias"),
    )
}

/// JSON of a new key.
pub(crate) fn new_key(cx: &mut Cx, frame: u32, value: f64, easing: Easing) -> Result<Value, CommandError> {
    let id = cx.new_id(ObjectType::Key)?;
    let mut v = to_json(&Key::new(id, frame, value))?;
    v["easing"] = json!(easing);
    v["constantSegment"] = json!(constant_default(cx));
    Ok(v)
}

/// The frame of a key or motion point JSON.
pub(crate) fn frame_of(v: &Value) -> Option<u32> {
    v.get("frame").and_then(Value::as_u64).and_then(|f| u32::try_from(f).ok())
}

/// The staged edit of one element's `channels` map (keeping channel, key and point IDs); a channel left with no keys is
/// removed (10 §4.12). Ruling F-29 (design note 5 §3.1 step 3): the channels are held typed as read (no serialisation
/// of the element), a 1-D key is put by a typed edit ([`ChannelEdit::put_typed`]), and a channel becomes JSON only when
/// a call site asks for it as JSON (`keys`, `points`, `set_keys`, `set_points`, `channel_mut`); `stage` serialises only
/// the keys a typed channel added or changed.
pub(crate) struct ChannelEdit {
    pub id: Id,
    /// The element as read (shared with the document: nothing copied).
    src: std::sync::Arc<Element>,
    /// The current channels held typed.
    typed: std::collections::BTreeMap<String, tt_model::entities::channel::Channel>,
    /// The current channels a call site took as JSON.
    json: std::collections::BTreeMap<String, Value>,
    pub changed: BTreeSet<String>,
    /// The channels the element had when read: a channel made and removed within the call stages nothing.
    existed: BTreeSet<String>,
    /// The local frames touched.
    pub from: Option<u32>,
    pub to: Option<u32>,
    /// A chained bone (05 line 933: its position channels are not used), read with the element.
    chained_bone: bool,
    /// Effect parameters whose whole animation the call gives, with the constant of one it makes constant: taking their
    /// old keys away takes no keyframe of the effect.
    pub whole: std::collections::BTreeMap<String, Option<f64>>,
    /// Local frames the call makes a keyframe of the effect at.
    pub keyframes: BTreeSet<u32>,
    /// The effect parameters whose curves changed only because their keyframes did (06 §2.10).
    pub companions: BTreeSet<String>,
}

/// A typed channel's keys and points as JSON (what the JSON view of a channel holds).
fn channel_value(c: &tt_model::entities::channel::Channel) -> Result<Value, CommandError> {
    tt_model::object::to_json(c).map_err(internal)
}

impl ChannelEdit {
    /// Reads the channels of `id`.
    pub(crate) fn read(doc: &Document, id: &Id) -> Result<Self, CommandError> {
        let src = doc.element_arc(id).ok_or_else(|| internal("the element to edit"))?;
        let typed = src.channels().clone().unwrap_or_default();
        let existed = typed.keys().cloned().collect();
        let chained_bone = *src.element_type() == ElementType::Bone && super::anim_bone::chained(doc, id);
        Ok(Self {
            id: id.clone(),
            src,
            typed,
            json: std::collections::BTreeMap::new(),
            changed: BTreeSet::new(),
            existed,
            from: None,
            to: None,
            chained_bone,
            whole: std::collections::BTreeMap::new(),
            keyframes: BTreeSet::new(),
            companions: BTreeSet::new(),
        })
    }

    /// Records a touched local frame.
    pub(crate) fn touch(&mut self, frame: u32) {
        self.from = Some(self.from.map_or(frame, |f| f.min(frame)));
        self.to = Some(self.to.map_or(frame, |f| f.max(frame)));
    }

    /// The element as read.
    pub(crate) fn source(&self) -> &Element {
        &self.src
    }

    /// The scene frame, in the first cycle, of a local frame.
    pub(crate) fn scene_frame(&self, local: u32) -> f64 {
        f64::from(self.src.start().unwrap_or(1)) + f64::from(local) - 1.0
    }

    /// The keys of a 1-D channel as read.
    pub(crate) fn keys_read(&self, name: &str) -> &[Key] {
        self.src.channels().as_ref().and_then(|m| m.get(name)?.keys().as_deref()).unwrap_or_default()
    }

    /// The keys of a 1-D channel now, typed.
    ///
    /// # Errors
    /// `internal.error` for a key that does not read.
    pub(crate) fn keys_now(&self, name: &str) -> Result<Vec<Key>, CommandError> {
        match self.typed.get(name) {
            Some(c) => Ok(c.keys().clone().unwrap_or_default()),
            None => self.keys(name).into_iter().map(|k| serde_json::from_value(k).map_err(internal)).collect(),
        }
    }

    /// Writes the keys of a 1-D channel typed, as a change that came with another channel's (`companions`) when the
    /// call did not change this one itself.
    pub(crate) fn put_keys(&mut self, cx: &mut Cx, name: &str, keys: Vec<Key>) -> Result<(), CommandError> {
        let now = self.keys_now(name)?;
        if now == keys {
            return Ok(());
        }
        for (a, b) in [(&now, &keys), (&keys, &now)] {
            for k in a {
                let at = b.binary_search_by(|o| o.frame().cmp(k.frame()));
                if at.ok().and_then(|i| b.get(i)) != Some(k) {
                    self.touch(*k.frame());
                }
            }
        }
        if !self.changed.contains(name) {
            self.companions.insert(name.to_owned());
        }
        if keys.is_empty() {
            return self.set_keys(cx, name, Vec::new());
        }
        self.changed.insert(name.to_owned());
        if let Some(c) = self.json.get_mut(name) {
            c["keys"] = to_json(&keys)?;
        } else if let Some(held) = self.typed.get_mut(name).and_then(|c| c.keys_mut()) {
            *held = keys;
        } else {
            // A channel the call took away and its keyframes need again is the one that was read, not another of its name.
            let id = match self.src.channels().as_ref().and_then(|m| m.get(name)) {
                Some(c) => c.id().clone(),
                None => cx.new_id(ObjectType::Channel)?,
            };
            let c = tt_model::entities::channel::Channel::one_d(id, name.to_owned(), CurveType::Interpolation, keys);
            self.typed.insert(name.to_owned(), c);
        }
        Ok(())
    }

    /// The names of the current channels, in order.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = self.typed.keys().chain(self.json.keys()).cloned().collect();
        out.sort();
        out.dedup();
        out
    }

    /// The curve type of channel `name` now (`None` when it does not exist or states none).
    pub(crate) fn curve_type(&self, name: &str) -> Option<CurveType> {
        match self.json.get(name) {
            Some(c) => c.get("curveType").cloned().and_then(|v| serde_json::from_value(v).ok()),
            None => self.typed.get(name).and_then(|c| *c.curve_type()),
        }
    }

    /// Whether channel `name` exists now.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.typed.contains_key(name) || self.json.contains_key(name)
    }

    /// Channel `name` as JSON (a copy; `None` when it does not exist).
    pub(crate) fn channel_json(&self, name: &str) -> Option<Value> {
        match self.json.get(name) {
            Some(v) => Some(v.clone()),
            None => self.typed.get(name).and_then(|c| channel_value(c).ok()),
        }
    }

    /// Channel `name` as JSON to change in place (`None` when it does not exist); the caller marks it changed.
    pub(crate) fn channel_mut(&mut self, name: &str) -> Result<Option<&mut Value>, CommandError> {
        self.as_json(name)?;
        Ok(self.json.get_mut(name))
    }

    /// Removes channel `name` and marks it changed.
    pub(crate) fn remove(&mut self, name: &str) {
        self.typed.remove(name);
        self.json.remove(name);
        self.changed.insert(name.to_owned());
    }

    /// Moves channel `name` from its typed form to JSON (once).
    fn as_json(&mut self, name: &str) -> Result<(), CommandError> {
        if let Some(c) = self.typed.remove(name) {
            let v = channel_value(&c)?;
            self.json.insert(name.to_owned(), v);
        }
        Ok(())
    }

    /// The local frames whose evaluated values the edit can change, `None` when that is not one finite range of the
    /// first cycle (C32-R1-05). For each changed channel the touched frames are widened to the neighbouring key frames,
    /// among the channel's keys before and after the edit: one on each side for a 1-D curve (a segment depends on its two
    /// keys only) and for `velocity` (whose sub-segments end at its keys and at the motion keyframes), two motion
    /// keyframes for `position` (a TCB tangent reaches one key further, and a keyframe segment's arc length spreads a
    /// change over the whole segment). With no key on one side the hold before the first or after the last key changes,
    /// so the range is unbounded; so it is when it reaches either end of the bar (scene frames outside the bar hold its
    /// ends, 05 §2.10), when the node loops (every cycle repeats the change), and when `position` or `velocity` change
    /// on a node with a `velocityBased` 1-D channel (whose progress is normalised over its whole key segment).
    pub(crate) fn affected(&self, bar: &tt_anim::timing::Bar) -> Option<(f64, f64)> {
        let (lo, hi) = (f64::from(self.from?), f64::from(self.to?));
        if bar.cycle.is_some() {
            return None;
        }
        let velocity = Some(CurveType::VelocityBased);
        let json_velocity = |c: &Value| c.get("curveType").and_then(Value::as_str) == Some("velocityBased");
        let velocity_based = self.src.channels().iter().flat_map(|m| m.values()).any(|c| *c.curve_type() == velocity)
            || self.typed.values().any(|c| *c.curve_type() == velocity)
            || self.json.values().any(json_velocity);
        let (mut a, mut b) = (lo, hi);
        for name in &self.changed {
            let motion = name == "position" || name == "velocity";
            if motion && velocity_based {
                return None;
            }
            let reach = if name == "position" { 2 } else { 1 };
            let mut frames = Vec::new();
            for n in std::iter::once(name.as_str()).chain((name == "velocity").then_some("position")) {
                frames.extend(self.frames_read(n));
                frames.extend(self.frames_now(n));
            }
            frames.sort_by(f64::total_cmp);
            frames.dedup();
            let before: Vec<f64> = frames.iter().copied().filter(|f| *f < lo).collect();
            let after: Vec<f64> = frames.iter().copied().filter(|f| *f > hi).collect();
            let first = *before.get(before.len().saturating_sub(reach))?;
            let last = *after.get(reach.min(after.len()).checked_sub(1)?)?;
            a = a.min(first);
            b = b.max(last);
        }
        (a > 1.0 && b < bar.duration).then_some((a, b))
    }

    /// The key and keyframe frames of a typed channel.
    fn typed_frames(c: &tt_model::entities::channel::Channel) -> Vec<f64> {
        let keys = c.keys().iter().flatten().map(|k| f64::from(*k.frame()));
        let points = c.points().iter().flatten().filter_map(|p| p.frame().map(f64::from));
        keys.chain(points).collect()
    }

    /// The frames of channel `name` as read.
    fn frames_read(&self, name: &str) -> Vec<f64> {
        self.src.channels().as_ref().and_then(|m| m.get(name)).map(Self::typed_frames).unwrap_or_default()
    }

    /// The frames of channel `name` now.
    fn frames_now(&self, name: &str) -> Vec<f64> {
        if let Some(c) = self.typed.get(name) {
            return Self::typed_frames(c);
        }
        let Some(c) = self.json.get(name) else { return Vec::new() };
        let list = |k: &str| c.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        list("keys").iter().chain(list("points").iter()).filter_map(|k| k.get("frame")?.as_f64()).collect()
    }

    /// Whether channel `name` has a key at `local` (read typed where the channel is held typed).
    pub(crate) fn has_key_at(&self, name: &str, local: u32) -> bool {
        match self.typed.get(name) {
            Some(c) => c.keys().iter().flatten().any(|k| *k.frame() == local),
            None => self.keys(name).iter().any(|k| frame_of(k) == Some(local)),
        }
    }

    /// Whether the motion path has a point at `local` (read typed where the channel is held typed).
    pub(crate) fn has_point_at(&self, local: u32) -> bool {
        match self.typed.get("position") {
            Some(c) => c.points().iter().flatten().any(|p| *p.frame() == Some(local)),
            None => self.points().iter().any(|q| frame_of(q) == Some(local)),
        }
    }

    /// The keys of a 1-D channel as JSON (empty when it does not exist).
    pub(crate) fn keys(&self, name: &str) -> Vec<Value> {
        if let Some(c) = self.json.get(name) {
            return c.get("keys").and_then(Value::as_array).cloned().unwrap_or_default();
        }
        let Some(c) = self.typed.get(name) else { return Vec::new() };
        c.keys().iter().flatten().filter_map(|k| tt_model::object::to_json(k).ok()).collect()
    }

    /// The points of the motion path as JSON (empty when there is none).
    pub(crate) fn points(&self) -> Vec<Value> {
        if let Some(c) = self.json.get("position") {
            return c.get("points").and_then(Value::as_array).cloned().unwrap_or_default();
        }
        let Some(c) = self.typed.get("position") else { return Vec::new() };
        c.points().iter().flatten().filter_map(|p| tt_model::object::to_json(p).ok()).collect()
    }

    /// Puts a key of a 1-D channel held typed at `local` (its value replaced when a key is there, else a new key with
    /// the default shape), creating the channel when it does not exist: `false` when the channel is held as JSON or is
    /// not 1-D (the caller edits the JSON).
    pub(crate) fn put_typed(
        &mut self,
        cx: &mut Cx,
        name: &str,
        local: u32,
        value: f64,
        shape: Easing,
    ) -> Result<bool, CommandError> {
        if self.json.contains_key(name) {
            return Ok(false);
        }
        match self.typed.get_mut(name) {
            Some(c) => {
                let Some(keys) = c.keys_mut() else { return Ok(false) };
                match keys.binary_search_by(|k| k.frame().cmp(&local)) {
                    Ok(i) => {
                        if let Some(k) = keys.get_mut(i) {
                            k.set_value(value);
                        }
                    }
                    Err(i) => {
                        let id = cx.new_id(ObjectType::Key)?;
                        keys.insert(i, Key::shaped(id, local, value, shape, constant_default(cx)));
                    }
                }
            }
            None => {
                // The key's id first, then the channel's: the order the JSON path allocates them in.
                let id = cx.new_id(ObjectType::Key)?;
                let key = Key::shaped(id, local, value, shape, constant_default(cx));
                let cid = cx.new_id(ObjectType::Channel)?;
                let c = tt_model::entities::channel::Channel::one_d(
                    cid,
                    name.to_owned(),
                    CurveType::Interpolation,
                    vec![key],
                );
                self.typed.insert(name.to_owned(), c);
            }
        }
        self.changed.insert(name.to_owned());
        self.touch(local);
        Ok(true)
    }

    /// The bone rules every key writer passes through here, at staging (rulings F-116 items 2 and 4): a chained bone's
    /// position channels hold no key (05 line 933, `anim.boneChained`), and every key of a bone's length is more than
    /// 0.01 field (05 line 989, `anim.valueOutOfRange`). Only the channels this edit changed are checked.
    fn check_bone_rules(&self) -> Result<(), CommandError> {
        if *self.src.element_type() != ElementType::Bone {
            return Ok(());
        }
        let values = |name: &str| -> Vec<f64> {
            self.channel_json(name)
                .and_then(|c| c.get("keys").and_then(Value::as_array).cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|k| k.get("value").and_then(Value::as_f64))
                .collect()
        };
        for name in &self.changed {
            match name.as_str() {
                "bone.x" | "bone.y" if self.chained_bone && !values(name).is_empty() => {
                    return Err(super::anim_bone::bone_chained(&self.id, "/channel"));
                }
                "bone.length" => {
                    for v in values(name) {
                        check_value(name, v)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Writes the keys of a 1-D channel as JSON, creating or removing it as needed.
    pub(crate) fn set_keys(&mut self, cx: &mut Cx, name: &str, keys: Vec<Value>) -> Result<(), CommandError> {
        self.changed.insert(name.to_owned());
        if keys.is_empty() {
            self.typed.remove(name);
            self.json.remove(name);
            return Ok(());
        }
        self.as_json(name)?;
        match self.json.get_mut(name) {
            Some(c) => c["keys"] = Value::Array(keys),
            None => {
                let cid = cx.new_id(ObjectType::Channel)?;
                self.json.insert(
                    name.to_owned(),
                    json!({ "id": cid.as_str(), "type": "channel", "rev": 0, "name": name,
                            "curveType": CurveType::Interpolation, "keys": keys }),
                );
            }
        }
        Ok(())
    }

    /// Writes the motion path as JSON, creating or removing the channel as needed.
    pub(crate) fn set_points(&mut self, cx: &mut Cx, points: Vec<Value>) -> Result<(), CommandError> {
        self.changed.insert("position".to_owned());
        if points.is_empty() {
            self.typed.remove("position");
            self.json.remove("position");
            return Ok(());
        }
        self.as_json("position")?;
        match self.json.get_mut("position") {
            Some(c) => c["points"] = Value::Array(points),
            None => {
                let cid = cx.new_id(ObjectType::Channel)?;
                self.json.insert(
                    "position".to_owned(),
                    json!({ "id": cid.as_str(), "type": "channel", "rev": 0, "name": "position", "points": points }),
                );
            }
        }
        Ok(())
    }

    /// Adds the changed channels to `changes`: a channel that existed and still exists, with only its keys changed, as
    /// operations on its keys (design note 5 §3.1 step 2: the model's key fast path takes them; a typed channel's
    /// serialises only its added or changed keys); any other change as the whole channel. An effect's curves are brought
    /// together first: its keyframes hold every animatable parameter (06 §2.10).
    pub(crate) fn stage(&mut self, cx: &mut Cx, changes: &mut Changes) -> Result<(), CommandError> {
        self.check_bone_rules()?;
        super::fx_keyframes::complete(cx, self)?;
        self.write(changes)
    }

    /// Takes the channels of `now`, the element as a patch left it, as what this edit made of the element it read.
    pub(crate) fn adopt(&mut self, now: &Element) {
        self.typed = now.channels().clone().unwrap_or_default();
        self.json.clear();
        let was = self.src.channels().clone().unwrap_or_default();
        let names: BTreeSet<&String> = was.keys().chain(self.typed.keys()).collect();
        self.changed = names.into_iter().filter(|n| was.get(*n) != self.typed.get(*n)).cloned().collect();
    }

    /// Records the frames of the keys and points that differ between the changed channels as read and now; every one of
    /// a channel that is new, gone or of another curve type.
    fn touch_changed(&mut self) {
        let mut frames: BTreeSet<u32> = BTreeSet::new();
        for name in &self.changed {
            let was = self.src.channels().as_ref().and_then(|m| m.get(name));
            let now = self.typed.get(name);
            let whole = was.map(|c| *c.curve_type()) != now.map(|c| *c.curve_type());
            for (a, b) in [(was, now), (now, was)] {
                let keys: HashMap<&str, &Key> =
                    b.into_iter().flat_map(|c| c.keys().iter().flatten()).map(|k| (k.id().as_str(), k)).collect();
                let points: HashMap<&str, &MotionPoint> =
                    b.into_iter().flat_map(|c| c.points().iter().flatten()).map(|p| (p.id().as_str(), p)).collect();
                for k in a.into_iter().flat_map(|c| c.keys().iter().flatten()) {
                    let other = keys.get(k.id().as_str()).copied().filter(|_| !whole);
                    if other != Some(k) {
                        frames.extend(shape_frames(k, other));
                    }
                }
                let mut last = None;
                for p in a.into_iter().flat_map(|c| c.points().iter().flatten()) {
                    last = (*p.frame()).or(last);
                    // A control point without a frame lies between two keyframes: the one before it stands for it, and
                    // the reach of `position` covers the one after.
                    if whole || points.get(p.id().as_str()) != Some(&p) {
                        frames.extend(last);
                    }
                }
            }
        }
        for f in frames {
            self.touch(f);
        }
    }

    /// Adds what is left to write over `now`, the element this edit's changes are already staged in part on.
    pub(crate) fn write_over(
        &mut self,
        now: std::sync::Arc<Element>,
        changes: &mut Changes,
    ) -> Result<(), CommandError> {
        self.existed = now.channels().iter().flat_map(|m| m.keys().cloned()).collect();
        self.src = now;
        self.write(changes)
    }

    /// Adds the changed channels to `changes` as operations over the element as read.
    fn write(&self, changes: &mut Changes) -> Result<(), CommandError> {
        let mut ops = Vec::new();
        let read = self.src.channels().as_ref();
        for name in &self.changed {
            let path = format!("/channels/{}", tt_model::pointer::escape(name));
            let was = read.and_then(|m| m.get(name));
            if let Some(c) = self.typed.get(name) {
                match was.and_then(|o| typed_key_ops(&path, o, c)) {
                    Some(keyed) => ops.extend(keyed?),
                    None => ops.push(op("add", &path, Some(channel_value(c)?))),
                }
            } else if let Some(c) = self.json.get(name) {
                let old = was.map(channel_value).transpose()?;
                match old.as_ref().and_then(|o| key_ops(&path, o, c)) {
                    Some(keyed) => ops.extend(keyed),
                    None => ops.push(op("add", &path, Some(c.clone()))),
                }
            } else if self.existed.contains(name) {
                ops.push(op("remove", &path, None));
                // An effect parameter whose last keyframe went keeps its value as the constant (06 §2.10).
                if let Some(param) = super::fx_params::animated_param(*self.src.element_type(), name)
                    && let Some(k) = was.and_then(|c| c.keys().as_ref()?.last())
                {
                    ops.push(op("add", &format!("/params/{name}"), Some(param.constant(*k.value()))));
                }
            }
        }
        if !ops.is_empty() {
            changes.push(EntryKey::Element(self.id.clone()), ops);
        }
        Ok(())
    }
}

/// [`key_ops`] for a typed channel against the channel as read: the same operations (removes in descending original
/// index, adds at their final index in ascending order, whole-key replaces at their final index), each key serialised
/// only when it is added or changed. `None` when the channels differ otherwise or the kept keys are reordered.
fn typed_key_ops(
    path: &str,
    old: &tt_model::entities::channel::Channel,
    new: &tt_model::entities::channel::Channel,
) -> Option<Result<Vec<PatchOp>, CommandError>> {
    let (ok, nk) = (old.keys().as_ref()?, new.keys().as_ref()?);
    if old.id() != new.id()
        || old.name() != new.name()
        || old.curve_type() != new.curve_type()
        || old.points() != new.points()
        || old.meta() != new.meta()
        || old.ext() != new.ext()
    {
        return None;
    }
    let in_old: std::collections::HashMap<&str, usize> =
        ok.iter().enumerate().map(|(i, k)| (k.id().as_str(), i)).collect();
    let in_new: std::collections::HashSet<&str> = nk.iter().map(|k| k.id().as_str()).collect();
    if in_old.len() != ok.len() || in_new.len() != nk.len() {
        return None;
    }
    let kept_old: Vec<&str> = ok.iter().map(|k| k.id().as_str()).filter(|k| in_new.contains(k)).collect();
    let kept_new: Vec<&str> = nk.iter().map(|k| k.id().as_str()).filter(|k| in_old.contains_key(k)).collect();
    if kept_old != kept_new {
        return None;
    }
    let mut out = Vec::new();
    for (i, k) in ok.iter().enumerate().rev() {
        if !in_new.contains(k.id().as_str()) {
            out.push(op("remove", &format!("{path}/keys/{i}"), None));
        }
    }
    let json = |k: &Key| tt_model::object::to_json(k).map_err(internal);
    for (j, k) in nk.iter().enumerate() {
        if !in_old.contains_key(k.id().as_str()) {
            match json(k) {
                Ok(v) => out.push(op("add", &format!("{path}/keys/{j}"), Some(v))),
                Err(e) => return Some(Err(e)),
            }
        }
    }
    for (j, k) in nk.iter().enumerate() {
        if let Some(i) = in_old.get(k.id().as_str())
            && ok.get(*i) != Some(k)
        {
            match json(k) {
                Ok(v) => out.push(op("replace", &format!("{path}/keys/{j}"), Some(v))),
                Err(e) => return Some(Err(e)),
            }
        }
    }
    Some(Ok(out))
}

/// The operations that turn channel `old` into `new` when only their keys differ (every other member equal) and the
/// keys both keep are in the same order: removes in descending original index, adds at their final index in ascending
/// order, whole-key replaces at their final index (design note 5 §3.1 step 2). `None` otherwise (the whole channel).
fn key_ops(path: &str, old: &Value, new: &Value) -> Option<Vec<PatchOp>> {
    let (o, n) = (old.as_object()?, new.as_object()?);
    let (ok, nk) = (o.get("keys")?.as_array()?, n.get("keys")?.as_array()?);
    if o.len() != n.len() || o.iter().any(|(k, v)| k != "keys" && n.get(k) != Some(v)) {
        return None;
    }
    let id = |k: &Value| k.get("id").and_then(Value::as_str).map(str::to_owned);
    let old_ids: Vec<String> = ok.iter().map(id).collect::<Option<_>>()?;
    let new_ids: Vec<String> = nk.iter().map(id).collect::<Option<_>>()?;
    let in_old: std::collections::HashMap<&str, usize> =
        old_ids.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
    let in_new: std::collections::HashSet<&str> = new_ids.iter().map(String::as_str).collect();
    if in_old.len() != old_ids.len() || in_new.len() != new_ids.len() {
        return None;
    }
    // The kept keys in the same order in both lists.
    let kept_old: Vec<&str> = old_ids.iter().map(String::as_str).filter(|k| in_new.contains(k)).collect();
    let kept_new: Vec<&str> = new_ids.iter().map(String::as_str).filter(|k| in_old.contains_key(k)).collect();
    if kept_old != kept_new {
        return None;
    }
    let mut out = Vec::new();
    for (i, k) in old_ids.iter().enumerate().rev() {
        if !in_new.contains(k.as_str()) {
            out.push(op("remove", &format!("{path}/keys/{i}"), None));
        }
    }
    for (j, k) in new_ids.iter().enumerate() {
        if !in_old.contains_key(k.as_str()) {
            out.push(op("add", &format!("{path}/keys/{j}"), nk.get(j).cloned()));
        }
    }
    for (j, k) in new_ids.iter().enumerate() {
        if let Some(i) = in_old.get(k.as_str())
            && ok.get(*i) != nk.get(j)
        {
            out.push(op("replace", &format!("{path}/keys/{j}"), nk.get(j).cloned()));
        }
    }
    Some(out)
}

/// `anim.changed` (05 §19.4): coalesced into one event per undo step when the call is accepted. `frames` is the scene
/// range the edit can change ([`ChannelEdit::affected`]); without it the event covers every frame.
pub(crate) fn emit_changed(cx: &mut Cx, data: &NodeData, edit: &ChannelEdit) {
    if edit.changed.is_empty() {
        return;
    }
    let span = edit.affected(&data.bar).map(|(a, b)| (data.bar.scene(a), data.bar.scene(b)));
    cx.emit("anim.changed", changed_payload(edit, span));
}

/// The frames that stand for the difference between a key and itself before or after: its own, whose neighbours on both
/// sides then bound the change; or, where the key keeps its frame and its value, a frame inside the one segment its
/// shape differs in, whose two keys bound it.
fn shape_frames(k: &Key, other: Option<&Key>) -> Vec<u32> {
    let f = *k.frame();
    let Some(o) = other.filter(|o| *o.frame() == f && *o.value() == *k.value()) else { return vec![f] };
    let after = |k: &Key| (k.handles().right, *k.easing(), *k.constant_segment());
    let mut frames = Vec::new();
    if o.handles().left != k.handles().left {
        frames.push(f.saturating_sub(1));
    }
    if after(o) != after(k) {
        frames.push(f.saturating_add(1));
    }
    frames
}

/// The `anim.changed` payload of one element's curves.
fn changed_payload(edit: &ChannelEdit, span: Option<(f64, f64)>) -> Value {
    let mut payload = json!({ "nodeIds": [edit.id.as_str()], "channels": edit.changed.iter().collect::<Vec<_>>() });
    if let Some((from, to)) = span {
        payload["frames"] = json!({ "from": from, "to": to });
    }
    payload
}

/// What a step did to the curves and the constants of the elements it changed, as `anim.changed` payloads: read from the
/// documents before and after it, so a command that writes one without the function commands' own event is announced all
/// the same (05 §19.4; ruling G-40 item 2). The union with what the commands announced is the step's one event.
pub(crate) fn animation_events(
    changes: &[crate::types::ChangeRecord],
    before: &Document,
    after: &Document,
) -> Vec<Value> {
    let mut elements: BTreeSet<Id> = BTreeSet::new();
    for c in changes {
        if let Some(l) = after.locate(&c.id).or_else(|| before.locate(&c.id))
            && let EntryKey::Element(id) = &l.entry
            && !elements.contains(id)
        {
            elements.insert(id.clone());
        }
    }
    let mut out = Vec::new();
    // The length of an element without a bar is its scene's, which walks every element: once a scene and document.
    let mut lengths: BTreeMap<(Id, bool), u64> = BTreeMap::new();
    for id in elements {
        // An element the step made or took away is the element events'.
        let (Some(b), Some(a)) = (before.element(&id), after.element(&id)) else { continue };
        let constants = changed_constants(b, a);
        if !constants.is_empty() {
            // A constant holds at every frame: no `frames`.
            out.push(json!({ "nodeIds": [id.as_str()], "channels": constants }));
        }
        if b.channels() == a.channels() {
            continue;
        }
        let Ok(mut edit) = ChannelEdit::read(before, &id) else { continue };
        edit.adopt(a);
        edit.touch_changed();
        if edit.changed.is_empty() {
            continue;
        }
        let mut bar = |doc: &Document, e: &Element, now: bool| {
            let length = match e.duration() {
                Some(_) => 0,
                None => {
                    let scene = super::timing::scene_of(doc, &id).ok()?;
                    *lengths.entry((scene.id().clone(), now)).or_insert_with(|| doc.scene_length(scene))
                }
            };
            Some(tt_anim::timing::Bar::of(e, length))
        };
        // Where the bar changed with the curves, every frame may.
        let span = match (bar(before, b, false), bar(after, a, true)) {
            (Some(was), Some(now)) if was == now => edit.affected(&now).map(|(lo, hi)| (now.scene(lo), now.scene(hi))),
            _ => None,
        };
        out.push(changed_payload(&edit, span));
    }
    out
}

/// The values outside its curves that differ between two states of an element, by the names the commands that own them
/// use. A parameter that went from a curve to its constant, or back, is named by its curve.
fn changed_constants(was: &Element, now: &Element) -> Vec<&'static str> {
    let mut names = Vec::new();
    if let (Some(a), Some(b)) = (was.transform(), now.transform()) {
        let pose = |t: &Transform| (t.offset, t.rotation, t.skew, t.scale, t.rotation_pivot, t.scale_pivot, t.pivot);
        if pose(a) != pose(b) {
            names.push("transform");
        }
        let options = |t: &Transform| {
            (
                (t.keep_proportions, t.rotate_about_pivot, t.apply_pivot_to),
                (t.use_child_drawing_pivot, t.lock_depth, t.orient_to_path),
            )
        };
        if options(a) != options(b) {
            names.push("options");
        }
    }
    let curve = |e: &Element, name: &str| e.channels().as_ref().is_some_and(|m| m.contains_key(name));
    let params = match (was.params(), now.params()) {
        (Some(a), Some(b)) => a.keys().chain(b.keys()).any(|k| a.get(k) != b.get(k) && curve(was, k) == curve(now, k)),
        (a, b) => a != b,
    };
    let runs = |e: &Element| (*e.loops(), *e.loop_type(), *e.cycle_length(), *e.position_loop());
    let (bone, bone_now) = (was.bone().as_ref(), now.bone().as_ref());
    let others = [
        (params, "params"),
        (was.camera() != now.camera(), "camera"),
        (bone.map(|b| &b.rest) != bone_now.map(|b| &b.rest), "bone.rest"),
        (bone.map(|b| &b.influence) != bone_now.map(|b| &b.influence), "bone.influence"),
        (was.skeleton() != now.skeleton(), "skeleton"),
        (runs(was) != runs(now), "loop"),
    ];
    names.extend(others.into_iter().filter(|(differs, _)| *differs).map(|(_, name)| name));
    names
}

/// The channels that changed with the ones a call named, for its answer; `None` when there are none.
pub(crate) fn also_changed<'e>(edits: impl IntoIterator<Item = &'e ChannelEdit>) -> Option<Vec<String>> {
    let names: BTreeSet<&String> = edits.into_iter().flat_map(|e| &e.companions).collect();
    (!names.is_empty()).then(|| names.into_iter().cloned().collect())
}

/// `anim.changed` for static or structural changes.
pub(crate) fn emit_static(cx: &mut Cx, id: &Id, channels: &[&str]) {
    cx.emit("anim.changed", json!({ "nodeIds": [id.as_str()], "channels": channels }));
}

/// The channel names a `channels` parameter names: `scale` and `pivot` stand for their two axes (05 §19.3).
pub(crate) fn channel_names(given: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for c in given {
        match c.as_str() {
            "scale" => out.extend(["scale.x".to_owned(), "scale.y".to_owned()]),
            "pivot" => out.extend(["pivot.x".to_owned(), "pivot.y".to_owned()]),
            other => out.push(other.to_owned()),
        }
    }
    out.dedup();
    out
}

/// Checks a channel id against the node kind (05 §1.6); `position.x/y/z` count as `position`.
pub(crate) fn check_channel(e: &Element, channel: &str) -> Result<(), CommandError> {
    let stored = match channel {
        "position.x" | "position.y" | "position.z" => "position",
        c => c,
    };
    if !e.element_type().allowed_channels().contains(&stored) {
        return Err(unsupported(channel, e, "not a channel of this node kind"));
    }
    Ok(())
}

/// A sound element has no transform to evaluate (05 §18 `anim.notTransformable`). Bones evaluate since M6 C6.3a (05
/// §13.2; design note 11 §2).
pub(crate) fn evaluable(doc: &Document, id: &Id) -> Result<(), CommandError> {
    let e = node(doc, id)?;
    if *e.element_type() == ElementType::Sound {
        return Err(err(
            "anim.notTransformable",
            format!("{} element `{}` is not evaluated", e.element_type().as_str(), e.name()),
            json!({ "elementId": id.as_str(), "elementType": e.element_type().as_str() }),
        ));
    }
    Ok(())
}

/// A partial 3-D point parameter.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Xyz {
    /// X.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    /// Y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// Z.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
}

impl Xyz {
    /// The components as `[Option; 3]`.
    pub(crate) fn parts(&self) -> [Option<f64>; 3] {
        [self.x, self.y, self.z]
    }

    /// Checks every component.
    pub(crate) fn check(&self) -> Result<(), CommandError> {
        for (n, v) in ["x", "y", "z"].iter().zip(self.parts()) {
            if let Some(v) = v {
                check_value(n, v)?;
            }
        }
        Ok(())
    }
}

/// A partial 2-D point parameter.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Xy {
    /// X.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    /// Y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

/// A full 3-D result point.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
pub(crate) struct P3 {
    /// X.
    pub x: f64,
    /// Y.
    pub y: f64,
    /// Z.
    pub z: f64,
}

impl From<[f64; 3]> for P3 {
    fn from(p: [f64; 3]) -> Self {
        Self { x: tt_anim::num::tidy(p[0]), y: tt_anim::num::tidy(p[1]), z: tt_anim::num::tidy(p[2]) }
    }
}

/// A full 2-D result point.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
pub(crate) struct P2 {
    /// X.
    pub x: f64,
    /// Y.
    pub y: f64,
}

impl From<[f64; 2]> for P2 {
    fn from(p: [f64; 2]) -> Self {
        Self { x: tt_anim::num::tidy(p[0]), y: tt_anim::num::tidy(p[1]) }
    }
}
