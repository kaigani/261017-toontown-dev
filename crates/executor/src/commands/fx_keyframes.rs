//! An effect's keyframe holds a value of every animatable parameter together (06 §2.10 lines 218 to 220; rulings G-35
//! item 2 and G-36). A command changes the curves it names; what it stages passes [`complete`], the one place that keeps
//! the curves of an effect keyed at the same frames, whichever command wrote them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use tt_anim::function::{KeyView, evaluate, segment_bezier, split_bezier};
use tt_model::document::Document;
use tt_model::entities::channel::{CurveType, Easing, HandleOffset, Key};
use tt_model::{Id, ObjectType};
use tt_registry::CommandError;

use super::anim_common::{ChannelEdit, default_shape};
use super::anim_path::key_exists;
use super::fx_params::{FxType, Param, constant_of};
use super::timing::{Budget, Changes};
use crate::cx::Cx;

/// What a call did to the keyframes of an effect, read off the curves it changed.
#[derive(Default)]
struct Edited {
    /// Keys moved in time.
    moved: BTreeMap<u32, u32>,
    /// Frames a key was taken from.
    gone: BTreeSet<u32>,
}

/// Brings the curves of an effect together before they are staged:
/// - a key moved in time takes the keyframe with it, so no other curve is bent; onto another keyframe it is refused, as
///   the function commands refuse a key on a key;
/// - a removed key takes the keyframe;
/// - every other frame a curve is keyed at is completed: each parameter gets a key there with the value it already has.
///
/// A parameter whose whole animation the call gave ([`ChannelEdit::whole`]) removes none of the others' keys.
///
/// # Errors
/// `anim.keyExists`; `arg.invalid` for a fraction of a whole parameter; `limit.exceeded` past the work budget.
pub(super) fn complete(cx: &mut Cx, edit: &mut ChannelEdit) -> Result<(), CommandError> {
    let Some(ty) = FxType::of(*edit.source().element_type()) else { return Ok(()) };
    let params: Vec<&'static Param> = ty.animatable().collect();
    if edit.keyframes.is_empty() && !params.iter().any(|p| edit.changed.contains(p.name)) {
        return Ok(());
    }
    let mut budget = Budget::new("completing an effect's keyframes");
    let mut curves: BTreeMap<&'static str, Vec<Key>> = BTreeMap::new();
    let mut edited = Edited::default();
    for p in &params {
        let now = edit.keys_now(p.name)?;
        let was = edit.keys_read(p.name);
        budget.spend(now.len().saturating_add(was.len()))?;
        // A key the call gives a whole parameter is whole, whichever command gives it (06 §3.2).
        if p.whole() && edit.changed.contains(p.name) {
            let kept: HashMap<&str, f64> = was.iter().map(|k| (k.id().as_str(), *k.value())).collect();
            for k in now.iter().filter(|k| kept.get(k.id().as_str()) != Some(k.value())) {
                p.check_whole(*k.value(), "")?;
            }
        }
        if edit.changed.contains(p.name) && !edit.whole.contains_key(p.name) {
            let at: HashMap<&str, u32> = now.iter().map(|k| (k.id().as_str(), *k.frame())).collect();
            let frames: BTreeSet<u32> = now.iter().map(|k| *k.frame()).collect();
            for k in was {
                let from = *k.frame();
                match at.get(k.id().as_str()) {
                    Some(to) if *to != from => {
                        edited.moved.insert(from, *to);
                    }
                    None if !frames.contains(&from) => {
                        edited.gone.insert(from);
                    }
                    _ => {}
                }
            }
        }
        curves.insert(p.name, now);
    }
    for p in &params {
        if let Some(keys) = curves.get_mut(p.name)
            && !edit.whole.contains_key(p.name)
        {
            follow(edit, p, keys, &edited)?;
        }
    }
    let mut frames = edit.keyframes.clone();
    frames.extend(curves.values().flatten().map(|k| *k.frame()));
    budget.spend(frames.len().saturating_mul(params.len()))?;
    for p in &params {
        let Some(keys) = curves.remove(p.name) else { continue };
        let keys = fill(cx, edit, p, keys, &frames)?;
        edit.put_keys(cx, p.name, keys)?;
    }
    Ok(())
}

/// [`complete`] for the effects whose keys a property patch changed (`keys`, by index key): `before` is the document the
/// patch was given, and the patch is already staged.
///
/// # Errors
/// As [`complete`].
pub(super) fn complete_patched(cx: &mut Cx, before: &Document, keys: &[&str]) -> Result<(), CommandError> {
    let mut owners: BTreeSet<Id> = BTreeSet::new();
    for k in keys {
        let channel = before.locate(k).and_then(|l| l.parent.as_deref());
        let element = channel.and_then(|c| before.locate(c)).and_then(|l| l.parent.as_deref());
        owners.extend(element.and_then(|e| Id::parse(e).ok()));
    }
    for id in owners {
        let doc = cx.document()?.clone();
        let Some(now) = doc.element_arc(&id) else { continue };
        if FxType::of(*now.element_type()).is_none() || before.element(&id).is_none() {
            continue;
        }
        let mut edit = ChannelEdit::read(before, &id)?;
        edit.adopt(&now);
        complete(cx, &mut edit)?;
        let mut changes = Changes::default();
        edit.write_over(now, &mut changes)?;
        changes.stage(cx)?;
    }
    Ok(())
}

