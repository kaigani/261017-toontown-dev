//! Shared parts of the `anim.*` commands (05 §19; M3 C3.2; ADR-0019): node and frame resolution, numeric bounds, the
//! staged edit of an element's `channels`, and evaluator set-up. Command frames are scene frames (05 §19.1.4); keys are
//! stored in local frames (05 §1.6).

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::eval::{EvalError, Evaluator};
use tt_anim::exposure as x;
use tt_anim::node::NodeData;
use tt_model::change::PatchOp;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::channel::{CurveType, Easing, Key};
use tt_model::entities::element::{Element, ElementType};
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
        _ => bound(-MAX_VALUE, MAX_VALUE),
    }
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

/// The staged edit of one element's `channels` map: channels are read, changed as JSON (keeping channel, key and point
/// IDs) and written back one channel at a time; a channel left with no keys is removed (10 §4.12).
pub(crate) struct ChannelEdit {
    pub id: Id,
    pub channels: Map<String, Value>,
    pub changed: BTreeSet<String>,
    /// The channels the element had when read: a channel made and removed within the call stages nothing.
    existed: BTreeSet<String>,
    /// The channels as read, for the affected frame range of `anim.changed`.
    original: Map<String, Value>,
    /// The local frames touched.
    pub from: Option<u32>,
    pub to: Option<u32>,
}

impl ChannelEdit {
    /// Reads the channels of `id`.
    pub(crate) fn read(doc: &Document, id: &Id) -> Result<Self, CommandError> {
        let v = doc.entry_raw_json(&EntryKey::Element(id.clone())).map_err(internal)?;
        let channels = v.get("channels").and_then(Value::as_object).cloned().unwrap_or_default();
        let existed = channels.keys().cloned().collect();
        let original = channels.clone();
        Ok(Self { id: id.clone(), channels, changed: BTreeSet::new(), existed, original, from: None, to: None })
    }

    /// Records a touched local frame.
    pub(crate) fn touch(&mut self, frame: u32) {
        self.from = Some(self.from.map_or(frame, |f| f.min(frame)));
        self.to = Some(self.to.map_or(frame, |f| f.max(frame)));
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
        let frames_of = |c: Option<&Value>| -> Vec<f64> {
            let list = |k: &str| c.and_then(|c| c.get(k)).and_then(Value::as_array).cloned().unwrap_or_default();
            list("keys").iter().chain(list("points").iter()).filter_map(|k| k.get("frame")?.as_f64()).collect()
        };
        let velocity_based = [&self.original, &self.channels]
            .iter()
            .flat_map(|m| m.values())
            .any(|c| c.get("curveType").and_then(Value::as_str) == Some("velocityBased"));
        let (mut a, mut b) = (lo, hi);
        for name in &self.changed {
            let motion = name == "position" || name == "velocity";
            if motion && velocity_based {
                return None;
            }
            let reach = if name == "position" { 2 } else { 1 };
            let mut frames = Vec::new();
            for map in [&self.original, &self.channels] {
                frames.extend(frames_of(map.get(name)));
                if name == "velocity" {
                    frames.extend(frames_of(map.get("position")));
                }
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

    /// The keys of a 1-D channel (empty when it does not exist).
    pub(crate) fn keys(&self, name: &str) -> Vec<Value> {
        self.channels.get(name).and_then(|c| c.get("keys")).and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// The points of the motion path (empty when there is none).
    pub(crate) fn points(&self) -> Vec<Value> {
        self.channels
            .get("position")
            .and_then(|c| c.get("points"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    /// Writes the keys of a 1-D channel, creating or removing it as needed.
    pub(crate) fn set_keys(&mut self, cx: &mut Cx, name: &str, keys: Vec<Value>) -> Result<(), CommandError> {
        self.changed.insert(name.to_owned());
        if keys.is_empty() {
            self.channels.remove(name);
            return Ok(());
        }
        match self.channels.get_mut(name) {
            Some(c) => c["keys"] = Value::Array(keys),
            None => {
                let cid = cx.new_id(ObjectType::Channel)?;
                self.channels.insert(
                    name.to_owned(),
                    json!({ "id": cid.as_str(), "type": "channel", "rev": 0, "name": name,
                            "curveType": CurveType::Interpolation, "keys": keys }),
                );
            }
        }
        Ok(())
    }

    /// Writes the motion path, creating or removing the channel as needed.
    pub(crate) fn set_points(&mut self, cx: &mut Cx, points: Vec<Value>) -> Result<(), CommandError> {
        self.changed.insert("position".to_owned());
        if points.is_empty() {
            self.channels.remove("position");
            return Ok(());
        }
        match self.channels.get_mut("position") {
            Some(c) => c["points"] = Value::Array(points),
            None => {
                let cid = cx.new_id(ObjectType::Channel)?;
                self.channels.insert(
                    "position".to_owned(),
                    json!({ "id": cid.as_str(), "type": "channel", "rev": 0, "name": "position", "points": points }),
                );
            }
        }
        Ok(())
    }

    /// Adds the changed channels to `changes`: a channel that existed and still exists, with only its keys changed, as
    /// operations on its keys (ruling F-29, design note 5 §3.1 step 2: the model's key fast path takes them); any other
    /// change as the whole channel.
    pub(crate) fn stage(&self, changes: &mut Changes) {
        let mut ops = Vec::new();
        for name in &self.changed {
            let path = format!("/channels/{}", tt_model::pointer::escape(name));
            match self.channels.get(name) {
                Some(c) => match self.original.get(name).and_then(|o| key_ops(&path, o, c)) {
                    Some(keyed) => ops.extend(keyed),
                    None => ops.push(op("add", &path, Some(c.clone()))),
                },
                None if self.existed.contains(name) => ops.push(op("remove", &path, None)),
                None => {}
            }
        }
        if !ops.is_empty() {
            changes.push(EntryKey::Element(self.id.clone()), ops);
        }
    }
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
    let frames = match edit.affected(&data.bar) {
        Some((a, b)) => json!({ "from": data.bar.scene(a), "to": data.bar.scene(b) }),
        None => Value::Null,
    };
    let mut payload = json!({ "nodeIds": [edit.id.as_str()], "channels": edit.changed.iter().collect::<Vec<_>>() });
    if !frames.is_null() {
        payload["frames"] = frames;
    }
    cx.emit("anim.changed", payload);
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

/// The world position of `id` as evaluated is unavailable for bones in C3.2 (M6 C6.3).
pub(crate) fn evaluable(doc: &Document, id: &Id) -> Result<(), CommandError> {
    let e = node(doc, id)?;
    if matches!(e.element_type(), ElementType::Sound | ElementType::Bone) {
        let mut error = err(
            "anim.notTransformable",
            format!("{} element `{}` is not evaluated", e.element_type().as_str(), e.name()),
            json!({ "elementId": id.as_str(), "elementType": e.element_type().as_str() }),
        );
        if *e.element_type() == ElementType::Bone {
            error = error.hint("bone kinematics are M6 C6.3");
        }
        return Err(error);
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
