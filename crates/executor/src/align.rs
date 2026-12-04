//! Verified replay of history patches (ADR-0013 §4).
//!
//! An undo step stores the canonical undo and redo patches `Document::with_patched_entries` returned when the step
//! committed (C11-R6-01). Every operation carries `oldValue`, but the model checks it only where an `add` overwrites a
//! member; `replace` and `remove` apply to whatever is there. A replay therefore first checks every precondition
//! itself: the value at each `replace`/`remove` path must equal the stored `oldValue` **modulo the `rev` fields of
//! model objects** (inside values, and an operation on a model object's `rev` member itself) (revisions are stamped after each commit and again by every undo and redo, REV-03, so a stored
//! value may name an older `rev`). A difference in content is `history.diverged` — the live document is not the
//! state the step was recorded against — and nothing is applied. Matching preconditions are rewritten to the live
//! value, so the model's own checks hold too; the values the patch writes are unchanged (restored objects carry their
//! old revisions until the replay stamps them).
//!
//! Cost: the entry's JSON is read once per replayed entry (for a patch of an element's channels alone, only those
//! channels: ruling F-59 item 3). Operations are checked against it directly unless the patch inserts into or removes
//! from an array (later indices shift) or addresses one value twice (an atomic batch's steps on one property), in which
//! case each operation is applied to a working copy before the next is checked.

use serde_json::{Value, json};
use tt_model::ObjectType;
use tt_model::change::{self, PatchOp};
use tt_model::document::{Document, EntryKey};
use tt_registry::CommandError;

/// A model object value (`type` names an object type) carrying a `rev`.
fn is_object_with_rev(m: &serde_json::Map<String, Value>) -> bool {
    m.contains_key("rev") && m.get("type").and_then(Value::as_str).and_then(ObjectType::parse).is_some()
}

/// The value with the `rev` of every model object removed.
fn without_revs(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let strip = is_object_with_rev(m);
            Value::Object(
                m.iter()
                    .filter(|(k, _)| !(strip && k.as_str() == "rev"))
                    .map(|(k, v)| (k.clone(), without_revs(v)))
                    .collect(),
            )
        }
        Value::Array(a) => Value::Array(a.iter().map(without_revs).collect()),
        other => other.clone(),
    }
}

/// Whether an operation inserts into or removes from an array (later array indices shift).
fn shifts(op: &PatchOp) -> bool {
    matches!(op.op, "add" | "remove" | "move" | "copy")
        && op.path.rsplit_once('/').is_some_and(|(_, last)| last == "-" || last.parse::<usize>().is_ok())
}

/// Whether two operations address the same value or one inside the other (a later precondition then depends on an
/// earlier operation: e.g. two batch steps replacing the same property, undone in reverse order).
fn overlapping(patch: &[PatchOp]) -> bool {
    let mut paths: Vec<&str> = patch.iter().map(|o| o.path.as_str()).collect();
    paths.sort_unstable();
    paths.windows(2).any(|w| w[0] == w[1] || w[1].starts_with(&format!("{}/", w[0])) || w[0].is_empty())
}

fn diverged(entry: &EntryKey, op: &PatchOp, reason: &str) -> CommandError {
    CommandError::with_details(
        "history.diverged",
        format!("the document is not in the state this history step was recorded against: {reason} at `{}`", op.path),
        json!({ "entry": format!("{entry:?}"), "pointer": op.path, "op": op.op }),
    )
}

fn checked(op: &PatchOp) -> bool {
    op.old_value.is_some() && op.range.is_none() && matches!(op.op, "replace" | "remove" | "add")
}

