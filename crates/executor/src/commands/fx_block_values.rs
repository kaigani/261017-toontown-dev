//! The values of one particle block as `fx.params.*` and `fx.keyframe.*` read and write them (06 §2.10, §3.8.4; design
//! note reviews/M7-design-particles.md §4; M7 C7.3a). The rules are those of every other effect, for one block: a
//! keyframe holds all eight values together (rulings G-35 item 2 and G-36), and the first one is made by
//! `fx.keyframe.add` only. A block's keyframes are in scene frames and straight between each other, as 06 §8.4 writes
//! them; they are no curves of the function editor (SI-275).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tt_model::entities::effect::{DynamicParam, FrameValue};
use tt_registry::{CommandError, codes};

use super::anim_common::frame_invalid;
use super::anim_path::key_exists;
use super::fx_block::{self, Open, open_block, open_effect};
use super::fx_blocks::{Block, value_at};
use super::fx_params::{BLOCK_FIXED, BLOCK_VALUES, FxType, Param};
use super::timing::{Budget, err, to_json};
use crate::cx::Cx;

/// A block with the frame a call reads or writes it at.
pub(crate) struct At {
    pub open: Open,
    /// The frame asked for.
    asked: i64,
    /// The nearest frame of the block to it.
    pub frame: u32,
    /// Whether the call gave a frame.
    given: bool,
}

impl At {
    /// The block a call names, else the one that shows the frame, else the one nearest to it; the frame is the one given,
    /// else the current one.
    ///
    /// # Errors
    /// `fx.notFound`, `fx.wrongType`.
    pub(crate) fn find(cx: &Cx, effect: &str, block: Option<&str>, frame: Option<i64>) -> Result<Self, CommandError> {
        let (id, ty, blocks) = open_effect(cx, effect, "/effectId")?;
        let asked = frame.unwrap_or_else(|| i64::from(cx.app().frame));
        let at = match block {
            Some(r) => {
                let b = open_block(cx, r, "/blockId")?;
                if b.effect != id {
                    return Err(err(
                        "fx.notFound",
                        "the block belongs to another effect",
                        json!({ "pointer": "/blockId", "ref": r, "effectId": b.effect.as_str() }),
                    ));
                }
                b.at
            }
            None => {
                let first = blocks.span().map_or(1, |s| i64::from(s.0));
                blocks.at(asked).unwrap_or(if asked < first { 0 } else { blocks.list.len().saturating_sub(1) })
            }
        };
        let b = blocks.list.get(at).ok_or_else(|| {
            err("fx.notFound", "the effect has no blocks", json!({ "pointer": "/effectId", "effectId": id.as_str() }))
                .hint("fx.block.add gives it one")
        })?;
        let frame_there = asked.clamp(i64::from(b.first()), i64::from(b.last())) as u32;
        Ok(Self { open: Open { effect: id, ty, blocks, at }, asked, frame: frame_there, given: frame.is_some() })
    }

    /// The frame a keyframe is written at: one given outside the block is refused, and so is the current one unless
    /// `hold` takes the nearest inside, as the properties show it.
    ///
    /// # Errors
    /// `fx.frameOutsideSpan`.
    pub(crate) fn key(&self, hold: bool) -> Result<u32, CommandError> {
        if i64::from(self.frame) == self.asked || (hold && !self.given) {
            return Ok(self.frame);
        }
        let b = self.open.block()?;
        Err(outside(b, self.asked, "/frame"))
    }
}

fn outside(b: &Block, frame: i64, at: &str) -> CommandError {
    err(
        "fx.frameOutsideSpan",
        format!("frame {frame} is outside the block's frames {} to {}", b.first(), b.last()),
        json!({ "pointer": at, "frame": frame, "startFrame": b.first(), "endFrame": b.last(), "blockId": b.id.as_str() }),
    )
}

/// A keyframed value at a frame as JSON.
fn number(b: &Block, p: &Param, frame: u32) -> Value {
    p.number(b.dynamic.get(p.name).map_or(0.0, |v| value_at(v, f64::from(frame))))
}

