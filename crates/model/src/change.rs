//! Change descriptions (10 §2.5–§2.6, §10.4; 11 §7.2, §9.2).
//!
//! A change set lists, per addressable object, `created` (with `parentId`, `index`), `deleted` (with `parentId`) or
//! `modified` with an RFC 6902 patch against the object's **own view**: its JSON with `rev` removed and each child
//! object reduced to `{id, type}`. A child's property change therefore never changes its parent (REV-02), while
//! membership and order of a child collection do. Every operation carries `oldValue`, and a patch is inverted
//! against the state it applies to ([`invert_against`], [`apply_with_inverse`]; there is no stateless inversion,
//! C11-R3-02); exposure and mouth-track edits use the `range` form so long scenes give small patches.
//!
//! **Range operations.** `{op: "replace", path, range: {from, to}, value, oldValue}` on an element's `/exposure`
//! (runs) or a sound placement's `/mouthTrack/mouths` (one letter per frame) — only these declared fields, never a
//! lookalike inside opaque `meta`/`ext` data, which is replaced as an ordinary value (C11-R3-01): frames `from…` covered by `oldValue` are replaced by `value`
//! (frame `from` is the first changed frame; `to = from + max(|old|, |new|) − 1`). Frames past the end of an
//! exposure are blank, so both windows have equal length there.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::document::{Document, EntryKey};
use crate::entities::element::ExposureRun;
use crate::error::{ModelError, codes};
use crate::pointer;
use crate::types::ObjectType;
use crate::value::FrameRange;

/// Values larger than this are elided in events and `doc.diff` (10 §2.6).
pub const ELIDE_BYTES: usize = 64 * 1024;

/// Object-level change kind (10 §2.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    /// The object was created.
    Created,
    /// The object's own view changed.
    Modified,
    /// The object was deleted.
    Deleted,
}

/// One RFC 6902 operation, extended with `oldValue`, `range` and `elided` (10 §2.6).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchOp {
    /// `add`, `remove`, `replace`, `move`, `copy` or `test`.
    pub op: &'static str,
    /// Source pointer of `move`/`copy`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Target pointer.
    pub path: String,
    /// Frame window of a range replace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<FrameRange>,
    /// New value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// Previous value (what makes the patch invertible).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_value: Option<Value>,
    /// `true` when `value`/`oldValue` were omitted for size (events and `doc.diff` only).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub elided: bool,
}

impl PatchOp {
    fn add(path: String, value: Value) -> Self {
        Self { op: "add", from: None, path, range: None, value: Some(value), old_value: None, elided: false }
    }

    fn remove(path: String, old: Value) -> Self {
        Self { op: "remove", from: None, path, range: None, value: None, old_value: Some(old), elided: false }
    }

    fn replace(path: String, old: Value, value: Value) -> Self {
        Self { op: "replace", from: None, path, range: None, value: Some(value), old_value: Some(old), elided: false }
    }

    fn mv(from: String, path: String) -> Self {
        Self { op: "move", from: Some(from), path, range: None, value: None, old_value: None, elided: false }
    }
}

/// One object's change (10 §10.4 `Change`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// Object ID (compound `<containerId>/<localId>` for container-local IDs).
    pub id: String,
    /// Object type.
    #[serde(rename = "type")]
    pub ty: ObjectType,
    /// Created, modified or deleted.
    pub op: ChangeKind,
    /// The object's `rev` after the transaction (the transaction's `documentRev`).
    pub rev: u64,
    /// Parent (created and deleted objects).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// Position in the parent's collection (created objects).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    /// Own-view patch (modified objects).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<Vec<PatchOp>>,
}

/// A committed transaction's change set (10 §2.6).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSet {
    /// Undo step ID.
    pub undo_step_id: String,
    /// `documentRev` after the transaction.
    pub document_rev: u64,
    /// Undo label.
    pub label: String,
    /// `user`, `agent:<client>`, `system` or `load`.
    pub origin: String,
    /// Commit time.
    pub time: crate::value::Timestamp,
    /// Object changes.
    pub changes: Vec<Change>,
}

/// An addressable object's own view, with where it sits.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnObject {
    /// Index key.
    pub key: String,
    /// Type.
    pub ty: ObjectType,
    /// Parent index key.
    pub parent: Option<String>,
    /// Position in the parent's collection.
    pub index: usize,
    /// Own view JSON.
    pub json: Value,
}

fn child_stub(v: &Value, ty: ObjectType) -> Value {
    let mut m = Map::new();
    if let Some(id) = v.get(ty.id_field()) {
        m.insert(ty.id_field().to_owned(), id.clone());
    }
    m.insert("type".into(), json!(ty.as_str()));
    Value::Object(m)
}

fn type_of(v: &Value) -> Option<ObjectType> {
    v.get("type").and_then(Value::as_str).and_then(ObjectType::parse)
}

/// Splits an entry's JSON into the own views of every addressable object it holds. Takes the value by ownership and
/// moves each child out before replacing it with its stub, so nothing is copied (an entry may hold 100 000 strokes).
fn collect(v: Value, ty: ObjectType, parent: Option<&str>, index: usize, ctx: (&str, &str), out: &mut Vec<OwnObject>) {
    let id = v.get(ty.id_field()).and_then(Value::as_str).unwrap_or_default().to_owned();
    let key = match ty.local_id_container() {
        Some(ObjectType::Drawing) if !ctx.0.is_empty() => format!("{}/{id}", ctx.0),
        Some(ObjectType::Channel) if !ctx.1.is_empty() => format!("{}/{id}", ctx.1),
        _ => id.clone(),
    };
    let (drawing, channel) = match ty {
        ObjectType::Drawing => (id.as_str(), ""),
        ObjectType::Channel => (ctx.0, id.as_str()),
        _ => ctx,
    };
    let mut own = v;
    if let Value::Object(m) = &mut own {
        m.shift_remove("rev");
    }
    for (field, slot) in crate::document::slots_of(ty) {
        let Some(child) = own.get_mut(*field) else { continue };
        let inline = !matches!(slot, crate::document::SlotKind::Split(_) | crate::document::SlotKind::SplitOne(_));
        let mut visit = |item: &mut Value, i: usize| {
            if let Some(cty) = type_of(item) {
                let stub = child_stub(item, cty);
                let full = std::mem::replace(item, stub);
                if inline {
                    collect(full, cty, Some(&key), i, (drawing, channel), out);
                }
            }
        };
        match child {
            Value::Array(items) => items.iter_mut().enumerate().for_each(|(i, item)| visit(item, i)),
            Value::Object(m) if matches!(slot, crate::document::SlotKind::InlineMap) => {
                m.values_mut().enumerate().for_each(|(i, item)| visit(item, i));
            }
            item @ Value::Object(_) => visit(item, 0),
            _ => {}
        }
    }
    out.push(OwnObject { key, ty, parent: parent.map(str::to_owned), index, json: own });
}

/// The JSON Pointer of the object with index key `key` (plain or compound ID, as in the document index) inside its
/// entry's JSON, or `None` if the entry does not hold it.
#[must_use]
pub fn object_pointer(entry: &Value, key: &str) -> Option<String> {
    let ty = type_of(entry)?;
    find_pointer(entry, ty, ("", ""), "", key)
}