/// The patch with every `oldValue` precondition checked against the live entry modulo revisions and rewritten to the
/// live value.
///
/// # Errors
/// `history.diverged` when a precondition differs in content or names a missing value; `ref.notFound` for a missing
/// entry; a patch error if an operation does not apply.
pub(crate) fn prepare(doc: &Document, entry: &EntryKey, patch: &[PatchOp]) -> Result<Vec<PatchOp>, CommandError> {
    if !patch.iter().any(checked) {
        return Ok(patch.to_vec());
    }
    // A patch of an element's channels alone (the key edits' undo and redo) is checked against those channels, not the
    // whole entry serialised and copied at each operation (ruling F-59 item 3); a refusal there is reported by the
    // whole entry's check, and test builds compare a success with it.
    let fast = typed_items(doc, entry, patch).or_else(|| {
        let (mut parts, slots) = channels_parts(doc, entry, patch)?;
        prepare_on(&mut parts, &|i| slots.get(i).copied().unwrap_or(0), entry, patch).ok()
    });
    if let Some(out) = fast {
        #[cfg(any(debug_assertions, feature = "commit-oracle"))]
        {
            let whole = prepare_on(&mut [doc.entry_raw_json(entry)?], &|_| 0, entry, patch)?;
            if whole != out {
                return Err(CommandError::internal(
                    "the replay's channel check differs from the whole entry's (ruling F-59 item 3)",
                ));
            }
        }
        return Ok(out);
    }
    // An entry the step created (redo) or removes (undo) is added or removed by a root operation of the same merged
    // patch, next to the settle pass's patch of its content.
    let cur = if doc.has_entry(entry) { doc.entry_raw_json(entry)? } else { Value::Null };
    prepare_on(&mut [cur], &|_| 0, entry, patch)
}

/// A patch that only removes or replaces whole keys or motion points of an element's channels, or replaces a member of
/// one (the undo of a key add, the redo of a key remove, a key move's replay), each item addressed once, checked against
/// the typed items themselves (a position mapped back through the patch's earlier removals): each item serialised alone
/// (as in the entry) and compared modulo revisions. `None` for any other patch, or when an item differs (the whole
/// entry's check then reports it).
fn typed_items(doc: &Document, entry: &EntryKey, patch: &[PatchOp]) -> Option<Vec<PatchOp>> {
    let EntryKey::Element(id) = entry else { return None };
    let held = doc.element(id)?.channels().as_ref()?;
    // Per list: the original positions of the items removed so far (ascending), and of every item addressed so far.
    let mut lists: Vec<(&str, Vec<usize>, Vec<usize>)> = Vec::new();
    // The channels addressed whole.
    let mut whole: Vec<&str> = Vec::new();
    let mut out = Vec::with_capacity(patch.len());
    for op in patch {
        if !matches!(op.op, "remove" | "replace") || op.from.is_some() || op.range.is_some() {
            return None;
        }
        let old = op.old_value.as_ref()?;
        let rest = op.path.strip_prefix("/channels/")?;
        let (escaped, tail) = match rest.split_once('/') {
            Some((e, t)) => (e, Some(t)),
            None => (rest, None),
        };
        let name = tt_model::pointer::parse(&format!("/{escaped}")).ok()?.into_iter().next()?;
        // A whole channel removed or replaced (the undo of a key add that created the node's motion path): that channel
        // alone serialised, and no other operation of the patch may reach it.
        let channel_scope = &op.path[..op.path.len() - tail.map_or(0, |t| t.len() + 1)];
        if whole.contains(&channel_scope) {
            return None;
        }
        let Some(tail) = tail else {
            if lists
                .iter()
                .any(|(s, _, _)| s.starts_with(channel_scope) && s.as_bytes().get(channel_scope.len()) == Some(&b'/'))
            {
                return None;
            }
            whole.push(channel_scope);
            let live = serde_json::to_value(held.get(&name)?).ok()?;
            if without_revs(&live) != without_revs(old) {
                return None;
            }
            let mut op = op.clone();
            op.old_value = Some(live);
            out.push(op);
            continue;
        };
        let (list, at) = tail.split_once('/')?;
        let (index, member) = match at.split_once('/') {
            Some((i, m)) => (i, Some(m)),
            None => (at, None),
        };
        let index: usize = index.parse().ok()?;
        // A whole item may be removed or replaced; a member only replaced, and not a revision (the whole entry's check
        // treats a model object's `rev` as bookkeeping).
        if member.is_some_and(|m| op.op != "replace" || m == "rev" || m.ends_with("/rev")) {
            return None;
        }
        // The item's position before the patch: each earlier removal at or below it shifted it down by one.
        let scope = &op.path[..op.path.len() - tail.len() + list.len()];
        let slot = match lists.iter().position(|(s, _, _)| *s == scope) {
            Some(i) => i,
            None => {
                lists.push((scope, Vec::new(), Vec::new()));
                lists.len() - 1
            }
        };
        let (_, removed, addressed) = lists.get_mut(slot)?;
        let mut original = index;
        for r in removed.iter() {
            if *r <= original {
                original += 1;
            }
        }
        // An item addressed twice (its value changed by the earlier operation) is the whole entry's to check.
        if addressed.contains(&original) {
            return None;
        }
        addressed.push(original);
        if op.op == "remove" && member.is_none() {
            let at = removed.partition_point(|r| *r < original);
            removed.insert(at, original);
        }
        let channel = held.get(&name)?;
        let item = match list {
            "keys" => serde_json::to_value(channel.keys().as_ref()?.get(original)?).ok()?,
            "points" => serde_json::to_value(channel.points().as_ref()?.get(original)?).ok()?,
            _ => return None,
        };
        let live = match member {
            Some(m) => item.pointer(&format!("/{m}"))?.clone(),
            None => item,
        };
        if without_revs(&live) != without_revs(old) {
            return None;
        }
        let mut op = op.clone();
        op.old_value = Some(live);
        out.push(op);
    }
    Some(out)
}