/// The eight keyframed values at a frame.
pub(crate) fn keyed_values(b: &Block, frame: u32) -> Map<String, Value> {
    BLOCK_VALUES.iter().map(|p| (p.name.to_owned(), number(b, p, frame))).collect()
}

/// Every value at a frame, the settings included.
///
/// # Errors
/// `internal` when a setting cannot be written as JSON.
pub(crate) fn values(b: &Block, frame: u32) -> Result<Map<String, Value>, CommandError> {
    let fixed = to_json(&b.fixed)?;
    let mut out: Map<String, Value> =
        BLOCK_FIXED.iter().filter_map(|p| Some((p.name.to_owned(), fixed.get(p.name)?.clone()))).collect();
    out.extend(keyed_values(b, frame));
    Ok(out)
}

// ----- writing ------------------------------------------------------------------------------------------------------

/// A value given for a keyframed parameter.
#[derive(Debug, Clone, PartialEq)]
enum Given {
    Number(f64),
    Keys(Vec<FrameValue>),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyGiven {
    frame: f64,
    value: f64,
    #[serde(default)]
    interpolation: Option<String>,
}

/// What a call gives a block: its settings, and its keyframed values.
#[derive(Debug, Default)]
pub(crate) struct Values {
    /// Where the object is in the call.
    pointer: String,
    fixed: Map<String, Value>,
    keyed: Vec<(&'static Param, Given)>,
}

impl Values {
    /// Whether a plain number is given for a keyframed value.
    fn numbers(&self) -> bool {
        self.keyed.iter().any(|(_, g)| matches!(g, Given::Number(_)))
    }
}

/// Reads the members of a value object; those held to their range go into `clamped`.
///
/// # Errors
/// `fx.unknownParameter`, the range refusals, `fx.notAnimatable`, `fx.frameOutsideSpan`, `arg.invalid`.
pub(crate) fn given(
    b: &Block,
    ty: FxType,
    values: &Map<String, Value>,
    pointer: &str,
    clamp: bool,
    clamped: &mut Vec<String>,
    budget: &mut Budget,
) -> Result<Values, CommandError> {
    let mut out = Values { pointer: pointer.to_owned(), ..Values::default() };
    for (name, v) in values {
        let at = format!("{pointer}/{}", tt_model::pointer::escape(name));
        let Some(p) = BLOCK_VALUES.iter().find(|p| p.name == name) else {
            if v.get("keyframes").is_some() && BLOCK_FIXED.iter().any(|p| p.name == name) {
                return Err(err(
                    "fx.notAnimatable",
                    format!("`{name}` takes no keyframes"),
                    json!({ "pointer": at, "param": name }),
                ));
            }
            if !BLOCK_FIXED.iter().any(|p| p.name == name) && name != "spriteSetId" {
                return Err(unknown(name, &at, ty));
            }
            out.fixed.insert(name.clone(), v.clone());
            continue;
        };
        let g = match v.get("keyframes") {
            Some(list) => Given::Keys(keys(b, p, list, clamp, clamped, &at, budget)?),
            None => {
                let n = v.get("value").unwrap_or(v).as_f64().ok_or_else(|| {
                    err(codes::ARG_INVALID, format!("`{name}` takes a number"), json!({ "pointer": at, "param": name }))
                })?;
                Given::Number(p.check_number(n, clamp, clamped, &at)?)
            }
        };
        out.keyed.push((p, g));
    }
    Ok(out)
}

fn unknown(name: &str, at: &str, ty: FxType) -> CommandError {
    let known: Vec<&str> = BLOCK_FIXED.iter().chain(BLOCK_VALUES).map(|p| p.name).chain(["spriteSetId"]).collect();
    err(
        "fx.unknownParameter",
        format!("a particle block has no parameter `{name}`"),
        json!({ "pointer": at, "param": name, "effectType": ty.as_str(), "known": known }),
    )
    .hint("fx.types.get with a particleType lists a block's parameters")
}

/// Checks a whole animation of one value, sorted by frame.
fn keys(
    b: &Block,
    p: &Param,
    list: &Value,
    clamp: bool,
    clamped: &mut Vec<String>,
    at: &str,
    budget: &mut Budget,
) -> Result<Vec<FrameValue>, CommandError> {
    let bad = |pointer: &str, why: String| err(codes::ARG_INVALID, why, json!({ "pointer": pointer, "param": p.name }));
    let most = b.fixed.duration as usize;
    let rows = list
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= most)
        .ok_or_else(|| bad(at, format!("`keyframes` is a list of 1 to {most} keyframes, one a frame of the block")))?;
    budget.spend(rows.len())?;
    let mut out: BTreeMap<u32, f64> = BTreeMap::new();
    for (i, row) in rows.iter().enumerate() {
        let here = format!("{at}/keyframes/{i}");
        let k: KeyGiven = serde_json::from_value(row.clone())
            .map_err(|e| bad(&here, format!("a keyframe is {{frame, value}}: {e}")))?;
        if k.frame != k.frame.floor() {
            return Err(bad(&format!("{here}/frame"), "a keyframe's frame is a whole number".to_owned()));
        }
        if k.interpolation.as_deref().is_some_and(|i| i != "linear") {
            return Err(bad(
                &format!("{here}/interpolation"),
                "a block's values go straight from keyframe to keyframe: `linear` only (SI-275)".to_owned(),
            ));
        }
        let value = p.check_number(k.value, clamp, clamped, &format!("{here}/value"))?;
        let frame = k.frame as i64;
        if !b.shows(frame) {
            return Err(outside(b, frame, &format!("{here}/frame")));
        }
        if out.insert(frame as u32, value).is_some() {
            return Err(bad(at, "two keyframes of one parameter are at the same frame".to_owned()));
        }
    }
    Ok(out.into_iter().map(|(frame, value)| FrameValue { frame, value }).collect())
}

/// Where plain numbers go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Where {
    /// By the rule of 06 §2.10: constants while the block has no keyframe, else this frame's keyframe.
    Frame(u32),
    /// This frame's keyframe, made when there is none, also the first one.
    Key(u32),
    /// Everywhere: every keyframe goes, and a value not given keeps what it was at this frame.
    Everywhere(u32),
}