/// Moves and removes the keys of one parameter with the keyframes they belong to.
fn follow(edit: &ChannelEdit, p: &Param, keys: &mut Vec<Key>, edited: &Edited) -> Result<(), CommandError> {
    if edited.moved.is_empty() && edited.gone.is_empty() {
        return Ok(());
    }
    let was: HashMap<&str, u32> = edit.keys_read(p.name).iter().map(|k| (k.id().as_str(), *k.frame())).collect();
    // A key the call itself moved or made is where it put it.
    let untouched = |k: &Key| was.get(k.id().as_str()) == Some(k.frame());
    keys.retain(|k| !untouched(k) || edited.moved.contains_key(k.frame()) || !edited.gone.contains(k.frame()));
    let mut any = false;
    for k in keys.iter_mut() {
        if let Some(to) = edited.moved.get(k.frame())
            && untouched(k)
        {
            k.set_frame(*to);
            any = true;
        }
    }
    if any {
        keys.sort_by_key(|k| *k.frame());
        if let Some(w) = keys.windows(2).find(|w| w[0].frame() == w[1].frame()) {
            return Err(key_exists(edit.scene_frame(*w[0].frame())));
        }
    }
    Ok(())
}

/// The keys of one parameter with one at each of `frames`: those it lacks have the value its curve has there. A key on a
/// held or a straight segment goes on as the segment does, and one on a spline splits it, so the curve stays what it
/// was; on an eased segment it starts a segment of its own, as a key added to a curve does.
fn fill(
    cx: &mut Cx,
    edit: &ChannelEdit,
    p: &Param,
    keys: Vec<Key>,
    frames: &BTreeSet<u32>,
) -> Result<Vec<Key>, CommandError> {
    if keys.len() == frames.len() {
        return Ok(keys);
    }
    let curve = edit.curve_type(p.name).unwrap_or(CurveType::Interpolation);
    let views: Vec<KeyView> = keys.iter().map(KeyView::from).collect();
    let alone = match edit.whole.get(p.name) {
        Some(Some(v)) => Some(*v),
        // A curve the call took away leaves the value of its last key.
        _ => edit.keys_read(p.name).last().map(|k| *k.value()),
    };
    let alone = alone.or_else(|| constant_of(edit.source(), p.name)).unwrap_or(0.0);
    let mut out: Vec<Key> = Vec::with_capacity(frames.len());
    let mut own = keys.into_iter().peekable();
    for f in frames {
        if let Some(k) = own.next_if(|k| k.frame() == f) {
            out.push(k);
            continue;
        }
        let at = f64::from(*f);
        let there = evaluate(curve, &views, at, None).unwrap_or(alone);
        let value = p.stored(there);
        let id = cx.new_id(ObjectType::Key)?;
        let key = |easing, constant| Key::shaped(id, *f, value, easing, constant);
        let made = match (out.last_mut(), own.peek_mut()) {
            (Some(a), Some(b)) => {
                let easing = a.easing().unwrap_or(Easing::Linear);
                if *a.constant_segment() {
                    key(easing, true)
                } else if curve == CurveType::Spline {
                    let mut k = key(easing, false);
                    if let Some((x, y)) = segment_bezier(curve, &KeyView::from(&*a), &KeyView::from(&*b)) {
                        let [left, right] = split_bezier(x, y, at);
                        let to = |from: (f64, f64), p: (f64, f64)| HandleOffset { dt: p.0 - from.0, dv: p.1 - from.1 };
                        let mid = (at, there);
                        a.set_handles(None, Some(to((x[0], y[0]), left[0])));
                        k.set_handles(Some(to(mid, left[1])), Some(to(mid, right[0])));
                        b.set_handles(Some(to((x[3], y[3]), right[1])), None);
                    }
                    k
                } else if matches!(easing, Easing::Linear | Easing::Constant) {
                    key(easing, false)
                } else {
                    key(default_shape(cx), false)
                }
            }
            // Past the last key the curve holds its value: a handle that reached nothing must not bend it now.
            (Some(a), None) => {
                if curve == CurveType::Spline {
                    a.set_handles(None, Some(HandleOffset::default()));
                }
                key(default_shape(cx), false)
            }
            (None, b) => {
                if curve == CurveType::Spline
                    && let Some(b) = b
                {
                    b.set_handles(Some(HandleOffset::default()), None);
                }
                key(default_shape(cx), false)
            }
        };
        out.push(made);
    }
    Ok(out)
}