/// The parts of an element entry a patch of its channels alone reads, one a channel: `{"channels": {name: channel}}`,
/// the channel serialised as in the entry (or absent, as there), so that each operation's path resolves to the same
/// value as in the whole entry; with the part each operation reads (operations on different channels never reach each
/// other's values). `None` when an operation reaches anything else (or moves or copies).
fn channels_parts(doc: &Document, entry: &EntryKey, patch: &[PatchOp]) -> Option<(Vec<Value>, Vec<usize>)> {
    let EntryKey::Element(id) = entry else { return None };
    let held = doc.element(id)?.channels().as_ref()?;
    let mut names: Vec<String> = Vec::new();
    let mut parts: Vec<Value> = Vec::new();
    let mut slots = Vec::with_capacity(patch.len());
    for op in patch {
        if op.from.is_some() {
            return None;
        }
        let rest = op.path.strip_prefix("/channels/")?;
        let escaped = rest.split('/').next()?;
        let name = tt_model::pointer::parse(&format!("/{escaped}")).ok()?.into_iter().next()?;
        let slot = match names.iter().position(|n| *n == name) {
            Some(i) => i,
            None => {
                let mut map = serde_json::Map::new();
                if let Some(channel) = held.get(&name) {
                    map.insert(name.clone(), serde_json::to_value(channel).ok()?);
                }
                names.push(name);
                parts.push(json!({ "channels": map }));
                parts.len() - 1
            }
        };
        slots.push(slot);
    }
    Some((parts, slots))
}