/// Gives a block without keyframes whole values by name, as a preset has them.
pub(crate) fn lay(b: &mut Block, values: Vec<(&str, DynamicParam)>) {
    let of = |(name, v): (&str, DynamicParam)| {
        let g = match v {
            DynamicParam::Value { value } => Given::Number(value),
            DynamicParam::Keyframes { keyframes } => Given::Keys(keyframes),
        };
        Some((BLOCK_VALUES.iter().find(|p| p.name == name)?, g))
    };
    let given: Vec<_> = values.into_iter().filter_map(of).collect();
    let first = b.first();
    write(b, &given, Where::Frame(first));
}

/// Gives a new block the values of a call. A plain one stands over the animation a preset gave the parameter.
pub(crate) fn fill(b: &mut Block, values: &Values) {
    let (first, animated) = (b.first(), !b.keyed().is_empty());
    let whole = |(p, g): &(&'static Param, Given)| match g {
        Given::Number(value) if animated => (*p, Given::Keys(vec![FrameValue { frame: first, value: *value }])),
        _ => (*p, g.clone()),
    };
    let given: Vec<_> = values.keyed.iter().map(whole).collect();
    write(b, &given, Where::Frame(first));
}

/// Gives a block the keyframed values and answers whether it made a keyframe.
fn write(b: &mut Block, given: &[(&'static Param, Given)], at: Where) -> bool {
    let was = b.keyed();
    if let Where::Everywhere(t) = at {
        for p in BLOCK_VALUES {
            let value = b.dynamic.get(p.name).map_or(0.0, |v| value_at(v, f64::from(t)));
            b.dynamic.insert(p.name.to_owned(), DynamicParam::Value { value });
        }
    }
    for (p, g) in given {
        if let Given::Keys(keyframes) = g {
            b.dynamic.insert(p.name.to_owned(), DynamicParam::Keyframes { keyframes: keyframes.clone() });
        }
    }
    let key = match at {
        Where::Key(t) => Some(t),
        Where::Frame(t) if !was.is_empty() => Some(t),
        _ => None,
    };
    let mut made = false;
    if let Some(t) =
        key.filter(|_| matches!(at, Where::Key(_)) || given.iter().any(|(_, g)| matches!(g, Given::Number(_))))
    {
        made = !was.contains(&t);
        for p in BLOCK_VALUES {
            let value = given.iter().find_map(|(q, g)| match g {
                Given::Number(v) if *q == p => Some(*v),
                _ => None,
            });
            set_key(b, p.name, t, value);
        }
    } else {
        for (p, g) in given {
            if let Given::Number(value) = g {
                b.dynamic.insert(p.name.to_owned(), DynamicParam::Value { value: *value });
            }
        }
    }
    complete(b);
    push_speeds(b, given);
    made
}

/// A keyframe of one value: the value given, else the one it has there.
fn set_key(b: &mut Block, name: &str, frame: u32, value: Option<f64>) {
    let Some(p) = b.dynamic.get_mut(name) else { return };
    let value = value.unwrap_or_else(|| value_at(p, f64::from(frame)));
    let mut keys = match p {
        DynamicParam::Keyframes { keyframes } => std::mem::take(keyframes),
        DynamicParam::Value { .. } => Vec::new(),
    };
    match keys.binary_search_by_key(&frame, |k| k.frame) {
        Ok(i) => {
            if let Some(k) = keys.get_mut(i) {
                k.value = value;
            }
        }
        Err(i) => keys.insert(i, FrameValue { frame, value }),
    }
    *p = DynamicParam::Keyframes { keyframes: keys };
}

/// Brings the eight values together: each has a keyframe wherever one of them has (06 §2.10; G-36). Straight between
/// its keyframes, a value keeps its curve by it.
fn complete(b: &mut Block) {
    let frames: BTreeSet<u32> = b.keyed();
    if frames.is_empty() {
        return;
    }
    for p in b.dynamic.values_mut() {
        let keyframes = frames.iter().map(|f| FrameValue { frame: *f, value: value_at(p, f64::from(*f)) }).collect();
        *p = DynamicParam::Keyframes { keyframes };
    }
}

/// 06 §3.8.4: the least speed is at most the greatest; the one set past the other takes it along. With both given the
/// greatest goes along. Both have the same keyframes, so it holds between them too.
fn push_speeds(b: &mut Block, given: &[(&'static Param, Given)]) {
    let set = |name: &str| given.iter().any(|(p, _)| p.name == name);
    let follows = if set("speedMax") && !set("speedMin") { "speedMin" } else { "speedMax" };
    let keys = |b: &Block, name: &str| match b.dynamic.get(name) {
        Some(DynamicParam::Keyframes { keyframes }) => keyframes.clone(),
        Some(DynamicParam::Value { value }) => vec![FrameValue { frame: 0, value: *value }],
        None => Vec::new(),
    };
    let (least, greatest) = (keys(b, "speedMin"), keys(b, "speedMax"));
    let held = |(lo, hi): (&FrameValue, &FrameValue)| {
        let value = if follows == "speedMin" { lo.value.min(hi.value) } else { hi.value.max(lo.value) };
        FrameValue { frame: lo.frame, value }
    };
    let next: Vec<FrameValue> = least.iter().zip(&greatest).map(held).collect();
    let next = match (b.dynamic.get(follows), next.first()) {
        (Some(DynamicParam::Value { .. }), Some(k)) => DynamicParam::Value { value: k.value },
        (Some(DynamicParam::Keyframes { .. }), Some(_)) => DynamicParam::Keyframes { keyframes: next },
        _ => return,
    };
    b.dynamic.insert(follows.to_owned(), next);
}

/// Sets a block's values, the settings by `fx.block.set`'s rules, and answers whether a keyframe was made.
///
/// # Errors
/// Those of `fx.block.set`; the staging's refusals.
pub(crate) fn set(
    cx: &mut Cx,
    at: &mut At,
    values: &Values,
    how: Where,
    clamp: bool,
    clamped: &mut Vec<String>,
) -> Result<bool, CommandError> {
    if !values.keyed.is_empty() || !matches!(how, Where::Frame(_)) {
        at.open.block()?.type_here()?;
    }
    fx_block::apply_fixed(&mut at.open, &values.fixed, &values.pointer, clamp, clamped)?;
    let made = write(at.open.block_mut()?, &values.keyed, how);
    fx_block::store(cx, &at.open.effect, &at.open.blocks)?;
    Ok(made)
}

/// Moves a block's keyframe, which holds its eight values together, to another frame of the block: by the rules a
/// keyframe of any other effect moves by (`anim.key.move`).
///
/// # Errors
/// `anim.frameInvalid` without a keyframe there, past a neighbouring one or out of the block; `anim.keyExists`;
/// `doc.unknownValue`; the staging's refusals.
pub(crate) fn move_key(cx: &mut Cx, effect: &str, from: i64, to: i64) -> Result<(), CommandError> {
    let mut at = At::find(cx, effect, None, Some(from))?;
    let b = at.open.block()?;
    b.type_here()?;
    let keyed = b.keyed();
    let Some(old) = u32::try_from(from).ok().filter(|f| keyed.contains(f)) else {
        return Err(frame_invalid(from as f64, "no key at this frame"));
    };
    if !b.shows(to) {
        return Err(frame_invalid(to as f64, "a keyframe stays inside its block"));
    }
    let new = to as u32;
    if new == old {
        return Ok(());
    }
    if keyed.contains(&new) {
        return Err(key_exists(to as f64));
    }
    if keyed.range(old.min(new)..=old.max(new)).count() > 1 {
        return Err(frame_invalid(to as f64, "the move would cross a neighbouring key"));
    }
    for p in at.open.block_mut()?.dynamic.values_mut() {
        if let DynamicParam::Keyframes { keyframes } = p {
            for k in keyframes.iter_mut().filter(|k| k.frame == old) {
                k.frame = new;
            }
        }
    }
    fx_block::store(cx, &at.open.effect, &at.open.blocks)
}

/// Gives a new block the values of the call that made it, the settings by `fx.block.set`'s rules.
///
/// # Errors
/// Those of `fx.block.set`.
pub(crate) fn settle(at: &mut At, values: &Values) -> Result<(), CommandError> {
    fx_block::apply_fixed(&mut at.open, &values.fixed, &values.pointer, false, &mut Vec::new())?;
    fill(at.open.block_mut()?, values);
    Ok(())
}

/// Whether setting these values writes a keyframe, and not constants only.
pub(crate) fn writes_key(b: &Block, values: &Values) -> bool {
    !b.keyed().is_empty() && values.numbers()
}

/// The first keyframed value given as a whole animation.
pub(crate) fn first_animation(values: &Values) -> Option<&'static str> {
    values.keyed.iter().find(|(_, g)| matches!(g, Given::Keys(_))).map(|(p, _)| p.name)
}

/// The first setting given.
pub(crate) fn first_fixed(values: &Values) -> Option<&str> {
    values.fixed.keys().next().map(String::as_str)
}

/// Takes the keyframe at a frame from every value; with the last one gone they keep what they had there. Answers whether
/// there was one, and whether none is left.
pub(crate) fn remove_key(b: &mut Block, frame: u32) -> (bool, bool) {
    if !b.keyed().contains(&frame) {
        return (false, b.keyed().is_empty());
    }
    for p in b.dynamic.values_mut() {
        let here = value_at(p, f64::from(frame));
        if let DynamicParam::Keyframes { keyframes } = p {
            keyframes.retain(|k| k.frame != frame);
            if keyframes.is_empty() {
                *p = DynamicParam::Value { value: here };
            }
        }
    }
    (true, b.keyed().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tt_fx::types::Kind;
    use tt_model::entities::effect::ParticleType;

    fn block() -> Block {
        let id = tt_model::IdGenerator::seeded(1, 1).next(tt_model::ObjectType::ParticleBlock).expect("an id");
        Block::new(id, Kind::new(ParticleType::Snow, None).expect("snow"), 1, 5, 20)
    }

    fn param(name: &str) -> &'static Param {
        BLOCK_VALUES.iter().find(|p| p.name == name).expect("a value")
    }

    fn at(b: &Block, name: &str, frame: u32) -> f64 {
        number(b, param(name), frame).as_f64().expect("a number")
    }

    #[test]
    fn a_keyframe_holds_every_value_together() {
        let mut b = block();
        assert!(!write(&mut b, &[(param("scale"), Given::Number(50.0))], Where::Frame(9)));
        assert!(b.keyed().is_empty(), "a constant while there is no keyframe");
        assert!(write(&mut b, &[], Where::Key(5)));
        assert!(write(&mut b, &[(param("scale"), Given::Number(150.0))], Where::Frame(15)));
        assert!(b.dynamic.values().all(|p| matches!(p, DynamicParam::Keyframes { keyframes } if keyframes.len() == 2)));
        assert_eq!((at(&b, "scale", 5), at(&b, "scale", 10), at(&b, "scale", 24)), (50.0, 100.0, 150.0));
        // A whole animation of one value gives the others keyframes there, and takes none of theirs.
        let keys = vec![FrameValue { frame: 8, value: 1.0 }, FrameValue { frame: 20, value: 3.0 }];
        write(&mut b, &[(param("intensity"), Given::Keys(keys))], Where::Frame(8));
        assert_eq!(b.keyed(), BTreeSet::from([5, 8, 15, 20]));
        assert_eq!((at(&b, "intensity", 14), at(&b, "scale", 10)), (2.0, 100.0));
        assert_eq!(remove_key(&mut b, 6), (false, false));
        for f in [5, 8, 15] {
            assert_eq!(remove_key(&mut b, f), (true, false));
        }
        assert_eq!(remove_key(&mut b, 20), (true, true));
        assert_eq!(b.dynamic["intensity"], DynamicParam::Value { value: 3.0 });
    }

    #[test]
    fn a_speed_set_past_the_other_takes_it_along() {
        let mut b = block();
        write(&mut b, &[(param("speedMin"), Given::Number(9.0))], Where::Frame(5));
        assert_eq!((at(&b, "speedMin", 5), at(&b, "speedMax", 5)), (9.0, 9.0));
        write(&mut b, &[(param("speedMax"), Given::Number(4.0))], Where::Frame(5));
        assert_eq!((at(&b, "speedMin", 5), at(&b, "speedMax", 5)), (4.0, 4.0));
        write(&mut b, &[], Where::Key(5));
        write(&mut b, &[(param("speedMin"), Given::Number(8.0))], Where::Frame(15));
        for f in 5..=24 {
            assert!(at(&b, "speedMin", f) <= at(&b, "speedMax", f), "frame {f}");
        }
        assert_eq!((at(&b, "speedMax", 5), at(&b, "speedMax", 15)), (4.0, 8.0));
    }

    #[test]
    fn made_static_every_value_keeps_the_frame_s() {
        let mut b = block();
        write(&mut b, &[(param("scale"), Given::Number(10.0))], Where::Key(5));
        write(&mut b, &[(param("scale"), Given::Number(20.0))], Where::Key(15));
        write(&mut b, &[(param("intensity"), Given::Number(7.0))], Where::Everywhere(10));
        assert!(b.keyed().is_empty());
        assert_eq!((at(&b, "scale", 5), at(&b, "intensity", 5)), (15.0, 7.0));
    }
}