fn find_pointer(v: &Value, ty: ObjectType, ctx: (&str, &str), at: &str, target: &str) -> Option<String> {
    let id = v.get(ty.id_field()).and_then(Value::as_str).unwrap_or_default();
    let key = match ty.local_id_container() {
        Some(ObjectType::Drawing) if !ctx.0.is_empty() => format!("{}/{id}", ctx.0),
        Some(ObjectType::Channel) if !ctx.1.is_empty() => format!("{}/{id}", ctx.1),
        _ => id.to_owned(),
    };
    if key == target {
        return Some(at.to_owned());
    }
    let (drawing, channel) = match ty {
        ObjectType::Drawing => (id, ""),
        ObjectType::Channel => (ctx.0, id),
        _ => ctx,
    };
    for (field, slot) in crate::document::slots_of(ty) {
        if matches!(slot, crate::document::SlotKind::Split(_) | crate::document::SlotKind::SplitOne(_)) {
            continue;
        }
        let Some(child) = v.get(*field) else { continue };
        let base = format!("{at}/{}", pointer::escape(field));
        let found = match child {
            Value::Array(items) => items.iter().enumerate().find_map(|(i, item)| {
                type_of(item)
                    .and_then(|cty| find_pointer(item, cty, (drawing, channel), &format!("{base}/{i}"), target))
            }),
            Value::Object(m) if matches!(slot, crate::document::SlotKind::InlineMap) => {
                m.iter().find_map(|(k, item)| {
                    type_of(item).and_then(|cty| {
                        find_pointer(item, cty, (drawing, channel), &format!("{base}/{}", pointer::escape(k)), target)
                    })
                })
            }
            item @ Value::Object(_) => {
                type_of(item).and_then(|cty| find_pointer(item, cty, (drawing, channel), &base, target))
            }
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// The own view of one object's JSON (10 §2.6, REV-02): without `rev`, each child object reduced to `{id, type}`.
#[must_use]
pub fn own_view_of(object: &Value) -> Value {
    let mut own = object.clone();
    let Some(ty) = type_of(&own) else { return own };
    if let Value::Object(m) = &mut own {
        m.shift_remove("rev");
    }
    for (field, slot) in crate::document::slots_of(ty) {
        let Some(child) = own.get_mut(*field) else { continue };
        let stub = |item: &mut Value| {
            if let Some(cty) = type_of(item) {
                *item = child_stub(item, cty);
            }
        };
        match child {
            Value::Array(items) => items.iter_mut().for_each(stub),
            Value::Object(m) if matches!(slot, crate::document::SlotKind::InlineMap) => m.values_mut().for_each(stub),
            item @ Value::Object(_) => stub(item),
            _ => {}
        }
    }
    own
}

/// The own view of the object with index key `key`, with its type. Only that object is serialised (a stroke of a
/// 100 000-stroke drawing costs one stroke), which is what makes touched-object change sets cheap (C1.2).
///
/// # Errors
/// `ref.notFound` if the document has no such object.
pub fn own_view(doc: &Document, key: &str) -> Result<(ObjectType, Value), ModelError> {
    let (ty, object) = doc.object_raw_json(key)?;
    Ok((ty, own_view_of(&object)))
}

/// The own views of all objects in one entry of a document.
///
/// # Errors
/// `ref.notFound` for a missing entry; `internal` if serialisation fails.
pub fn own_objects(doc: &Document, entry: &EntryKey) -> Result<Vec<OwnObject>, ModelError> {
    let v = doc.entry_raw_json(entry)?;
    let ty = type_of(&v).ok_or_else(|| ModelError::new(codes::INTERNAL, "entry without type"))?;
    let parent = match entry {
        EntryKey::Project => None,
        EntryKey::Palette(_) | EntryKey::Bank(_) | EntryKey::Scene(_) | EntryKey::Library => {
            Some(doc.project().id().as_str().to_owned())
        }
        EntryKey::Drawing(id) => doc.bank_of(id).map(|b| b.as_str().to_owned()),
        EntryKey::Element(id) => doc.scene_of(id).map(|s| s.as_str().to_owned()),
    };
    let index = match entry {
        EntryKey::Palette(id) => doc.project().palettes().ids().iter().position(|x| x == id),
        EntryKey::Bank(id) => doc.project().drawing_banks().ids().iter().position(|x| x == id),
        EntryKey::Scene(id) => doc.project().scenes().ids().iter().position(|x| x == id),
        EntryKey::Drawing(id) => {
            doc.bank_of(id).and_then(|b| doc.bank(b)).and_then(|b| b.drawings().ids().iter().position(|x| x == id))
        }
        EntryKey::Element(id) => {
            doc.scene_of(id).and_then(|s| doc.scene(s)).and_then(|s| s.elements().ids().iter().position(|x| x == id))
        }
        EntryKey::Project | EntryKey::Library => Some(0),
    }
    .unwrap_or(0);
    let mut out = Vec::new();
    collect(v, ty, parent.as_deref(), index, ("", ""), &mut out);
    Ok(out)
}

/// The object changes between two snapshots (without revisions; see [`Change`] for the stamped form). Entries
/// shared by both snapshots (same `Arc`) are skipped, so the cost is proportional to the changed entries.
///
/// # Errors
/// `internal` if serialisation fails.
pub fn diff(before: &Document, after: &Document) -> Result<Vec<(OwnChange, OwnObject)>, ModelError> {
    if let Some(fast) = appended_nodes_diff(before, after)? {
        // Debug builds compute the general diff too and require the same result (C42B-R1-04).
        #[cfg(debug_assertions)]
        debug_assert_eq!(fast, general_diff(before, after)?, "the appended-nodes diff equals the general diff");
        return Ok(fast);
    }
    if let Some(fast) = keyed_elements_diff(before, after)? {
        // As the appended-nodes diff (F-52: the commit oracle left on for it), with the commit oracle's form (F-21;
        // ruling F-58's differential test runs it in release): test builds (`debug_assertions`, or the
        // `commit-oracle` feature) require the general diff's records, byte for byte; a difference is `internal`.
        #[cfg(any(debug_assertions, feature = "commit-oracle"))]
        {
            let general = as_records(&general_diff(before, after)?);
            let ours = as_records(&fast);
            if ours != general {
                let first =
                    ours.iter().zip(&general).position(|(a, b)| a != b).unwrap_or(ours.len().min(general.len()));
                return Err(ModelError::with_details(
                    codes::INTERNAL,
                    format!(
                        "the keyed-elements diff's records differ from the general diff's at record {first}: {:?} / {:?}",
                        ours.get(first),
                        general.get(first)
                    ),
                    json!({ "first": first }),
                ));
            }
        }
        return Ok(fast);
    }
    general_diff(before, after)
}

/// The change records of the commonest edit without serialising the whole drawing (C42B-R1-04): the snapshots differ
/// in one drawing entry only, which kept its other fields and its first nodes and appended nodes after them. The
/// general diff then finds exactly: each appended node's objects created (its own views, children first), then the
/// drawing modified (its own view's node stubs). `None` for any other change.
fn appended_nodes_diff(before: &Document, after: &Document) -> Result<Option<Vec<(OwnChange, OwnObject)>>, ModelError> {
    let keys: Vec<EntryKey> = after.entry_keys();
    if keys != before.entry_keys() {
        return Ok(None);
    }
    let mut changed = keys.iter().filter(|k| !before.same_entry(after, k));
    let (Some(EntryKey::Drawing(id)), None) = (changed.next(), changed.next()) else { return Ok(None) };
    let (Some(b), Some(a)) = (before.drawing(id), after.drawing(id)) else { return Ok(None) };
    let n = b.nodes.len();
    if a.nodes.len() <= n || a.nodes[..n] != b.nodes[..] || a.without_nodes() != b.without_nodes() {
        return Ok(None);
    }
    let key = id.as_str().to_owned();
    let mut out = Vec::new();
    for (i, node) in a.nodes.iter().enumerate().skip(n) {
        let mut objects = Vec::new();
        collect(crate::object::to_json(node)?, ObjectType::DrawingNode, Some(&key), i, (&key, ""), &mut objects);
        out.extend(objects.into_iter().map(|o| (OwnChange::Created, o)));
    }
    // The drawing's own view on each side: its fields with the nodes' stubs.
    let own = |d: &crate::entities::drawing::Drawing| -> Result<Value, ModelError> {
        let mut v = crate::object::to_json(&d.without_nodes())?;
        if let Value::Object(m) = &mut v {
            m.shift_remove("rev");
            let stubs =
                d.nodes.iter().map(|x| json!({ "id": x.id.as_str(), "type": ObjectType::DrawingNode.as_str() }));
            m.insert("nodes".into(), Value::Array(stubs.collect()));
        }
        Ok(v)
    };
    let (prev, next) = (own(b)?, own(a)?);
    let patch = diff_json(&prev, &next, "", ObjectType::Drawing);
    let parent = after.bank_of(id).map(|x| x.as_str().to_owned());
    let index = after
        .bank_of(id)
        .and_then(|x| after.bank(x))
        .and_then(|x| x.drawings().ids().iter().position(|d| d == id))
        .unwrap_or(0);
    out.push((OwnChange::Modified(patch), OwnObject { key, ty: ObjectType::Drawing, parent, index, json: next }));
    Ok(Some(out))
}

/// The change records of the animation commands' key edits without serialising whole elements (ruling F-29, design
/// note 5 §3.1 step 4; F-52): the snapshots differ in element entries only, each kept everything but some of its
/// channels, and the set of channels is the same. The general diff then finds records only inside the channels that
/// differ (the element's own view holds its channels' stubs, unchanged). For each such channel, in the element's
/// channel order: a channel whose keys alone changed, with its kept keys in order, gives a record per key added,
/// removed or changed (its JSON only) and, when its keys' membership changed, the channel's record with the stub
/// patch the general diff computes for its `keys` list; any other changed channel is diffed object by object as the
/// general diff does. The records come in the general diff's order (each changed object in collect order; every
/// deletion at the end, in the old order). A record's object JSON is the general diff's only where it was computed;
/// the change records (kind, key, type, parent, index, patch) are the same, which the debug oracle checks. `None` for
/// any other change.
fn keyed_elements_diff(before: &Document, after: &Document) -> Result<Option<Vec<(OwnChange, OwnObject)>>, ModelError> {
    let keys: Vec<EntryKey> = after.entry_keys();
    if keys != before.entry_keys() {
        return Ok(None);
    }
    let mut out: Vec<(OwnChange, OwnObject)> = Vec::new();
    let mut deleted: Vec<(OwnChange, OwnObject)> = Vec::new();
    let mut any = false;
    for k in keys.iter().filter(|k| !before.same_entry(after, k)) {
        let EntryKey::Element(id) = k else { return Ok(None) };
        let (Some(b), Some(a)) = (before.element(id), after.element(id)) else { return Ok(None) };
        let (Some(bc), Some(ac)) = (b.channels.as_ref(), a.channels.as_ref()) else { return Ok(None) };
        if !bc.keys().eq(ac.keys()) || !b.same_but_channels(a) {
            return Ok(None);
        }
        let key = id.as_str();
        for (i, (name, ach)) in ac.iter().enumerate() {
            let Some(bch) = bc.get(name) else { return Ok(None) };
            if ach == bch {
                continue;
            }
            any = true;
            if !keys_only_records(key, i, bch, ach, &mut out, &mut deleted)? {
                let (mut was, mut now) = (Vec::new(), Vec::new());
                collect(crate::object::to_json(bch)?, ObjectType::Channel, Some(key), i, ("", ""), &mut was);
                collect(crate::object::to_json(ach)?, ObjectType::Channel, Some(key), i, ("", ""), &mut now);
                compare_objects(was, now, &mut out, &mut deleted);
            }
        }
    }
    if !any {
        return Ok(None);
    }
    out.extend(deleted);
    Ok(Some(out))
}

/// The general diff's comparison of two lists of own objects: each new object created or modified, in its order; the
/// old objects not in the new list deleted (appended to `deleted`, in the old order).
fn compare_objects(
    was: Vec<OwnObject>,
    now: Vec<OwnObject>,
    out: &mut Vec<(OwnChange, OwnObject)>,
    deleted: &mut Vec<(OwnChange, OwnObject)>,
) {
    let order: Vec<String> = was.iter().map(|o| o.key.clone()).collect();
    let mut old: HashMap<String, OwnObject> = was.into_iter().map(|o| (o.key.clone(), o)).collect();
    let mut seen = std::collections::HashSet::new();
    for o in now {
        seen.insert(o.key.clone());
        match old.get(&o.key) {
            None => out.push((OwnChange::Created, o)),
            Some(prev) if prev.json != o.json || prev.ty != o.ty => {
                let patch = diff_json(&prev.json, &o.json, "", o.ty);
                out.push((OwnChange::Modified(patch), o));
            }
            Some(_) => {}
        }
    }
    for k in order {
        if !seen.contains(&k)
            && let Some(o) = old.remove(&k)
        {
            deleted.push((OwnChange::Deleted, o));
        }
    }
}

/// The records of a channel whose keys alone changed (its other fields and points equal, its kept keys in order):
/// `false` when that does not hold (the caller compares the channel's objects).
fn keys_only_records(
    element: &str,
    index: usize,
    was: &crate::entities::channel::Channel,
    now: &crate::entities::channel::Channel,
    out: &mut Vec<(OwnChange, OwnObject)>,
    deleted: &mut Vec<(OwnChange, OwnObject)>,
) -> Result<bool, ModelError> {
    use crate::entities::channel::Key;
    let (Some(ka), Some(kb)) = (was.keys.as_deref(), now.keys.as_deref()) else { return Ok(false) };
    if was.shell_clone() != now.shell_clone() || was.points != now.points {
        return Ok(false);
    }
    let old_ids: HashMap<&str, usize> = ka.iter().enumerate().map(|(i, k)| (k.id.as_str(), i)).collect();
    let new_ids: HashMap<&str, usize> = kb.iter().enumerate().map(|(j, k)| (k.id.as_str(), j)).collect();
    if old_ids.len() != ka.len() || new_ids.len() != kb.len() {
        return Ok(false);
    }
    let kept_old = ka.iter().filter(|k| new_ids.contains_key(k.id.as_str())).map(|k| k.id.as_str());
    let kept_new = kb.iter().filter(|k| old_ids.contains_key(k.id.as_str())).map(|k| k.id.as_str());
    if !kept_old.eq(kept_new) {
        return Ok(false);
    }
    let cid = now.id.as_str();
    let own = |k: &Key| -> Result<Value, ModelError> {
        let mut v = crate::object::to_json(k)?;
        if let Value::Object(m) = &mut v {
            m.shift_remove("rev");
        }
        Ok(v)
    };
    let object = |k: &Key, j: usize, json: Value| OwnObject {
        key: format!("{cid}/{}", k.id.as_str()),
        ty: ObjectType::Key,
        parent: Some(cid.to_owned()),
        index: j,
        json,
    };
    // The keys, in the new order: created, or modified where their content changed.
    for (j, k) in kb.iter().enumerate() {
        match old_ids.get(k.id.as_str()).and_then(|i| ka.get(*i)) {
            None => out.push((OwnChange::Created, object(k, j, own(k)?))),
            Some(prev) if prev != k => {
                let next = own(k)?;
                let patch = diff_json(&own(prev)?, &next, "", ObjectType::Key);
                out.push((OwnChange::Modified(patch), object(k, j, next)));
            }
            Some(_) => {}
        }
    }
    // The channel, after its keys: its own view changed only if the keys' membership did (the stub list's patch, as
    // `diff_collection` gives it for kept items in order: removes from the end, then the additions at their indices).
    let stub = |k: &Key| json!({ "id": k.id.as_str(), "type": ObjectType::Key.as_str() });
    let mut patch = Vec::new();
    for (i, k) in ka.iter().enumerate().rev() {
        if !new_ids.contains_key(k.id.as_str()) {
            patch.push(PatchOp::remove(format!("/keys/{i}"), stub(k)));
        }
    }
    for (j, k) in kb.iter().enumerate() {
        if !old_ids.contains_key(k.id.as_str()) {
            patch.push(PatchOp::add(format!("/keys/{j}"), stub(k)));
        }
    }
    if !patch.is_empty() {
        let channel = OwnObject {
            key: cid.to_owned(),
            ty: ObjectType::Channel,
            parent: Some(element.to_owned()),
            index,
            json: Value::Null,
        };
        out.push((OwnChange::Modified(patch), channel));
    }
    // The removed keys, in the old order.
    for (i, k) in ka.iter().enumerate() {
        if !new_ids.contains_key(k.id.as_str()) {
            let o = OwnObject {
                key: format!("{cid}/{}", k.id.as_str()),
                ty: ObjectType::Key,
                parent: Some(cid.to_owned()),
                index: i,
                json: own(k)?,
            };
            deleted.push((OwnChange::Deleted, o));
        }
    }
    Ok(true)
}

/// What a change record carries of a computed change: its kind and patch, the object's key, type, parent and index
/// (not its own view's JSON, which no record holds). The debug oracle of the fast diffs compares these.
#[cfg(any(debug_assertions, feature = "commit-oracle"))]
fn as_records(v: &[(OwnChange, OwnObject)]) -> Vec<(OwnChange, String, ObjectType, Option<String>, usize)> {
    v.iter().map(|(c, o)| (c.clone(), o.key.clone(), o.ty, o.parent.clone(), o.index)).collect()
}

fn general_diff(before: &Document, after: &Document) -> Result<Vec<(OwnChange, OwnObject)>, ModelError> {
    let keys_before: Vec<EntryKey> = before.entry_keys();
    let keys_after: Vec<EntryKey> = after.entry_keys();
    let mut changed: Vec<EntryKey> = Vec::new();
    for k in keys_after.iter().chain(keys_before.iter()) {
        if !changed.contains(k) && !before.same_entry(after, k) {
            changed.push(k.clone());
        }
    }
    let mut old: HashMap<String, OwnObject> = HashMap::new();
    let mut old_order: Vec<String> = Vec::new();
    let mut new: Vec<OwnObject> = Vec::new();
    for k in &changed {
        if keys_before.contains(k) {
            for o in own_objects(before, k)? {
                old_order.push(o.key.clone());
                old.insert(o.key.clone(), o);
            }
        }
        if keys_after.contains(k) {
            new.extend(own_objects(after, k)?);
        }
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for o in new {
        seen.insert(o.key.clone());
        match old.get(&o.key) {
            None => out.push((OwnChange::Created, o)),
            Some(prev) if prev.json != o.json || prev.ty != o.ty => {
                let patch = diff_json(&prev.json, &o.json, "", o.ty);
                out.push((OwnChange::Modified(patch), o));
            }
            Some(_) => {}
        }
    }
    for k in old_order {
        if !seen.contains(&k)
            && let Some(o) = old.remove(&k)
        {
            out.push((OwnChange::Deleted, o));
        }
    }
    Ok(out)
}

/// The kind of a computed change, with the patch of a modification.
#[derive(Debug, Clone, PartialEq)]
pub enum OwnChange {
    /// Created.
    Created,
    /// Modified, with the own-view patch.
    Modified(Vec<PatchOp>),
    /// Deleted.
    Deleted,
}

impl OwnChange {
    /// The public change record for a transaction committed at `rev`.
    #[must_use]
    pub fn to_change(&self, o: &OwnObject, rev: u64) -> Change {
        match self {
            Self::Created => Change {
                id: o.key.clone(),
                ty: o.ty,
                op: ChangeKind::Created,
                rev,
                parent_id: o.parent.clone(),
                index: Some(o.index),
                patch: None,
            },
            Self::Deleted => Change {
                id: o.key.clone(),
                ty: o.ty,
                op: ChangeKind::Deleted,
                rev,
                parent_id: o.parent.clone(),
                index: None,
                patch: None,
            },
            Self::Modified(p) => Change {
                id: o.key.clone(),
                ty: o.ty,
                op: ChangeKind::Modified,
                rev,
                parent_id: None,
                index: None,
                patch: Some(p.clone()),
            },
        }
    }
}

/// Whether `path` is a child-list slot of an own view of type `ty` (a top-level `Split`/`Inline` field). Only these
/// arrays are diffed as collections of `{id, type}` stubs; every other array, in particular anything inside the
/// opaque `meta`/`ext` values, is an ordinary value (10 §2.2).
fn is_child_list(ty: ObjectType, path: &str) -> bool {
    path.strip_prefix('/').is_some_and(|field| {
        crate::document::slots_of(ty).iter().any(|(f, slot)| {
            *f == field && matches!(slot, crate::document::SlotKind::Split(_) | crate::document::SlotKind::Inline)
        })
    })
}

/// Whether a value is a child stub: an object with a model `type` and nothing but `id`/`colourId`, `type`, `name`.
fn is_stub(v: &Value) -> bool {
    type_of(v).is_some()
        && v.as_object().is_some_and(|m| m.keys().all(|k| matches!(k.as_str(), "id" | "colourId" | "type" | "name")))
}

fn stub_key(v: &Value) -> String {
    v.get("id").or_else(|| v.get("colourId")).map(Value::to_string).unwrap_or_default()
}

/// The one move that turns `before` into `after`, as `(from, to)`: remove the item at `from`, then insert it at `to`
/// (what a patch's `move` does). `None` when the lists are equal, or no single move explains the new order. Linear: a
/// single move changes only the stretch between the first and the last place where the orders differ, and the moved item
/// is the last of that stretch in `before` (it moved earlier) or its first (it moved later). For a swap of two
/// neighbours both hold, and the one that moved earlier is named.
pub fn one_move<T: PartialEq>(before: &[T], after: &[T]) -> Option<(usize, usize)> {
    if before.len() != after.len() {
        return None;
    }
    let first = before.iter().zip(after).position(|(x, y)| x != y)?;
    let last = before.len() - 1 - before.iter().rev().zip(after.iter().rev()).position(|(x, y)| x != y)?;
    let (b, a) = (before.get(first..=last)?, after.get(first..=last)?);
    let ((b_first, b_rest), (b_last, b_start)) = (b.split_first()?, b.split_last()?);
    let ((a_first, a_rest), (a_last, a_start)) = (a.split_first()?, a.split_last()?);
    if a_first == b_last && a_rest == b_start {
        Some((last, first))
    } else if a_last == b_first && a_start == b_rest {
        Some((first, last))
    } else {
        None
    }
}

/// The items of a list not yet placed, counted by their first position (a binary indexed tree): taking one, and
/// counting those before it, both cost the logarithm of the list's length.
struct Unplaced(Vec<usize>);

impl Unplaced {
    /// All of `n` items unplaced.
    fn all(n: usize) -> Self {
        // Node `i` (from 1) holds the count of as many items as its lowest set bit says, ending at item `i`.
        Self((0..=n).map(|i| i.isolate_lowest_one()).collect())
    }

    /// Takes the item at first position `at` and answers how many unplaced items stood before it.
    fn take(&mut self, at: usize) -> usize {
        let (mut before, mut i) = (0, at);
        while i > 0 {
            before += self.0.get(i).copied().unwrap_or_default();
            i &= i - 1;
        }
        let mut i = at + 1;
        while let Some(node) = self.0.get_mut(i) {
            *node = node.saturating_sub(1);
            i += i.isolate_lowest_one();
        }
        before
    }
}

/// Minimal sequence edit between two child-stub lists (each id once): removes, then adds and moves (10 §2.6 uses `move`
/// for re-ordering). A reorder that one move explains is that one `move` (ruling G-22); any other takes one `move` for
/// each item that is out of its place when the new order is built from its start. The cost grows with n log n
/// (ruling G-23).
fn diff_collection(a: &[Value], b: &[Value], path: &str, out: &mut Vec<PatchOp>) {
    let a_keys: Vec<String> = a.iter().map(stub_key).collect();
    let b_keys: Vec<String> = b.iter().map(stub_key).collect();
    let in_b: std::collections::HashSet<&str> = b_keys.iter().map(String::as_str).collect();
    // Removals from the end first, so each index is the item's original index (linear, M2 C2.3: lists of 100 000
    // strokes).
    let mut cur_keys: Vec<&str> = Vec::with_capacity(a.len());
    let mut removed: Vec<(usize, &Value)> = Vec::new();
    for (i, (v, k)) in a.iter().zip(&a_keys).enumerate() {
        if in_b.contains(k.as_str()) {
            cur_keys.push(k);
        } else {
            removed.push((i, v));
        }
    }
    for (i, v) in removed.into_iter().rev() {
        out.push(PatchOp::remove(format!("{path}/{i}"), v.clone()));
    }
    // Kept items in the same order (only additions): the additions at their final indices, in order — the same
    // operations the general walk below emits, in one pass.
    let in_cur: std::collections::HashSet<&str> = cur_keys.iter().copied().collect();
    let b_keys: Vec<&str> = b_keys.iter().map(String::as_str).collect();
    if b_keys.iter().filter(|k| in_cur.contains(*k)).eq(cur_keys.iter()) {
        for (i, (want, k)) in b.iter().zip(&b_keys).enumerate() {
            if !in_cur.contains(k) {
                out.push(PatchOp::add(format!("{path}/{i}"), want.clone()));
            }
        }
        return;
    }
    // The same items, one of them moved (ruling G-22): an item that moved later would be one `move` for every item it
    // passed in the walk below.
    if let Some((from, to)) = one_move(&cur_keys, &b_keys) {
        out.push(PatchOp::mv(format!("{path}/{from}"), format!("{path}/{to}")));
        return;
    }
    // At step `i` the list is the new order's first `i` items, then the unplaced ones in their first order. So an
    // item's place is `i` and the unplaced items before it; with none before it, it is in its place already.
    let mut first: HashMap<&str, usize> = cur_keys.iter().enumerate().map(|(i, k)| (*k, i)).collect();
    let mut unplaced = Unplaced::all(cur_keys.len());
    for (i, (want, k)) in b.iter().zip(&b_keys).enumerate() {
        match first.remove(k).map(|at| unplaced.take(at)) {
            Some(0) => {}
            Some(before) => out.push(PatchOp::mv(format!("{path}/{}", i + before), format!("{path}/{i}"))),
            None => out.push(PatchOp::add(format!("{path}/{i}"), want.clone())),
        }
    }
}

/// The scene-length limit (10 §5) as a frame count.
const MAX_FRAMES: u64 = crate::document::MAX_SCENE_LENGTH;

/// Why a value is not acceptable exposure runs.
enum RunsError {
    /// Not `[[drawingId | null, count], …]`, or a count of 0 (10 §4.7, C11-R3-03).
    Malformed,
    /// More frames than a scene may have (10 §5, C11-R4-01).
    TooLong(u64),
}

/// Parses exposure runs and their frame total **without expanding them**: every count ≥ 1 and the total at most
/// [`MAX_FRAMES`], computed with checked arithmetic.
fn parse_runs(v: &Value) -> Result<(Vec<ExposureRun>, u64), RunsError> {
    let runs: Vec<ExposureRun> = serde_json::from_value(v.clone()).map_err(|_| RunsError::Malformed)?;
    let mut total = 0u64;
    for (_, c) in &runs {
        if *c == 0 {
            return Err(RunsError::Malformed);
        }
        total = total.saturating_add(u64::from(*c));
    }
    if total > MAX_FRAMES {
        return Err(RunsError::TooLong(total));
    }
    Ok((runs, total))
}

/// Exposure runs expanded to one entry per frame: an index into `cells`, the distinct cell values (a drawing ID or
/// `null`) shared by every expansion of one comparison. `None` unless [`parse_runs`] accepts them, so nothing larger
/// than a scene is ever allocated, and one frame costs four bytes rather than a string (M3 C3.1: a 100 000-frame
/// column is diffed and patched several times per staged commit).
fn expand_runs(v: &Value, cells: &mut Vec<Value>) -> Option<Vec<u32>> {
    let (runs, total) = parse_runs(v).ok()?;
    let mut out = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    for (d, c) in runs {
        let cell = d.map_or(Value::Null, |d| Value::String(d.as_str().to_owned()));
        let i = intern(cells, cell);
        out.extend(std::iter::repeat_n(i, c as usize));
    }
    Some(out)
}

/// The index of a cell value in `cells`, adding it.
fn intern(cells: &mut Vec<Value>, cell: Value) -> u32 {
    match cells.iter().position(|c| *c == cell) {
        Some(i) => u32::try_from(i).unwrap_or(u32::MAX),
        None => {
            cells.push(cell);
            u32::try_from(cells.len() - 1).unwrap_or(u32::MAX)
        }
    }
}

fn limit_err(op: &PatchOp, msg: impl Into<String>) -> ModelError {
    ModelError::with_details(
        codes::LIMIT_EXCEEDED,
        msg,
        json!({ "pointer": op.path, "op": op.op, "maxFrames": MAX_FRAMES }),
    )
}

/// The frame total of exposure runs carried by an operation, as a typed error when they are malformed or longer
/// than a scene.
fn runs_total(v: &Value, what: &str, op: &PatchOp) -> Result<u64, ModelError> {
    match parse_runs(v) {
        Ok((_, total)) => Ok(total),
        Err(RunsError::Malformed) => {
            Err(patch_err(op, format!("{what} is not exposure runs (each `[drawingId | null, count ≥ 1]`)")))
        }
        Err(RunsError::TooLong(total)) => {
            Err(limit_err(op, format!("{what} covers {total} frames; a scene has at most {MAX_FRAMES} (10 §5)")))
        }
    }
}

/// Whether a pointer addresses a declared run- or frame-bearing field (an element's `exposure`, a placement's
/// `mouthTrack/mouths`), never a lookalike inside opaque `meta`/`ext` data (C11-R3-01).
fn declared_frame_field(tokens: &[String]) -> Option<&'static str> {
    if tokens.iter().any(|t| t == "meta" || t == "ext") {
        return None;
    }
    match tokens {
        [.., e] if e == "exposure" => Some("exposure"),
        [.., t, m] if t == "mouthTrack" && m == "mouths" => Some("mouths"),
        _ => None,
    }
}

/// Frames back to explicit runs (blanks kept, no canonicalisation: windows must invert exactly).
fn frames_to_runs(frames: &[u32], cells: &[Value]) -> Value {
    let mut runs: Vec<Value> = Vec::new();
    let mut i = 0;
    while let Some(cell) = frames.get(i) {
        let mut n = 1usize;
        while frames.get(i + n) == Some(cell) {
            n += 1;
        }
        runs.push(json!([cells.get(*cell as usize).cloned().unwrap_or(Value::Null), n]));
        i += n;
    }
    Value::Array(runs)
}

fn frame(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn range_diff<'a, T: PartialEq + Clone>(a: &'a [T], b: &'a [T]) -> Option<(usize, &'a [T], &'a [T])> {
    if a == b {
        return None;
    }
    let p = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let max_q = a.len().min(b.len()) - p;
    let q = a.iter().rev().zip(b.iter().rev()).take(max_q).take_while(|(x, y)| x == y).count();
    Some((p, a.get(p..a.len() - q).unwrap_or(&[]), b.get(p..b.len() - q).unwrap_or(&[])))
}

fn exposure_patch(a: &Value, b: &Value, path: &str) -> Option<PatchOp> {
    let mut cells = Vec::new();
    let blank = intern(&mut cells, Value::Null);
    let mut fa = expand_runs(a, &mut cells)?;
    let mut fb = expand_runs(b, &mut cells)?;
    let n = fa.len().max(fb.len());
    fa.resize(n, blank);
    fb.resize(n, blank);
    let (p, old, new) = range_diff(&fa, &fb)?;
    let len = old.len().max(new.len()).max(1);
    Some(PatchOp {
        op: "replace",
        from: None,
        path: path.to_owned(),
        range: Some(FrameRange { from: frame(p + 1), to: frame(p + len) }),
        value: Some(frames_to_runs(new, &cells)),
        old_value: Some(frames_to_runs(old, &cells)),
        elided: false,
    })
}

fn mouths_patch(a: &str, b: &str, path: &str) -> Option<PatchOp> {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    let (p, old, new) = range_diff(&ca, &cb)?;
    let len = old.len().max(new.len()).max(1);
    Some(PatchOp {
        op: "replace",
        from: None,
        path: path.to_owned(),
        range: Some(FrameRange { from: frame(p + 1), to: frame(p + len) }),
        value: Some(Value::String(new.iter().collect())),
        old_value: Some(Value::String(old.iter().collect())),
        elided: false,
    })
}

/// The RFC 6902 patch (with `oldValue`) turning own view `a` into own view `b`.
#[must_use]
pub fn diff_json(a: &Value, b: &Value, path: &str, ty: ObjectType) -> Vec<PatchOp> {
    let mut out = Vec::new();
    diff_into(a, b, path, ty, &mut out);
    out
}

fn diff_into(a: &Value, b: &Value, path: &str, ty: ObjectType, out: &mut Vec<PatchOp>) {
    if a == b {
        return;
    }
    if ty == ObjectType::Element
        && path == "/exposure"
        && let Some(op) = exposure_patch(a, b, path)
    {
        out.push(op);
        return;
    }
    // The declared mouth-track text of a placement's own view; the same suffix inside opaque data is ordinary JSON.
    if ty == ObjectType::SoundPlacement
        && path == "/mouthTrack/mouths"
        && let (Some(x), Some(y)) = (a.as_str(), b.as_str())
        && let Some(op) = mouths_patch(x, y, path)
    {
        out.push(op);
        return;
    }
    // A list of full inline children whose length changed (objects created or deleted): diffed by ID when every
    // item has a unique ID and the kept items keep their order — one `remove` per deleted item, the content diff of
    // each kept item, one `add` per created item — so inserting a stroke into a 100 000-stroke layer is one
    // operation, not a copy of the layer (C1.2). Anything else is replaced as before.
    if let (Value::Array(xa), Value::Array(xb)) = (a, b)
        && xa.len() != xb.len()
        && !(is_child_list(ty, path) && xa.iter().chain(xb).all(is_stub))
        && let Some(ops) = keyed_array_diff(xa, xb, path, ty)
    {
        out.extend(ops);
        return;
    }
    match (a, b) {
        (Value::Object(ma), Value::Object(mb)) => {
            for (k, va) in ma {
                let p = format!("{path}/{}", pointer::escape(k));
                match mb.get(k) {
                    Some(vb) => diff_into(va, vb, &p, ty, out),
                    None => out.push(PatchOp::remove(p, va.clone())),
                }
            }
            for (k, vb) in mb {
                if !ma.contains_key(k) {
                    out.push(PatchOp::add(format!("{path}/{}", pointer::escape(k)), vb.clone()));
                }
            }
        }
        // Membership and order of a child list are diffed by ID only when its items are `{id, type}` stubs (own
        // views, split children): a stub carries nothing else that could change. A list of full inline children (an
        // entry's JSON) is diffed item by item when its length is unchanged, otherwise replaced, so no content
        // change inside an item with an unchanged ID is lost (C11-R6-01).
        (Value::Array(xa), Value::Array(xb)) if is_child_list(ty, path) && xa.iter().chain(xb).all(is_stub) => {
            diff_collection(xa, xb, path, out);
        }
        (Value::Array(xa), Value::Array(xb)) if xa.len() == xb.len() && xa.iter().chain(xb).all(Value::is_object) => {
            for (i, (x, y)) in xa.iter().zip(xb).enumerate() {
                diff_into(x, y, &format!("{path}/{i}"), ty, out);
            }
        }
        _ => out.push(PatchOp::replace(path.to_owned(), a.clone(), b.clone())),
    }
}

/// The ID of a list item (`id`, or `colourId` for swatches).
fn item_key(v: &Value) -> Option<&str> {
    let m = v.as_object()?;
    m.get("id").or_else(|| m.get("colourId"))?.as_str()
}

/// The ID-keyed diff of two lists of objects (see `diff_into`); `None` when an item has no ID, IDs repeat, or the
/// items present in both lists are in a different order.
fn keyed_array_diff(xa: &[Value], xb: &[Value], path: &str, ty: ObjectType) -> Option<Vec<PatchOp>> {
    use std::collections::HashSet;
    let ka: Vec<&str> = xa.iter().map(item_key).collect::<Option<_>>()?;
    let kb: Vec<&str> = xb.iter().map(item_key).collect::<Option<_>>()?;
    let in_a: HashSet<&str> = ka.iter().copied().collect();
    let in_b: HashSet<&str> = kb.iter().copied().collect();
    if in_a.len() != ka.len() || in_b.len() != kb.len() {
        return None;
    }
    let kept_a: Vec<usize> = (0..ka.len()).filter(|i| in_b.contains(ka[*i])).collect();
    let kept_b: Vec<usize> = (0..kb.len()).filter(|i| in_a.contains(kb[*i])).collect();
    if kept_a.len() != kept_b.len() || kept_a.iter().zip(&kept_b).any(|(i, j)| ka[*i] != kb[*j]) {
        return None;
    }
    let mut out = Vec::new();
    for i in (0..ka.len()).rev() {
        if !in_b.contains(ka[i]) {
            out.push(PatchOp::remove(format!("{path}/{i}"), xa[i].clone()));
        }
    }
    for (pos, (i, j)) in kept_a.iter().zip(&kept_b).enumerate() {
        diff_into(&xa[*i], &xb[*j], &format!("{path}/{pos}"), ty, &mut out);
    }
    for (j, k) in kb.iter().enumerate() {
        if !in_a.contains(k) {
            out.push(PatchOp::add(format!("{path}/{j}"), xb[j].clone()));
        }
    }
    Some(out)
}

fn new_op(kind: &'static str, path: &str, from: Option<String>, value: Option<Value>, old: Option<Value>) -> PatchOp {
    PatchOp { op: kind, from, path: path.to_owned(), range: None, value, old_value: old, elided: false }
}

/// The inverse of a patch computed against the state it applies to (10 §2.6; C11-R2-02): applying the patch to
/// `before` and then the returned inverse restores `before` exactly. Every operation of the inverse uses concrete
/// paths (an append `…/-` becomes the index it created; a `move` is resolved after its source was removed, so a
/// shifted destination is restored where it really is) and carries `oldValue`, so the inverse is itself invertible.
/// This is how change sets, undo and redo invert patches.
///
/// # Errors
/// As [`apply`]: the patch must apply to `before`.
pub fn invert_against(before: &Value, patch: &[PatchOp]) -> Result<Vec<PatchOp>, ModelError> {
    apply_with_inverse(before, patch).map(|(_, inverse)| inverse)
}

/// Applies a patch and returns the result together with its concrete inverse (see [`invert_against`]).
///
/// # Errors
/// As [`apply`].
pub fn apply_with_inverse(value: &Value, patch: &[PatchOp]) -> Result<(Value, Vec<PatchOp>), ModelError> {
    let mut v = value.clone();
    let mut steps: Vec<Vec<PatchOp>> = Vec::with_capacity(patch.len());
    for op in patch {
        steps.push(apply_op(&mut v, op)?);
        // The post-condition on the staged value is the guarantee, whatever the operation or path shape (C11-R5-01).
        check_frame_fields(&v, op)?;
    }
    Ok((v, steps.into_iter().rev().flatten().collect()))
}

/// Post-condition of one applied operation on the staged value (C11-R5-01): every declared frame-bearing field the
/// operation can have changed — one containing a written path (a run count written below `exposure`, an append to
/// it), the written path itself (a whole mouth string, a copy or move into `exposure`), or one inside the written
/// value (a whole placement or element replaced) — satisfies its invariants: exposure runs with counts ≥ 1 and at
/// most a scene's frames, mouth strings of at most a scene's frames (10 §4.7, §4.14, §5). A failure is the typed
/// error of the operation (`doc.limitExceeded` or `arg.invalid` with `details.pointer`), and because the patch is
/// applied to a staged copy, nothing of it is applied. Fields inside opaque `meta`/`ext` are not declared fields.
fn check_frame_fields(v: &Value, op: &PatchOp) -> Result<(), ModelError> {
    for written in std::iter::once(&op.path).chain(op.from.as_ref()) {
        let tokens = pointer::parse(written)?;
        // A trailing `-` names the element an append created; its container is what changed.
        let concrete = match tokens.split_last() {
            Some((last, parent)) if last == "-" => parent,
            _ => tokens.as_slice(),
        };
        for depth in 0..=concrete.len() {
            let prefix = concrete.get(..depth).unwrap_or_default();
            if let Some(field) = declared_frame_field(prefix)
                && let Some(value) = pointer::get(v, prefix)
            {
                check_frame_field(field, value, op)?;
            }
        }
        if let Some(value) = pointer::get(v, concrete) {
            scan_frame_fields(value, &mut concrete.to_vec(), op, 0)?;
        }
    }
    Ok(())
}

fn scan_frame_fields(v: &Value, at: &mut Vec<String>, op: &PatchOp, depth: usize) -> Result<(), ModelError> {
    if depth > crate::MAX_JSON_DEPTH || at.iter().any(|t| t == "meta" || t == "ext") {
        return Ok(());
    }
    if let Some(field) = declared_frame_field(at) {
        check_frame_field(field, v, op)?;
    }
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if matches!(x, Value::Object(_) | Value::Array(_) | Value::String(_)) {
                    at.push(k.clone());
                    let r = scan_frame_fields(x, at, op, depth + 1);
                    at.pop();
                    r?;
                }
            }
        }
        // Exposure tuples and other arrays of scalars hold no further declared fields.
        Value::Array(items) => {
            for (i, x) in items.iter().enumerate() {
                if matches!(x, Value::Object(_)) {
                    at.push(i.to_string());
                    let r = scan_frame_fields(x, at, op, depth + 1);
                    at.pop();
                    r?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn check_frame_field(field: &str, v: &Value, op: &PatchOp) -> Result<(), ModelError> {
    match (field, v) {
        ("exposure", Value::Array(_)) => runs_total(v, "the exposure", op).map(drop),
        ("mouths", Value::String(s)) => {
            // Byte length bounds the letter count from above; count only when it could exceed the limit.
            if s.len() as u64 > MAX_FRAMES && s.chars().count() as u64 > MAX_FRAMES {
                Err(limit_err(op, format!("the mouth track would exceed {MAX_FRAMES} frames (10 §5)")))
            } else {
                Ok(())
            }
        }
        // Other shapes are the schema's to reject when the object is validated.
        _ => Ok(()),
    }
}

fn patch_err(op: &PatchOp, msg: impl Into<String>) -> ModelError {
    ModelError::with_details(codes::ARG_INVALID, msg, json!({ "pointer": op.path, "op": op.op }))
}

fn parent_and_last(path: &str) -> Result<(Vec<String>, String), ModelError> {
    let mut tokens = pointer::parse(path)?;
    let last = tokens.pop().ok_or_else(|| ModelError::invalid(path, "the operation needs a non-root path"))?;
    Ok((tokens, last))
}

/// RFC 6902 `add` semantics at `path` (the root is replaced; an object member is added or replaced; an array element
/// is inserted, `-` appending). `oldValue`, when the operation carries one, must be exactly the value overwritten;
/// an insertion that overwrites nothing must not carry one. Returns the concrete inverse of the insertion.
fn insert(root: &mut Value, path: &str, value: Value, op: &PatchOp) -> Result<Vec<PatchOp>, ModelError> {
    if path.is_empty() {
        if op.old_value.as_ref().is_some_and(|o| o != root) {
            return Err(patch_err(op, "oldValue does not match the replaced document"));
        }
        let old = std::mem::replace(root, value.clone());
        return Ok(vec![new_op("replace", "", None, Some(old), Some(value))]);
    }
    let (parent, last) = parent_and_last(path)?;
    let materialized = materialize_omitted(root, &parent);
    match pointer::get_mut(root, &parent) {
        Some(Value::Object(m)) => {
            if op.old_value.is_some() && m.get(&last) != op.old_value.as_ref() {
                return Err(patch_err(op, "oldValue does not match the overwritten member"));
            }
            let inserted = m.insert(last.clone(), value.clone());
            if materialized {
                // The inverse removes the member that did not exist before (JSON-04; C12-R2-11).
                let member = Value::Object(std::iter::once((last, value)).collect());
                return Ok(vec![new_op("remove", &pointer::join(&parent), None, None, Some(member))]);
            }
            Ok(match inserted {
                Some(old) => vec![new_op("replace", path, None, Some(old), Some(value))],
                None => vec![new_op("remove", path, None, None, Some(value))],
            })
        }
        Some(Value::Array(_)) if op.old_value.is_some() => {
            Err(patch_err(op, "an array insertion overwrites nothing and carries no oldValue"))
        }
        Some(Value::Array(a)) => {
            let i = if last == "-" {
                a.len()
            } else {
                pointer::array_index(&last).ok_or_else(|| patch_err(op, "invalid array index"))?
            };
            if i > a.len() {
                return Err(patch_err(op, "array index out of range"));
            }
            a.insert(i, value.clone());
            let mut at = parent;
            at.push(i.to_string());
            Ok(vec![new_op("remove", &pointer::join(&at), None, None, Some(value))])
        }
        _ => Err(patch_err(op, format!("no container at `{path}`"))),
    }
}

/// Members a writer omits while they hold their default `{}` (JSON-04: `meta`, `ext`).
const OMITTED_OBJECTS: [&str; 2] = ["meta", "ext"];

/// Restores an omitted `meta` / `ext` member on the way to `parent` (JSON-04 makes the omission of an empty member a
/// serialisation choice, so `/meta/x` is addressable on an object whose `meta` is empty). Only a model object's own
/// member qualifies (C12-R2-11): the parent path ends in `meta`/`ext`, its holder is a model object (it has a string
/// `type`), and no earlier token is inside opaque data (`meta`/`ext`). Returns whether the member was created; the
/// caller's inverse then removes the whole member, so the raw input is restored byte-exact.
fn materialize_omitted(root: &mut Value, parent: &[String]) -> bool {
    if pointer::get_mut(root, parent).is_some() {
        return false;
    }
    let Some((last, above)) = parent.split_last() else { return false };
    if !OMITTED_OBJECTS.contains(&last.as_str()) || above.iter().any(|t| OMITTED_OBJECTS.contains(&t.as_str())) {
        return false;
    }
    match pointer::get_mut(root, above) {
        Some(Value::Object(m)) if m.get("type").is_some_and(Value::is_string) => {
            m.insert(last.clone(), Value::Object(serde_json::Map::new()));
            true
        }
        _ => false,
    }
}

fn take(root: &mut Value, path: &str, op: &PatchOp) -> Result<Value, ModelError> {
    let (parent, last) = parent_and_last(path)?;
    match pointer::get_mut(root, &parent) {
        Some(Value::Object(m)) => m.shift_remove(&last).ok_or_else(|| patch_err(op, format!("nothing at `{path}`"))),
        Some(Value::Array(a)) => {
            let i = pointer::array_index(&last)
                .filter(|i| *i < a.len())
                .ok_or_else(|| patch_err(op, "array index out of range"))?;
            Ok(a.remove(i))
        }
        _ => Err(patch_err(op, format!("nothing at `{path}`"))),
    }
}

/// Validates and applies a range replace (C11-R2-03): `value` and `oldValue` must have the target's form (strings of
/// mouth letters for a mouth string, exposure runs for exposure), the range must be `from ≥ 1`,
/// `to = from + max(|old|, |new|) − 1`, and `oldValue` must be exactly the content of the window it replaces.
fn apply_range(target: &mut Value, op: &PatchOp) -> Result<(), ModelError> {
    let r = op.range.ok_or_else(|| patch_err(op, "range missing"))?;
    // Range semantics belong to the declared fields only (C11-R3-01): an element's `exposure` and a placement's
    // `mouthTrack/mouths`, never anything inside opaque `meta`/`ext` values (those are replaced wholesale).
    let tokens = pointer::parse(&op.path)?;
    if declared_frame_field(&tokens).is_none() {
        return Err(patch_err(op, "range operations apply only to `exposure` and `mouthTrack/mouths`"));
    }
    let (Some(value), Some(old)) = (op.value.as_ref(), op.old_value.as_ref()) else {
        return Err(patch_err(op, "a range replace needs value and oldValue"));
    };
    if r.from < 1 {
        return Err(patch_err(op, "range.from is a frame (≥ 1)"));
    }
    // 10 §5 (C11-R4-01): the window ends at frame `to`, which a scene of at most MAX_FRAMES frames bounds. Checked
    // before anything is expanded or resized.
    if u64::from(r.to) > MAX_FRAMES || u64::from(r.from) > MAX_FRAMES {
        return Err(limit_err(op, format!("the range ends after frame {MAX_FRAMES}, the scene-length limit (10 §5)")));
    }
    // The length of the result: the target (or the window, if it reaches past the end) with the old window
    // replaced by the new one.
    let result_len = |target_len: u64, old_len: u64, new_len: u64| {
        let from = u64::from(r.from) - 1;
        target_len.max(from + old_len) - old_len + new_len
    };
    let start = (r.from as usize) - 1;
    let check_to = |old_len: usize, new_len: usize| {
        let len = old_len.max(new_len).max(1);
        if u64::from(r.to) + 1 == u64::from(r.from) + len as u64 {
            Ok(())
        } else {
            Err(patch_err(op, format!("range.to must be from + {len} − 1 for these values")))
        }
    };
    match target {
        Value::String(s) => {
            let (Value::String(new), Value::String(old)) = (value, old) else {
                return Err(patch_err(op, "a mouth-string range replace takes string value and oldValue"));
            };
            let old: Vec<char> = old.chars().collect();
            let new: Vec<char> = new.chars().collect();
            if new.iter().any(|c| !"ABCDEFGX".contains(*c)) {
                return Err(patch_err(op, "a mouth-string value holds only the mouth letters A–G and X (10 §4.14)"));
            }
            check_to(old.len(), new.len())?;
            let len = s.chars().count() as u64;
            if result_len(len, old.len() as u64, new.len() as u64) > MAX_FRAMES {
                return Err(limit_err(op, format!("the mouth track would exceed {MAX_FRAMES} frames (10 §5)")));
            }
            let mut chars: Vec<char> = s.chars().collect();
            if chars.get(start..start + old.len()) != Some(old.as_slice()) {
                return Err(patch_err(op, "oldValue is not the current content of the range"));
            }
            chars.splice(start..start + old.len(), new);
            *s = chars.into_iter().collect();
            Ok(())
        }
        Value::Array(_) => {
            // Counts, totals, window and result length are all checked before expansion (C11-R4-01).
            let target_len = runs_total(target, "the target", op)?;
            let new_len = runs_total(value, "value", op)?;
            let old_len = runs_total(old, "oldValue", op)?;
            check_to(usize::try_from(old_len).unwrap_or(usize::MAX), usize::try_from(new_len).unwrap_or(usize::MAX))?;
            let total = result_len(target_len, old_len, new_len);
            if total > MAX_FRAMES {
                return Err(limit_err(
                    op,
                    format!("the exposure would cover {total} frames; at most {MAX_FRAMES} (10 §5)"),
                ));
            }
            let mut cells = Vec::new();
            let blank = intern(&mut cells, Value::Null);
            let mut frames = expand_runs(target, &mut cells).ok_or_else(|| patch_err(op, "not exposure runs"))?;
            let new = expand_runs(value, &mut cells).ok_or_else(|| patch_err(op, "value is not exposure runs"))?;
            let old = expand_runs(old, &mut cells).ok_or_else(|| patch_err(op, "oldValue is not exposure runs"))?;
            // Frames past the end are blank (10 §4.7).
            if frames.len() < start + old.len() {
                frames.resize(start + old.len(), blank);
            }
            if frames.get(start..start + old.len()) != Some(old.as_slice()) {
                return Err(patch_err(op, "oldValue is not the current content of the range"));
            }
            frames.splice(start..start + old.len(), new);
            let runs: Vec<ExposureRun> =
                serde_json::from_value(frames_to_runs(&frames, &cells)).map_err(|e| patch_err(op, e.to_string()))?;
            *target =
                serde_json::to_value(crate::object::canonical_runs(&runs)).map_err(|e| patch_err(op, e.to_string()))?;
            Ok(())
        }
        _ => Err(patch_err(op, "range operations apply to exposure runs and mouth strings")),
    }
}

/// JSON equality as RFC 6902 §4.6 defines it for `test`: numbers are equal when their values are, whatever their
/// spelling or storage (`0` and `0.0`, `100` and `1e2`), compared exactly (an integer is never rounded through a float,
/// so integers above 2^53 that differ are unequal); arrays element by element in order, objects by the same member names
/// with equal values in any order, and strings, booleans and `null` as themselves. Unlike types are unequal.
#[must_use]
pub fn json_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => number_equal(x, y),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_equal(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| json_equal(p, q)))
        }
        _ => a == b,
    }
}

/// Exact numeric equality of two JSON numbers (integers as `i128`; an integer equals a float only when the float is
/// integral and has that exact value).
fn number_equal(x: &serde_json::Number, y: &serde_json::Number) -> bool {
    let int = |n: &serde_json::Number| n.as_i64().map(i128::from).or_else(|| n.as_u64().map(i128::from));
    // Every JSON integer lies in [−2^63, 2^64); a float outside that range, or with a fraction, equals no integer.
    // `i64::MIN as f64` is −2^63 and `u64::MAX as f64` rounds to 2^64, both exact; inside that range an integral float
    // converts to `i128` exactly.
    let int_float =
        |i: i128, f: f64| f.trunc() == f && (i64::MIN as f64..u64::MAX as f64).contains(&f) && f as i128 == i;
    match (int(x), int(y), x.as_f64(), y.as_f64()) {
        (Some(i), Some(j), _, _) => i == j,
        (Some(i), None, _, Some(g)) => int_float(i, g),
        (None, Some(j), Some(f), _) => int_float(j, f),
        (None, None, Some(f), Some(g)) => f == g,
        _ => false,
    }
}

/// Applies one operation and returns its concrete inverse against the state it was applied to.
fn apply_op(v: &mut Value, op: &PatchOp) -> Result<Vec<PatchOp>, ModelError> {
    // 10 §2.6: an elided value is unknown, never `null`; the receiver rereads the object instead.
    if op.elided {
        return Err(patch_err(op, "the operation's values were elided; reread the object instead of applying it"));
    }
    let value = || op.value.clone().ok_or_else(|| patch_err(op, format!("`{}` needs a value", op.op)));
    // RFC 6902 §4.4/§4.5: `move` and `copy` name their source; a missing `from` is an error, not the root.
    let from = || op.from.clone().ok_or_else(|| patch_err(op, format!("`{}` needs `from`", op.op)));
    // Whole-value writes of a declared exposure carry the same run limits as range replaces (C11-R4-01): counts
    // ≥ 1 and at most a scene's frames, as a typed error before anything is applied.
    if matches!(op.op, "add" | "replace")
        && op.range.is_none()
        && let Some(runs @ Value::Array(_)) = &op.value
        && declared_frame_field(&pointer::parse(&op.path)?) == Some("exposure")
    {
        runs_total(runs, "value", op)?;
    }
    match op.op {
        "add" => insert(v, &op.path, value()?, op),
        "remove" => {
            let old = take(v, &op.path, op)?;
            Ok(vec![new_op("add", &op.path, None, Some(old), None)])
        }
        "replace" if op.range.is_some() => {
            let tokens = pointer::parse(&op.path)?;
            let target =
                pointer::get_mut(v, &tokens).ok_or_else(|| patch_err(op, format!("nothing at `{}`", op.path)))?;
            apply_range(target, op)?;
            Ok(vec![PatchOp {
                range: op.range,
                ..new_op("replace", &op.path, None, op.old_value.clone(), op.value.clone())
            }])
        }
        "replace" => {
            let new = value()?;
            let tokens = pointer::parse(&op.path)?;
            let target =
                pointer::get_mut(v, &tokens).ok_or_else(|| patch_err(op, format!("nothing at `{}`", op.path)))?;
            let old = std::mem::replace(target, new.clone());
            Ok(vec![new_op("replace", &op.path, None, Some(old), Some(new))])
        }
        "move" => {
            let from = from()?;
            if op.path.starts_with(&format!("{from}/")) {
                return Err(patch_err(op, "cannot move a value into itself"));
            }
            if from.is_empty() || op.path.is_empty() {
                return Err(patch_err(op, "`move` needs non-root paths"));
            }
            let item = take(v, &from, op)?;
            // The destination is resolved after the source was removed (RFC 6902 §4.4); undo the insertion first,
            // then put the value back at its source.
            let mut inverse = insert(v, &op.path, item.clone(), op)?;
            inverse.push(new_op("add", &from, None, Some(item), None));
            Ok(inverse)
        }
        "copy" => {
            let from = pointer::parse(&from()?)?;
            let item = pointer::get(v, &from).cloned().ok_or_else(|| patch_err(op, "nothing to copy"))?;
            insert(v, &op.path, item, op)
        }
        "test" => {
            let expected = value()?;
            let tokens = pointer::parse(&op.path)?;
            if !pointer::get(v, &tokens).is_some_and(|actual| json_equal(actual, &expected)) {
                return Err(ModelError::with_details(
                    codes::PATCH_TEST_FAILED,
                    format!("test failed at `{}`", op.path),
                    json!({ "pointer": op.path }),
                ));
            }
            Ok(Vec::new())
        }
        other => Err(patch_err(op, format!("unknown operation `{other}`"))),
    }
}

/// Applies a patch to a JSON value (RFC 6902 plus the range form). All-or-nothing: on error the input is returned
/// unchanged through the error path.
///
/// # Errors
/// `arg.invalid` (with `details.pointer`) for a path that does not exist, a missing `value` or `from`, an elided
/// operation, an `oldValue` that is not what the operation overwrites, or a malformed range operation;
/// `doc.patchTestFailed` for a failing `test`.
pub fn apply(value: &Value, patch: &[PatchOp]) -> Result<Value, ModelError> {
    apply_with_inverse(value, patch).map(|(v, _)| v)
}

/// Replaces values and old values larger than [`ELIDE_BYTES`] by `elided: true` (events and `doc.diff`).
pub fn elide(changes: &mut [Change]) {
    for c in changes {
        for op in c.patch.iter_mut().flatten() {
            let big = |v: &Option<Value>| {
                v.as_ref().is_some_and(|v| serde_json::to_string(v).map_or(true, |s| s.len() > ELIDE_BYTES))
            };
            if big(&op.value) || big(&op.old_value) {
                op.value = None;
                op.old_value = None;
                op.elided = true;
            }
        }
    }
}

/// Groups changes by type for summaries (`doc.diff {detail: "summary"}`).
#[must_use]
pub fn summary(changes: &[Change]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for c in changes {
        *m.entry(format!("{}.{:?}", c.ty, c.op)).or_insert(0) += 1;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(kind: &'static str, path: &str, from: Option<&str>, value: Option<Value>, old: Option<Value>) -> PatchOp {
        PatchOp { from: from.map(str::to_owned), ..new_op(kind, path, None, value, old) }
    }

    fn range_at(path: &str, value: Value, old: Value, from: u32, to: u32) -> PatchOp {
        PatchOp { range: Some(FrameRange { from, to }), ..op("replace", path, None, Some(value), Some(old)) }
    }

    fn mouths(value: Value, old: Value, from: u32, to: u32) -> PatchOp {
        range_at("/mouthTrack/mouths", value, old, from, to)
    }

    fn exposure(value: Value, old: Value, from: u32, to: u32) -> PatchOp {
        range_at("/exposure", value, old, from, to)
    }

    #[test]
    fn range_replace_checks_types_window_and_bounds() {
        let doc = json!({"mouthTrack": {"mouths": "ABC"}});
        assert_eq!(
            apply(&doc, &[mouths(json!("X"), json!("B"), 2, 2)]).unwrap(),
            json!({"mouthTrack": {"mouths": "AXC"}})
        );
        for bad in [
            mouths(json!(42), json!("B"), 2, 2),     // value of the wrong type
            mouths(json!("X"), json!(7), 2, 2),      // oldValue of the wrong type
            mouths(json!("X"), json!("C"), 2, 2),    // oldValue is not the window's content
            mouths(json!("X"), json!("B"), 2, 3),    // `to` inconsistent with the values
            mouths(json!("X"), json!("B"), 0, 0),    // frame 0
            mouths(json!("Z"), json!("B"), 2, 2),    // not a mouth letter
            mouths(json!("XX"), json!("BCD"), 2, 4), // window past the end
        ] {
            assert!(apply(&doc, std::slice::from_ref(&bad)).is_err(), "{bad:?}");
        }
        let runs = json!({"exposure": [["a", 2], ["b", 1]]});
        let ok = exposure(json!([["c", 1]]), json!([["a", 1]]), 2, 2);
        assert_eq!(
            apply(&runs, std::slice::from_ref(&ok)).unwrap(),
            json!({"exposure": [["a", 1], ["c", 1], ["b", 1]]})
        );
        for bad in [
            exposure(json!("X"), json!([["a", 1]]), 2, 2), // value of the wrong form
            exposure(json!([["c", 1]]), json!([["b", 1]]), 2, 2), // oldValue is not the window's content
            exposure(json!([["c", 0]]), json!([["a", 1]]), 2, 2), // zero-count run (C11-R3-03)
            exposure(json!([["c", 1], ["d", 0]]), json!([["a", 1]]), 2, 2),
            exposure(json!([["c", 1]]), json!([["a", 1], ["a", 0]]), 2, 2),
        ] {
            assert!(apply(&runs, std::slice::from_ref(&bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn range_operations_apply_only_to_declared_fields() {
        let doc = json!({"meta": {"tool": {"mouthTrack": {"mouths": "hello"}}},
            "ext": {"com.example": {"mouthTrack": {"mouths": "hello"}}}, "note": "hello"});
        for path in ["/meta/tool/mouthTrack/mouths", "/ext/com.example/mouthTrack/mouths", "/note"] {
            let p = range_at(path, json!("world"), json!("hello"), 1, 5);
            assert!(apply(&doc, std::slice::from_ref(&p)).is_err(), "{path}");
        }
        // A diff of such opaque text is an ordinary replace that applies.
        let mut after = doc.clone();
        after["meta"]["tool"]["mouthTrack"]["mouths"] = json!("world");
        let patch = diff_json(&doc, &after, "", ObjectType::SoundPlacement);
        assert!(patch.iter().all(|o| o.range.is_none()), "{patch:?}");
        assert_eq!(apply(&doc, &patch).unwrap(), after);
    }

    /// C11-R4-01: every frame-bearing write is bounded by the scene-length limit (10 §5) at the patch boundary, with a
    /// typed error and nothing applied — exactly at the limit is valid, one frame over is not.
    #[test]
    fn frame_bearing_writes_are_bounded_at_the_scene_limit() {
        let max = u32::try_from(MAX_FRAMES).unwrap();
        let limited = |r: Result<Value, ModelError>, path: &str| {
            let e = r.unwrap_err();
            assert_eq!(e.code(), codes::LIMIT_EXCEEDED, "{e:?}");
            assert_eq!(e.details()["pointer"], path);
        };
        let doc = json!({"exposure": [["a", 4]], "mouthTrack": {"mouths": "AB"}});
        // Exposure range: the replacement's own total.
        assert!(apply(&doc, &[exposure(json!([["b", max]]), json!([["a", 4]]), 1, max)]).is_ok());
        limited(apply(&doc, &[exposure(json!([["b", max + 1]]), json!([["a", 4]]), 1, max + 1)]), "/exposure");
        // Exposure range: a one-frame window at / past the last frame.
        assert!(apply(&doc, &[exposure(json!([["b", 1]]), json!([[null, 1]]), max, max)]).is_ok());
        limited(apply(&doc, &[exposure(json!([["b", 1]]), json!([[null, 1]]), max + 1, max + 1)]), "/exposure");
        // Exposure range: a short window that lengthens a full exposure past the limit.
        let full = json!({"exposure": [["a", max]]});
        assert!(apply(&full, &[exposure(json!([["b", 1]]), json!([["a", 1]]), max, max)]).is_ok());
        limited(apply(&full, &[exposure(json!([["b", 2]]), json!([["a", 1]]), max, max + 1)]), "/exposure");
        // Exposure range: an oversized oldValue or target is refused before expansion.
        limited(apply(&doc, &[exposure(json!([["b", 1]]), json!([["a", max + 1]]), 1, max + 1)]), "/exposure");
        let huge = json!({"exposure": [["a", u32::MAX]]});
        limited(apply(&huge, &[exposure(json!([["b", 1]]), json!([["a", 1]]), 1, 1)]), "/exposure");
        // Whole-value writes of the exposure.
        for kind in ["replace", "add"] {
            assert!(apply(&doc, &[op(kind, "/exposure", None, Some(json!([["b", max]])), None)]).is_ok(), "{kind}");
            limited(
                apply(&doc, &[op(kind, "/exposure", None, Some(json!([["b", max], [null, 1]])), None)]),
                "/exposure",
            );
            assert!(apply(&doc, &[op(kind, "/exposure", None, Some(json!([["b", 0]])), None)]).is_err(), "{kind}");
        }
        // Opaque lookalikes are not run-bearing fields.
        let opaque = op("replace", "/meta/exposure", None, Some(json!([["b", u32::MAX]])), None);
        assert!(apply(&json!({"meta": {"exposure": 1}}), &[opaque]).is_ok());
        // Mouth track: window and resulting length.
        let x = |n: u32| "X".repeat(n as usize);
        let at_limit = json!({"mouthTrack": {"mouths": x(max)}});
        assert!(apply(&doc, &[mouths(json!(x(max)), json!("AB"), 1, max)]).is_ok());
        limited(apply(&doc, &[mouths(json!(x(max + 1)), json!("AB"), 1, max + 1)]), "/mouthTrack/mouths");
        assert!(apply(&at_limit, &[mouths(json!("A"), json!("X"), max, max)]).is_ok());
        limited(apply(&at_limit, &[mouths(json!("AA"), json!("X"), max, max + 1)]), "/mouthTrack/mouths");
        limited(apply(&doc, &[mouths(json!("A"), json!(""), max + 1, max + 1)]), "/mouthTrack/mouths");
    }

    #[test]
    fn move_and_copy_need_from() {
        for kind in ["move", "copy"] {
            assert!(apply(&json!({"a": 1}), &[op(kind, "/b", None, None, None)]).is_err(), "{kind}");
        }
        assert_eq!(
            apply(&json!({"a": 1}), &[op("copy", "/b", Some(""), None, None)]).unwrap(),
            json!({"a": 1, "b": {"a": 1}})
        );
    }

    #[test]
    fn inverse_against_pre_state_is_concrete() {
        let doc = json!({"a": [1, 2], "o": {"x": 1}});
        let patch =
            [op("add", "/a/-", None, Some(json!(3)), None), op("move", "/o/x", Some("/a/0"), None, Some(json!(1)))];
        let (after, inverse) = apply_with_inverse(&doc, &patch).unwrap();
        assert_eq!(inverse[0].path, "/o/x");
        assert!(inverse.iter().all(|o| !o.path.ends_with("/-")), "{inverse:?}");
        assert_eq!(apply(&after, &inverse).unwrap(), doc);
    }

    /// The list comparison as it was before ruling G-22 (the oracle): one `move` for each item the walk finds out of
    /// its place.
    fn walked(a: &[Value], b: &[Value], path: &str) -> Vec<PatchOp> {
        let mut out = Vec::new();
        let in_b: std::collections::HashSet<String> = b.iter().map(stub_key).collect();
        let mut cur: Vec<Value> = Vec::new();
        let mut removed: Vec<(usize, &Value)> = Vec::new();
        for (i, v) in a.iter().enumerate() {
            if in_b.contains(&stub_key(v)) { cur.push(v.clone()) } else { removed.push((i, v)) }
        }
        for (i, v) in removed.into_iter().rev() {
            out.push(PatchOp::remove(format!("{path}/{i}"), v.clone()));
        }
        let cur_keys: Vec<String> = cur.iter().map(stub_key).collect();
        let in_cur: std::collections::HashSet<&str> = cur_keys.iter().map(String::as_str).collect();
        let b_keys: Vec<String> = b.iter().map(stub_key).collect();
        if b_keys.iter().filter(|k| in_cur.contains(k.as_str())).eq(cur_keys.iter()) {
            for (i, (want, k)) in b.iter().zip(&b_keys).enumerate() {
                if !in_cur.contains(k.as_str()) {
                    out.push(PatchOp::add(format!("{path}/{i}"), want.clone()));
                }
            }
            return out;
        }
        for (i, want) in b.iter().enumerate() {
            let k = stub_key(want);
            if cur.get(i).map(stub_key).as_deref() == Some(k.as_str()) {
                continue;
            }
            match cur.iter().position(|v| stub_key(v) == k) {
                Some(j) => {
                    let item = cur.remove(j);
                    cur.insert(i, item);
                    out.push(PatchOp::mv(format!("{path}/{j}"), format!("{path}/{i}")));
                }
                None => {
                    cur.insert(i, want.clone());
                    out.push(PatchOp::add(format!("{path}/{i}"), want.clone()));
                }
            }
        }
        out
    }

    /// Whether moving one item of `x` gives `y`, by trying each item: its new place is where `y` holds it.
    fn some_move(x: &[String], y: &[String]) -> bool {
        (0..x.len()).any(|i| {
            let Some(j) = y.iter().position(|k| *k == x[i]) else { return false };
            let rest = |v: &[String], skip: usize| -> Vec<usize> { (0..v.len()).filter(|n| *n != skip).collect() };
            i != j && rest(x, i).iter().zip(&rest(y, j)).all(|(p, q)| x[*p] == y[*q])
        })
    }

    /// Rulings G-22 item 2 and G-23 item 1: the one-move path writes one `move`, and every other patch is the earlier
    /// walk's, operation for operation. Random lists (6,000 of 0 to 12 stubs, then 400 of up to 300) with removals,
    /// additions, one move, several moves, a swap or a reversal, the kept items in any of these orders.
    /// Controls (tried), each failing: the fast path taking an order two moves make; the walk's count keeping the items
    /// already placed.
    #[test]
    fn one_moved_item_is_one_move_and_every_other_list_diff_is_unchanged() {
        let mut seed: u64 = 0x1234_5678_9ABC_DEF1;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(seed >> 33).unwrap() % n.max(1)
        };
        let stub = |i: usize| json!({ "id": format!("it_{i}"), "type": "element" });
        let (mut fast, mut shorter, mut others, mut both_ways, mut longest) = (0, 0, 0, [0, 0], 0);
        for case in 0..6_400 {
            let long = case >= 6_000;
            let n = if long { 13 + next(288) } else { next(13) };
            let a: Vec<Value> = (0..n).map(stub).collect();
            let mut b = a.clone();
            let moves = match case % 6 {
                0 => 0,
                1 | 2 => 1,
                3 => 2 + next(if long { 60 } else { 3 }),
                _ => 0,
            };
            for _ in 0..moves {
                if !b.is_empty() {
                    let item = b.remove(next(b.len()));
                    b.insert(next(b.len() + 1), item);
                }
            }
            if case % 6 == 4 && b.len() > 1 {
                let (i, j) = (next(b.len()), next(b.len()));
                b.swap(i, j);
            }
            if case % 6 == 5 {
                b.reverse();
            }
            if case % 4 == 1 || case % 12 == 0 {
                for _ in 0..next(if long { 40 } else { 4 }) {
                    if !b.is_empty() {
                        b.remove(next(b.len()));
                    }
                }
            }
            if case % 4 == 2 || case % 12 == 0 {
                for n in 0..next(if long { 40 } else { 4 }) {
                    b.insert(next(b.len() + 1), stub(1_000 + n));
                }
            }
            let mut new = Vec::new();
            diff_collection(&a, &b, "/l", &mut new);
            let old = walked(&a, &b, "/l");
            for patch in [&new, &old] {
                let got = apply(&json!({ "l": a }), patch).unwrap();
                assert_eq!(got, json!({ "l": b }), "case {case}: {patch:?} on {a:?}");
            }
            let keys = |v: &[Value]| v.iter().map(stub_key).collect::<Vec<_>>();
            let (ka, kb) = (keys(&a), keys(&b));
            longest = longest.max(new.len());
            let kept: Vec<String> = ka.iter().filter(|k| kb.contains(k)).cloned().collect();
            if kept.len() == kb.len() && kept != kb && some_move(&kept, &kb) {
                let (moved, removes) = new.split_last().unwrap();
                assert_eq!(moved.op, "move", "case {case}: {new:?}");
                assert!(removes.iter().all(|o| o.op == "remove"), "case {case}: {new:?}");
                assert_eq!(removes.len(), a.len() - kept.len(), "case {case}: {new:?}");
                fast += 1;
                shorter += usize::from(new.len() < old.len());
                let (from, to) = one_move(&kept, &kb).unwrap();
                both_ways[usize::from(to > from)] += 1;
            } else {
                assert_eq!(new, old, "case {case}: an input that is not the fast path's, {a:?} to {b:?}");
                others += 1;
            }
        }
        assert!(fast > 1_000 && shorter > 300 && others > 1_000, "{fast} {shorter} {others}");
        assert!(longest > 200, "long patches are compared too: {longest}");
        assert!(both_ways.iter().all(|n| *n > 300), "earlier and later: {both_ways:?}");
    }

    /// Ruling G-23 item 1: 20,000 items in the reverse order within a stated time, and the patch gives that order. The
    /// earlier walk took about four times its 10,000-swatch time of 7 s in a release build; this is a debug build.
    #[test]
    fn a_long_list_reversed_is_compared_in_seconds() {
        const N: usize = 20_000;
        let a: Vec<Value> = (0..N).map(|i| json!({ "id": format!("it_{i}"), "type": "element" })).collect();
        let b: Vec<Value> = a.iter().rev().cloned().collect();
        let start = std::time::Instant::now();
        let mut ops = Vec::new();
        diff_collection(&a, &b, "/l", &mut ops);
        let took = start.elapsed();
        // Each item but the last is taken from the list's end to its place.
        assert_eq!(ops.len(), N - 1);
        assert!(ops.iter().enumerate().all(|(i, o)| *o == PatchOp::mv(format!("/l/{}", N - 1), format!("/l/{i}"))));
        assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    }
}