/// [`prepare`] against the entry's JSON, or the parts of it the patch reads: operation `i` reads and changes
/// `parts[slot(i)]`.
fn prepare_on(
    parts: &mut [Value],
    slot: &dyn Fn(usize) -> usize,
    entry: &EntryKey,
    patch: &[PatchOp],
) -> Result<Vec<PatchOp>, CommandError> {
    let progressive = patch.iter().any(shifts) || overlapping(patch);
    let mut out = Vec::with_capacity(patch.len());
    for (i, op) in patch.iter().enumerate() {
        let cur = parts.get_mut(slot(i)).ok_or_else(|| CommandError::internal("a replay part out of range"))?;
        let mut op = op.clone();
        if checked(&op) {
            let old = op.old_value.as_ref().map(without_revs);
            // The `rev` member of a model object is revision bookkeeping, not content.
            let rev_member = op.path.rsplit_once('/').is_some_and(|(parent, last)| {
                last == "rev" && cur.pointer(parent).and_then(Value::as_object).is_some_and(is_object_with_rev)
            });
            match cur.pointer(&op.path) {
                Some(live) if rev_member && live.is_u64() && old.as_ref().is_some_and(Value::is_u64) => {
                    op.old_value = Some(live.clone());
                }
                Some(live) if Some(without_revs(live)) == old => op.old_value = Some(live.clone()),
                Some(_) => return Err(diverged(entry, &op, "the value differs")),
                // An `add` whose `oldValue` names nothing restores a member that does not exist yet: the model treats
                // it as an insertion of `value`, and there is nothing to check.
                None if op.op == "add" => op.old_value = None,
                None => return Err(diverged(entry, &op, "nothing is there")),
            }
        }
        if progressive {
            *cur = match (op.op, op.path.is_empty()) {
                ("remove", true) => Value::Null,
                (_, true) => op.value.clone().unwrap_or(Value::Null),
                _ => change::apply(cur, std::slice::from_ref(&op))?,
            };
        }
        out.push(op);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test")]

    use serde_json::json;

    use super::*;

    fn op(kind: &'static str, path: &str, value: Option<Value>, old: Option<Value>) -> PatchOp {
        PatchOp { op: kind, from: None, path: path.into(), range: None, value, old_value: old, elided: false }
    }

    fn scene() -> (Document, EntryKey, Value) {
        let d = tt_model::fixture::sample_document(1).unwrap();
        let key = EntryKey::Scene(d.scenes().next().unwrap().id().clone());
        let live = d.entry_raw_json(&key).unwrap();
        (d, key, live)
    }

    #[test]
    fn preconditions_hold_modulo_rev_and_are_rewritten() {
        let (d, key, live) = scene();
        let mut stale = live["outTransition"].clone();
        stale["rev"] = json!(0);
        let mut target = live["outTransition"].clone();
        target["meta"] = json!({ "restored": true });
        let patch = vec![op("replace", "/outTransition", Some(target), Some(stale))];
        let ready = prepare(&d, &key, &patch).unwrap();
        assert_eq!(ready[0].old_value.as_ref(), Some(&live["outTransition"]));
        assert!(d.with_patched_entries(&[(key, ready)]).is_ok());
    }

    #[test]
    fn content_differences_are_divergence() {
        let (d, key, live) = scene();
        let mut wrong = live["outTransition"].clone();
        wrong["meta"] = json!({ "other": 1 });
        let e = prepare(&d, &key, &[op("replace", "/outTransition", Some(live["outTransition"].clone()), Some(wrong))])
            .unwrap_err();
        assert_eq!(e.code, "history.diverged");
        let e = prepare(&d, &key, &[op("remove", "/meta/nothing", None, Some(json!(1)))]).unwrap_err();
        assert_eq!(e.code, "history.diverged");
    }

    #[test]
    fn shifting_patches_are_checked_in_order() {
        let (d, key, live) = scene();
        let name = live["name"].clone();
        let patch = vec![
            op("add", "/meta", Some(json!({ "list": [1, 2, 3] })), None),
            op("remove", "/meta/list/0", None, Some(json!(1))),
            op("remove", "/meta/list/0", None, Some(json!(2))),
            op("replace", "/name", Some(name.clone()), Some(name)),
        ];
        assert!(prepare(&d, &key, &patch).is_ok());
        let mut bad = patch;
        bad[2].old_value = Some(json!(1));
        assert_eq!(prepare(&d, &key, &bad).unwrap_err().code, "history.diverged");
    }

    #[test]
    fn patches_without_preconditions_are_returned_unchanged() {
        let (d, key, _) = scene();
        let patch = vec![op("add", "/meta", Some(json!({})), None)];
        assert_eq!(prepare(&d, &key, &patch).unwrap(), patch);
    }
}
