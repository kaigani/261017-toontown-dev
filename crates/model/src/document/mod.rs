//! The document: an immutable, cheaply clonable snapshot of one project (10 §3).
//!
//! Objects that the package stores in their own entries (project, palettes, drawing banks, drawings, scenes,
//! elements, the local library; 10 LAY-01) are held behind `Arc`s keyed by ID, so cloning a document copies only
//! pointers and two snapshots share every unchanged entry (copy-on-write; 10 D15, 11 §16.5). Objects that live
//! inline in an entry (styles, swatches, pens, assets, transitions, nodes, strokes, channels, keys, motion points,
//! particle blocks, placements, sequences, library folders and items) are found through an index built when the
//! snapshot is assembled.
//!
//! A `Document` has **no mutating API**. It is built from validated parts ([`Document::from_parts`]); the executor
//! (C1.2) derives each next snapshot from the previous one inside a transaction and is the only component that holds
//! the open project's current snapshot.

mod find;
mod index;
mod paths;
mod render;
mod stamp;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::json;

use crate::entities::drawing::{Drawing, DrawingBank};
use crate::entities::element::{Element, ElementType, ParamSlot};
use crate::entities::library::Library;
use crate::entities::palette::Palette;
use crate::entities::project::Project;
use crate::entities::scene::{Scene, TreeNode};
use crate::error::{ModelError, codes};
use crate::id::Id;
use crate::validate::{Check, Issues};

pub use index::{EntryKey, IndexOwned, Location};
pub use paths::{ResolveContext, Target};
pub use render::{RenderOptions, Slot as SlotKind, slots as slots_of};

/// Maximum scene length in frames (10 §5).
pub const MAX_SCENE_LENGTH: u64 = 100_000;

/// Severity of a document issue (10 §10.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    /// Informational.
    Info,
    /// Warning: the document is usable.
    Warning,
    /// Error: the document violates an integrity rule.
    Error,
}

/// A problem found in a document (the core of 10 §10.4 `Issue`; `issueId` and `fixes` are added by `doc.validate`).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// Stable code (10 §9).
    pub code: &'static str,
    /// Severity.
    pub severity: Severity,
    /// The object the issue is about.
    pub object_id: Option<String>,
    /// JSON Pointer into that object's JSON.
    pub pointer: String,
    /// Human-readable message.
    pub message: String,
}

impl Issue {
    fn error(code: &'static str, object: &Id, pointer: &str, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            object_id: Some(object.as_str().to_owned()),
            pointer: pointer.to_owned(),
            message: message.into(),
        }
    }

    fn warning(code: &'static str, object: &Id, pointer: &str, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            object_id: Some(object.as_str().to_owned()),
            pointer: pointer.to_owned(),
            message: message.into(),
        }
    }

    /// The issue as a model error.
    #[must_use]
    pub fn to_error(&self) -> ModelError {
        ModelError::with_details(
            self.code,
            self.message.clone(),
            json!({ "objectId": self.object_id, "pointer": self.pointer, "severity": self.severity }),
        )
    }
}

/// The entry objects of a document, before assembly.
#[derive(Debug, Clone)]
pub struct DocumentParts {
    /// `documentRev` of the snapshot.
    pub document_rev: u64,
    /// The project entry.
    pub project: Project,
    /// Palette entries.
    pub palettes: Vec<Palette>,
    /// Drawing-bank entries.
    pub banks: Vec<DrawingBank>,
    /// Drawing entries.
    pub drawings: Vec<Drawing>,
    /// Scene entries.
    pub scenes: Vec<Scene>,
    /// Element entries.
    pub elements: Vec<Element>,
    /// The local library entry.
    pub library: Library,
}

/// The element → scene, bank → users and drawing → bank maps, as the document holds them (the oracle's reference).
#[cfg(any(debug_assertions, feature = "commit-oracle"))]
type DerivedMaps = (HashMap<Id, Id>, HashMap<Id, Vec<Id>>, HashMap<Id, Id>);

/// What a document's own structure holds beside another (ruling F-30 item 1; [`Document::structure_owned_beside`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DocumentOwned {
    /// The entries of its entry collections (palettes, banks, drawings, scenes, elements).
    pub collection_entries: usize,
    /// The entries of its validated-entry map, when not shared.
    pub validated_entries: usize,
}

/// A staged commit: the next document and the undo and redo patches of each entry it changed.
type StagedCommit = Result<(Document, Vec<EntryCommit>), Vec<ModelError>>;

/// The undo and redo patches of one entry changed by [`Document::with_patched_entries`].
#[derive(Debug, Clone, PartialEq)]
pub struct EntryCommit {
    /// The entry.
    pub key: EntryKey,
    /// Turns the committed entry back into the pre-state (canonical, verified).
    pub undo: Vec<crate::change::PatchOp>,
    /// Turns the pre-state into the committed entry (canonical, verified).
    pub redo: Vec<crate::change::PatchOp>,
}

/// The commits the key fast path has made, in test builds (ruling F-59 item 2: tests require that it is taken).
#[cfg(any(debug_assertions, feature = "commit-oracle"))]
static KEY_FAST_COMMITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many commits the key fast path has made in this process (test builds only: `debug_assertions` or the
/// `commit-oracle` feature), so that a test can require a key edit, its undo and its redo to take it.
#[cfg(any(debug_assertions, feature = "commit-oracle"))]
#[must_use]
pub fn key_fast_path_commits() -> u64 {
    KEY_FAST_COMMITS.load(std::sync::atomic::Ordering::Relaxed)
}

/// An operation on a channel's keys or motion points at `tail` (`<index>` or `<index>/<member…>`): a whole item
/// ([`whole_item`]), or a member of one item, applied to the item's JSON, which passes the object input path again.
fn item_op<T: crate::entities::ModelObject + crate::validate::Check>(
    list: &mut Vec<T>,
    tail: &str,
    op: &crate::change::PatchOp,
) -> Option<()> {
    let (index, rest) = match tail.split_once('/') {
        Some((i, r)) => (i, Some(r)),
        None => (tail, None),
    };
    let index = crate::pointer::array_index(index)?;
    let Some(rest) = rest else { return whole_item(list, index, op.op, op.value.as_ref()) };
    let item = list.get_mut(index)?;
    let json = crate::object::to_json(&*item).ok()?;
    let inner = crate::change::PatchOp { path: format!("/{rest}"), ..op.clone() };
    let next = crate::change::apply(&json, std::slice::from_ref(&inner)).ok()?;
    *item = crate::object::from_json(&next).ok()?;
    Some(())
}

/// One whole item of a channel's keys or motion points added (`index` at most the length), removed or replaced at its
/// position, a new item through the object input path on its own; `None` for any other operation or a refused item.
fn whole_item<T: crate::entities::ModelObject + crate::validate::Check>(
    list: &mut Vec<T>,
    index: usize,
    op: &str,
    value: Option<&serde_json::Value>,
) -> Option<()> {
    match op {
        "add" if index <= list.len() => list.insert(index, crate::object::from_json(value?).ok()?),
        "remove" if index < list.len() => {
            list.remove(index);
        }
        "replace" if index < list.len() => *list.get_mut(index)? = crate::object::from_json(value?).ok()?,
        _ => return None,
    }
    Some(())
}

/// Whether two channels are equal but for their keys (the key fast path's undo, design note 5 §3.1).
fn shell_eq(a: &crate::entities::channel::Channel, b: &crate::entities::channel::Channel) -> bool {
    a.id == b.id
        && a.ty == b.ty
        && a.rev == b.rev
        && a.name == b.name
        && a.curve_type == b.curve_type
        && a.points == b.points
        && a.meta == b.meta
        && a.ext == b.ext
}

/// The undo of a channel's key edit as `change::diff_json` gives it for the channel's `keys` (committed `ka` against
/// the keys as they were, `kb`), built from the keys that differ only: lists of different lengths are diffed by key id
/// (one `remove` per added key in descending index, the content diff of each kept pair at its position among the
/// kept, one `add` per removed key), lists of equal length key by key. `None` where the general diff would take
/// another form (repeated ids, kept keys reordered): the caller then diffs the whole channel.
fn keys_undo(
    path: &str,
    ka: &[crate::entities::channel::Key],
    kb: &[crate::entities::channel::Key],
) -> Option<Vec<crate::change::PatchOp>> {
    use crate::change::PatchOp;
    let ty = crate::types::ObjectType::Element;
    let json = |k: &crate::entities::channel::Key| crate::object::to_json(k).ok();
    let mut out = Vec::new();
    if ka.len() == kb.len() {
        for (i, (x, y)) in ka.iter().zip(kb).enumerate() {
            if x != y {
                out.extend(crate::change::diff_json(&json(x)?, &json(y)?, &format!("{path}/{i}"), ty));
            }
        }
        return Some(out);
    }
    let in_a: HashMap<&str, usize> = ka.iter().enumerate().map(|(i, k)| (k.id.as_str(), i)).collect();
    let in_b: HashMap<&str, usize> = kb.iter().enumerate().map(|(i, k)| (k.id.as_str(), i)).collect();
    if in_a.len() != ka.len() || in_b.len() != kb.len() {
        return None;
    }
    let kept_a: Vec<&crate::entities::channel::Key> = ka.iter().filter(|k| in_b.contains_key(k.id.as_str())).collect();
    let kept_b: Vec<&crate::entities::channel::Key> = kb.iter().filter(|k| in_a.contains_key(k.id.as_str())).collect();
    if kept_a.len() != kept_b.len() || kept_a.iter().zip(&kept_b).any(|(x, y)| x.id != y.id) {
        return None;
    }
    for (i, k) in ka.iter().enumerate().rev() {
        if !in_b.contains_key(k.id.as_str()) {
            out.push(PatchOp {
                op: "remove",
                from: None,
                path: format!("{path}/{i}"),
                range: None,
                value: None,
                old_value: Some(json(k)?),
                elided: false,
            });
        }
    }
    for (pos, (x, y)) in kept_a.iter().zip(&kept_b).enumerate() {
        if x != y {
            out.extend(crate::change::diff_json(&json(x)?, &json(y)?, &format!("{path}/{pos}"), ty));
        }
    }
    for (j, k) in kb.iter().enumerate() {
        if !in_a.contains_key(k.id.as_str()) {
            out.push(PatchOp {
                op: "add",
                from: None,
                path: format!("{path}/{j}"),
                range: None,
                value: Some(json(k)?),
                old_value: None,
                elided: false,
            });
        }
    }
    Some(out)
}

/// A patch from `from` to `to`, verified to reproduce `to` exactly; a whole-entry `replace` otherwise.
/// The verified diffs that fell back to the whole-entry replace, since the process started (M6 C6.1p, ruling F-23:
/// a test shows the fallback is rare, not the usual path).
static DIFF_FALLBACKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The verified diffs computed, since the process started.
static DIFFS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `(verified diffs computed, of which fell back to the whole-entry replace)` since the process started.
#[must_use]
pub fn diff_fallbacks() -> (u64, u64) {
    use std::sync::atomic::Ordering::Relaxed;
    (DIFFS.load(Relaxed), DIFF_FALLBACKS.load(Relaxed))
}

fn verified_diff(
    from: &serde_json::Value,
    to: &serde_json::Value,
    ty: crate::types::ObjectType,
) -> Vec<crate::change::PatchOp> {
    DIFFS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let patch = crate::change::diff_json(from, to, "", ty);
    if crate::change::apply(from, &patch).ok().as_ref() == Some(to) {
        return patch;
    }
    DIFF_FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    vec![crate::change::PatchOp {
        op: "replace",
        from: None,
        path: String::new(),
        range: None,
        value: Some(to.clone()),
        old_value: Some(from.clone()),
        elided: false,
    }]
}

/// An entry's JSON after a patch, where the entry may be created (`add ""` while absent) or removed (`remove ""`) by
/// the patch; every other operation applies through `change::apply_with_inverse` (frame limits re-checked).
fn entry_after(
    before: Option<&serde_json::Value>,
    patch: &[crate::change::PatchOp],
    key: &EntryKey,
) -> Result<Option<serde_json::Value>, Vec<ModelError>> {
    let mut cur = before.cloned();
    let mut rest: Vec<crate::change::PatchOp> = Vec::new();
    let flush =
        |cur: &mut Option<serde_json::Value>, rest: &mut Vec<crate::change::PatchOp>| -> Result<(), Vec<ModelError>> {
            if rest.is_empty() {
                return Ok(());
            }
            let Some(v) = cur.as_ref() else {
                return Err(vec![ModelError::with_details(
                    codes::ARG_INVALID,
                    format!("the entry {key:?} does not exist"),
                    json!({ "pointer": rest[0].path }),
                )]);
            };
            let (after, _) = crate::change::apply_with_inverse(v, rest).map_err(|e| vec![e])?;
            *cur = Some(after);
            rest.clear();
            Ok(())
        };
    for op in patch {
        match (op.op, op.path.is_empty(), cur.is_some() || !rest.is_empty()) {
            ("add", true, false) => cur = op.value.clone(),
            ("remove", true, true) => {
                flush(&mut cur, &mut rest)?;
                cur = None;
            }
            _ => rest.push(op.clone()),
        }
    }
    flush(&mut cur, &mut rest)?;
    Ok(cur)
}

/// An immutable snapshot of a project.
#[derive(Debug, Clone)]
pub struct Document {
    document_rev: u64,
    project: Arc<Project>,
    palettes: BTreeMap<Id, Arc<Palette>>,
    banks: BTreeMap<Id, Arc<DrawingBank>>,
    drawings: BTreeMap<Id, Arc<Drawing>>,
    scenes: BTreeMap<Id, Arc<Scene>>,
    elements: BTreeMap<Id, Arc<Element>>,
    library: Arc<Library>,
    index: Arc<index::Index>,
    /// Scene of each element.
    element_scene: Arc<HashMap<Id, Id>>,
    /// Elements using each bank, in canonical order.
    bank_users: Arc<HashMap<Id, Vec<Id>>>,
    /// Bank of each drawing.
    drawing_bank: Arc<HashMap<Id, Id>>,
    /// Problems found while assembling the parts (entries given twice; C11-R1-01).
    assembly: Arc<Vec<Issue>>,
    /// Entries known to satisfy every object-local rule: entry → address of the validated `Arc`. Entries are
    /// immutable, so a validated entry stays valid; `issues()` skips its object-local re-check, and the result is
    /// identical to checking it (C1.2 touched-entry validation).
    validated: Arc<HashMap<EntryKey, usize>>,
}

impl Document {
    /// Assembles and checks a document: the validated constructor. Parts are typed values that may come from the
    /// public `Deserialize` impls without having passed [`crate::object::from_json`], so every entry first runs
    /// through that input path again ([`crate::object::revalidate`]: depth limit, normalisation, schema, canonical
    /// form, object-local rules; C11-R1-02). Then the document-level integrity rules of 10 §5 and §7.2 apply, and an
    /// entry given twice is an error, never a silent overwrite (C11-R1-01).
    ///
    /// # Errors
    /// Every error found (object input errors with their codes and `details.objectId`, integrity rules with the
    /// codes of 10 §9). Warnings (e.g. unresolved colour IDs) do not prevent assembly; read them with
    /// [`Document::issues`].
    pub fn from_parts(parts: DocumentParts) -> Result<Self, Vec<ModelError>> {
        let parts = Self::revalidate_parts(parts)?;
        let mut doc = Self::assemble(parts);
        // Every entry just passed the full object input path.
        for key in doc.entry_keys() {
            doc.mark_validated(&key);
        }
        let errors: Vec<ModelError> =
            doc.issues().into_iter().filter(|i| i.severity == Severity::Error).map(|i| i.to_error()).collect();
        if errors.is_empty() { Ok(doc) } else { Err(errors) }
    }

    fn revalidate_parts(parts: DocumentParts) -> Result<DocumentParts, Vec<ModelError>> {
        fn one<T: crate::entities::ModelObject + Check>(o: &T, errors: &mut Vec<ModelError>) -> Option<T> {
            match crate::object::revalidate(o) {
                Ok(v) => Some(v),
                Err(es) => {
                    for e in es {
                        let mut details = e.details().clone();
                        if let Some(m) = details.as_object_mut() {
                            m.insert("objectId".into(), json!(o.object_id().as_str()));
                        }
                        errors.push(ModelError::with_details(e.code(), e.message().to_owned(), details));
                    }
                    None
                }
            }
        }
        fn many<T: crate::entities::ModelObject + Check>(v: &[T], errors: &mut Vec<ModelError>) -> Vec<T> {
            v.iter().filter_map(|o| one(o, errors)).collect()
        }
        let mut errors = Vec::new();
        let out = DocumentParts {
            document_rev: parts.document_rev,
            project: one(&parts.project, &mut errors).unwrap_or(parts.project.clone()),
            palettes: many(&parts.palettes, &mut errors),
            banks: many(&parts.banks, &mut errors),
            drawings: many(&parts.drawings, &mut errors),
            scenes: many(&parts.scenes, &mut errors),
            elements: many(&parts.elements, &mut errors),
            library: one(&parts.library, &mut errors).unwrap_or(parts.library.clone()),
        };
        if errors.is_empty() { Ok(out) } else { Err(errors) }
    }

    /// Assembles a document without rejecting integrity errors (the load path reports and repairs them, 10 §7.2).
    /// An entry ID given twice keeps the first entry and reports `id.duplicate` with the dropped entry's name.
    #[must_use]
    pub fn assemble(parts: DocumentParts) -> Self {
        fn collect<T>(
            items: Vec<T>,
            id: impl Fn(&T) -> &Id,
            name: impl Fn(&T) -> &str,
            what: &str,
            issues: &mut Vec<Issue>,
        ) -> BTreeMap<Id, Arc<T>> {
            let mut out = BTreeMap::new();
            for item in items {
                let key = id(&item).clone();
                if out.contains_key(&key) {
                    issues.push(Issue::error(
                        codes::ID_DUPLICATE,
                        &key,
                        "",
                        format!("{what} `{key}` is given more than once (dropped duplicate named `{}`)", name(&item)),
                    ));
                    continue;
                }
                out.insert(key, Arc::new(item));
            }
            out
        }
        let mut assembly = Vec::new();
        let palettes = collect(parts.palettes, |p| &p.id, |p| &p.name, "palette", &mut assembly);
        let banks = collect(parts.banks, |b| &b.id, |_| "", "drawing bank", &mut assembly);
        let drawings = collect(parts.drawings, |d| &d.id, |d| &d.name, "drawing", &mut assembly);
        let scenes = collect(parts.scenes, |s| &s.id, |s| &s.name, "scene", &mut assembly);
        let elements = collect(parts.elements, |e| &e.id, |e| &e.name, "element", &mut assembly);
        let mut doc = Self {
            document_rev: parts.document_rev,
            project: Arc::new(parts.project),
            palettes,
            banks,
            drawings,
            scenes,
            elements,
            library: Arc::new(parts.library),
            index: Arc::new(index::Index::default()),
            element_scene: Arc::new(HashMap::new()),
            bank_users: Arc::new(HashMap::new()),
            drawing_bank: Arc::new(HashMap::new()),
            assembly: Arc::new(assembly),
            validated: Arc::new(HashMap::new()),
        };
        doc.rebuild_derived();
        doc
    }

    /// The address of an entry's `Arc` (identity of the immutable entry value).
    fn entry_ptr(&self, key: &EntryKey) -> Option<usize> {
        fn ptr<T>(a: &Arc<T>) -> usize {
            Arc::as_ptr(a).cast::<()>() as usize
        }
        match key {
            EntryKey::Project => Some(ptr(&self.project)),
            EntryKey::Library => Some(ptr(&self.library)),
            EntryKey::Palette(id) => self.palettes.get(id).map(ptr),
            EntryKey::Bank(id) => self.banks.get(id).map(ptr),
            EntryKey::Drawing(id) => self.drawings.get(id).map(ptr),
            EntryKey::Scene(id) => self.scenes.get(id).map(ptr),
            EntryKey::Element(id) => self.elements.get(id).map(ptr),
        }
    }

    /// Records that the entry's current value passed the full object input path.
    fn mark_validated(&mut self, key: &EntryKey) {
        if let Some(p) = self.entry_ptr(key) {
            Arc::make_mut(&mut self.validated).insert(key.clone(), p);
        }
    }

    /// Carries the validation of `from`'s entry over to this snapshot's entry of the same key (stamping changes only
    /// `rev` values, which no object-local rule reads).
    pub(super) fn carry_validation(&mut self, from: &Document, key: &EntryKey) {
        if from.is_validated(key) {
            self.mark_validated(key);
        }
    }

    fn is_validated(&self, key: &EntryKey) -> bool {
        self.entry_ptr(key).is_some_and(|p| self.validated.get(key) == Some(&p))
    }

    /// The derived data from the whole document: the maps and the full object index (load, repair, and the reference
    /// the commit oracle compares with).
    fn rebuild_derived(&mut self) {
        self.rebuild_maps();
        self.index = Arc::new(index::Index::build(self));
    }

    /// The element → scene, bank → users and drawing → bank maps, from the whole document (they read one entry per scene,
    /// bank and element: cheap beside the object index).
    fn rebuild_maps(&mut self) {
        let mut element_scene = HashMap::new();
        let mut bank_users: HashMap<Id, Vec<Id>> = HashMap::new();
        for scene_id in self.project.scenes.ids() {
            if let Some(scene) = self.scenes.get(scene_id) {
                for el in self.tree_order(scene) {
                    element_scene.insert(el.clone(), scene_id.clone());
                    if let Some(bank) = self.elements.get(&el).and_then(|e| e.drawing_bank_id.clone()) {
                        bank_users.entry(bank).or_default().push(el.clone());
                    }
                }
                for el in scene.elements.ids() {
                    element_scene.entry(el.clone()).or_insert_with(|| scene_id.clone());
                }
            }
        }
        let mut drawing_bank = HashMap::new();
        for b in self.banks.values() {
            for d in b.drawings.ids() {
                drawing_bank.entry(d.clone()).or_insert_with(|| b.id.clone());
            }
        }
        self.element_scene = Arc::new(element_scene);
        self.bank_users = Arc::new(bank_users);
        self.drawing_bank = Arc::new(drawing_bank);
    }

    /// The derived data of this document, which differs from `prev` only in the revisions `stamps` (entry → key → rev):
    /// the maps are `prev`'s (the structure is the same) and the index `prev`'s with the revisions written in place.
    ///
    /// # Errors
    /// `internal` when the commit oracle finds a difference (test builds only).
    pub(super) fn restamp_derived_from(
        &mut self,
        prev: &Document,
        stamps: &BTreeMap<EntryKey, BTreeMap<String, u64>>,
    ) -> Result<(), ModelError> {
        self.element_scene = prev.element_scene.clone();
        self.bank_users = prev.bank_users.clone();
        self.drawing_bank = prev.drawing_bank.clone();
        self.index = Arc::new(prev.index.restamped(stamps));
        #[cfg(any(debug_assertions, feature = "commit-oracle"))]
        self.oracle()?;
        Ok(())
    }

    /// The derived data of this document, which differs from `prev` in the entries `changed` (created, replaced or
    /// deleted): the maps from the whole document, and the object index from `prev`'s, the shards of the changed entries
    /// rebuilt and every other shared (M6 C6.1p). An element moved to another scene or a drawing to another bank has a new
    /// parent in the index although its entry is unchanged: its shard is rebuilt too.
    ///
    /// **The commit oracle** (ruling F-21): in test builds (`debug_assertions`, or the `commit-oracle` feature) the full
    /// index is built as well and compared; a difference refuses the commit with `internal`, naming the first difference.
    ///
    /// # Errors
    /// `internal` when the oracle finds a difference (test builds only).
    pub(super) fn rebuild_derived_from(
        &mut self,
        prev: &Document,
        mut changed: std::collections::BTreeSet<EntryKey>,
    ) -> Result<(), ModelError> {
        self.rebuild_maps();
        // The maps a commit did not change stay shared with `prev` (a kept earlier document then holds none of its own).
        if self.element_scene == prev.element_scene {
            self.element_scene = prev.element_scene.clone();
        }
        if self.bank_users == prev.bank_users {
            self.bank_users = prev.bank_users.clone();
        }
        if self.drawing_bank == prev.drawing_bank {
            self.drawing_bank = prev.drawing_bank.clone();
        }
        for (el, s) in self.element_scene.iter() {
            if prev.element_scene.get(el) != Some(s) {
                changed.insert(EntryKey::Element(el.clone()));
            }
        }
        for el in prev.element_scene.keys().filter(|e| !self.element_scene.contains_key(*e)) {
            changed.insert(EntryKey::Element(el.clone()));
        }
        for (d, b) in self.drawing_bank.iter() {
            if prev.drawing_bank.get(d) != Some(b) {
                changed.insert(EntryKey::Drawing(d.clone()));
            }
        }
        for d in prev.drawing_bank.keys().filter(|d| !self.drawing_bank.contains_key(*d)) {
            changed.insert(EntryKey::Drawing(d.clone()));
        }
        self.index = Arc::new(prev.index.updated(self, &changed));
        #[cfg(any(debug_assertions, feature = "commit-oracle"))]
        self.oracle()?;
        Ok(())
    }

    /// **The commit oracle** (ruling F-21; design note §5; F-30 item 2): the whole-document derivation and check of this
    /// document, independent of the incremental one, compared with it: the element → scene, bank → users and drawing →
    /// bank maps derived anew by a walk of their own ([`Document::reference_maps`]), the object index built from a copy
    /// carrying those maps (so a wrong map cannot hide in the index's parents), and the full issue list from that copy
    /// with no entry taken as validated. A difference refuses the commit with `internal`, naming the first.
    #[cfg(any(debug_assertions, feature = "commit-oracle"))]
    fn oracle(&self) -> Result<(), ModelError> {
        let (element_scene, bank_users, drawing_bank) = self.reference_maps();
        let differs = |what: &str| -> ModelError {
            ModelError::with_details(
                codes::INTERNAL,
                format!("the incremental derivation differs from the full one: {what}"),
                json!({ "first": what }),
            )
        };
        if *self.element_scene != element_scene {
            return Err(differs("the element → scene map"));
        }
        if *self.bank_users != bank_users {
            return Err(differs("the bank → users map"));
        }
        if *self.drawing_bank != drawing_bank {
            return Err(differs("the drawing → bank map"));
        }
        let mut reference = self.clone();
        reference.element_scene = Arc::new(element_scene);
        reference.bank_users = Arc::new(bank_users);
        reference.drawing_bank = Arc::new(drawing_bank);
        reference.validated = Arc::new(HashMap::new());
        reference.index = Arc::new(index::Index::build(&reference));
        if let Some(d) = reference.index.difference(&self.index) {
            return Err(differs(&d));
        }
        let mine = self.issues();
        let full = reference.issues();
        if mine != full {
            let first = mine.iter().zip(&full).find(|(a, b)| a != b).map_or_else(
                || format!("{} issues against {}", mine.len(), full.len()),
                |(a, b)| format!("{a:?} against {b:?}"),
            );
            return Err(differs(&format!("the issue list: {first}")));
        }
        Ok(())
    }

    /// The three derived maps from the entries by a walk of their own (the oracle's reference, F-30 item 2): every
    /// scene's tree depth first and its element list, each element's bank in that order, each bank's drawings in bank
    /// order (the first bank listing a drawing owns it).
    #[cfg(any(debug_assertions, feature = "commit-oracle"))]
    fn reference_maps(&self) -> DerivedMaps {
        let mut element_scene: HashMap<Id, Id> = HashMap::new();
        let mut bank_users: HashMap<Id, Vec<Id>> = HashMap::new();
        for scene_id in self.project.scenes.ids() {
            let Some(scene) = self.scenes.get(scene_id) else { continue };
            let mut stack: Vec<(&TreeNode, usize)> = scene.tree.iter().rev().map(|n| (n, 0)).collect();
            while let Some((n, depth)) = stack.pop() {
                element_scene.insert(n.id.clone(), scene_id.clone());
                if let Some(bank) = self.elements.get(&n.id).and_then(|e| e.drawing_bank_id.as_ref()) {
                    bank_users.entry(bank.clone()).or_default().push(n.id.clone());
                }
                if depth < 1000 {
                    stack.extend(n.children.iter().rev().map(|c| (c, depth + 1)));
                }
            }
            for el in scene.elements.ids() {
                element_scene.entry(el.clone()).or_insert_with(|| scene_id.clone());
            }
        }
        let mut drawing_bank: HashMap<Id, Id> = HashMap::new();
        for (bank_id, bank) in &self.banks {
            for d in bank.drawings.ids() {
                drawing_bank.entry(d.clone()).or_insert_with(|| bank_id.clone());
            }
        }
        (element_scene, bank_users, drawing_bank)
    }

    /// `documentRev` of this snapshot (10 REV-01).
    #[must_use]
    pub fn document_rev(&self) -> u64 {
        self.document_rev
    }

    /// The project.
    #[must_use]
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// A palette by ID.
    #[must_use]
    pub fn palette(&self, id: &Id) -> Option<&Palette> {
        self.palettes.get(id).map(AsRef::as_ref)
    }

    /// A palette as the document shares it: an edit of the palette gives it a new allocation, so a reader that kept
    /// the one of an earlier revision still reads that revision's swatch order (the colour successor rule, M7 design
    /// note 1 §3).
    #[must_use]
    pub fn palette_shared(&self, id: &Id) -> Option<&Arc<Palette>> {
        self.palettes.get(id)
    }

    /// Palettes in project order.
    pub fn palettes(&self) -> impl Iterator<Item = &Palette> {
        self.project.palettes.ids().iter().filter_map(|id| self.palette(id))
    }

    /// A drawing bank by ID.
    #[must_use]
    pub fn bank(&self, id: &Id) -> Option<&DrawingBank> {
        self.banks.get(id).map(AsRef::as_ref)
    }

    /// Drawing banks in ID order.
    pub fn banks(&self) -> impl Iterator<Item = &DrawingBank> {
        self.banks.values().map(AsRef::as_ref)
    }

    /// A drawing by ID.
    #[must_use]
    pub fn drawing(&self, id: &Id) -> Option<&Drawing> {
        self.drawings.get(id).map(AsRef::as_ref)
    }

    /// A drawing by ID as the document shares it: an edit of the drawing, and every opening of a project, makes a new
    /// allocation, so a cache that holds a [`std::sync::Weak`] of it can tell its content from another's of the same
    /// revision.
    #[must_use]
    pub fn drawing_shared(&self, id: &Id) -> Option<&Arc<Drawing>> {
        self.drawings.get(id)
    }

    /// Drawings in ID order.
    pub fn drawings(&self) -> impl Iterator<Item = &Drawing> {
        self.drawings.values().map(AsRef::as_ref)
    }

    /// A scene by ID.
    #[must_use]
    pub fn scene(&self, id: &Id) -> Option<&Scene> {
        self.scenes.get(id).map(AsRef::as_ref)
    }

    /// Scenes in storyline order.
    pub fn scenes(&self) -> impl Iterator<Item = &Scene> {
        self.project.scenes.ids().iter().filter_map(|id| self.scene(id))
    }
    /// An element, shared (a typed edit reads it without copying, F-29).
    #[must_use]
    pub fn element_arc(&self, id: &Id) -> Option<Arc<Element>> {
        self.elements.get(id).cloned()
    }

    /// An element by ID.
    #[must_use]
    pub fn element(&self, id: &Id) -> Option<&Element> {
        self.elements.get(id).map(AsRef::as_ref)
    }

    /// An element as the document shares it: a change gives the element a new allocation and an untouched element
    /// keeps its own across revisions, so a cache of what is derived from one element can tell whether it changed
    /// (the scene views' sample cache, M6 C6.1).
    #[must_use]
    pub fn element_shared(&self, id: &Id) -> Option<&Arc<Element>> {
        self.elements.get(id)
    }

    /// A scene as the document shares it (see [`Document::element_shared`]).
    #[must_use]
    pub fn scene_shared(&self, id: &Id) -> Option<&Arc<Scene>> {
        self.scenes.get(id)
    }

    /// Elements in ID order.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.elements.values().map(AsRef::as_ref)
    }

    /// The scene an element belongs to.
    #[must_use]
    pub fn scene_of(&self, element: &Id) -> Option<&Id> {
        self.element_scene.get(element)
    }

    /// The elements using a bank (its clone group), in canonical order.
    #[must_use]
    pub fn bank_users(&self, bank: &Id) -> &[Id] {
        self.bank_users.get(bank).map_or(&[], Vec::as_slice)
    }

    /// The bank holding a drawing.
    #[must_use]
    pub fn bank_of(&self, drawing: &Id) -> Option<&Id> {
        self.drawing_bank.get(drawing)
    }

    /// Number of indexed objects.
    #[must_use]
    pub fn object_count(&self) -> usize {
        self.index.len()
    }

    /// The local library.
    #[must_use]
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Whether two snapshots share the same entry object (pointer equality; used to find changed entries).
    #[must_use]
    pub fn same_entry(&self, other: &Document, key: &EntryKey) -> bool {
        match key {
            EntryKey::Project => Arc::ptr_eq(&self.project, &other.project),
            EntryKey::Library => Arc::ptr_eq(&self.library, &other.library),
            EntryKey::Palette(id) => ptr_eq_opt(self.palettes.get(id), other.palettes.get(id)),
            EntryKey::Bank(id) => ptr_eq_opt(self.banks.get(id), other.banks.get(id)),
            EntryKey::Drawing(id) => ptr_eq_opt(self.drawings.get(id), other.drawings.get(id)),
            EntryKey::Scene(id) => ptr_eq_opt(self.scenes.get(id), other.scenes.get(id)),
            EntryKey::Element(id) => ptr_eq_opt(self.elements.get(id), other.elements.get(id)),
        }
    }

    /// Every entry key of the document, in a deterministic order (project, palettes, banks, drawings, scenes,
    /// elements, library).
    #[must_use]
    pub fn entry_keys(&self) -> Vec<EntryKey> {
        let mut keys = vec![EntryKey::Project];
        keys.extend(self.palettes.keys().cloned().map(EntryKey::Palette));
        keys.extend(self.banks.keys().cloned().map(EntryKey::Bank));
        keys.extend(self.drawings.keys().cloned().map(EntryKey::Drawing));
        keys.extend(self.scenes.keys().cloned().map(EntryKey::Scene));
        keys.extend(self.elements.keys().cloned().map(EntryKey::Element));
        keys.push(EntryKey::Library);
        keys
    }

    /// The JSON of an entry object exactly as stored in memory (split children as `{id, type}` stubs).
    ///
    /// # Errors
    /// `ref.notFound` for a missing entry; `internal` if serialisation fails.
    pub fn entry_raw_json(&self, key: &EntryKey) -> Result<serde_json::Value, ModelError> {
        self.entry_raw(key)
    }

    /// Applies a patch to one entry as a **staged commit** (10 §2.6, §5; C11-R5-01) and returns the next snapshot
    /// with the patch's inverse: [`Document::with_patched_entries`] for a single entry.
    ///
    /// # Errors
    /// As [`Document::with_patched_entries`].
    pub fn with_patched_entry(
        &self,
        key: &EntryKey,
        patch: &[crate::change::PatchOp],
    ) -> Result<(Document, Vec<crate::change::PatchOp>), Vec<ModelError>> {
        let (next, commits) = self.with_patched_entries(&[(key.clone(), patch.to_vec())])?;
        let undo = commits.into_iter().next().map(|c| c.undo).unwrap_or_default();
        Ok((next, undo))
    }

    /// Applies patches to several entries as **one staged commit** (10 §2.6, §5; C11-R5-01; atomic across entries).
    ///
    /// Each entry's patches are applied in order to a copy of the entry's JSON (`change::apply_with_inverse`, which
    /// checks every frame-bearing field an operation touched). Each staged entry then goes through the full input path
    /// again (`object::from_json`: depth limit, normalisation, schema, canonical form, object-local rules, including
    /// the exposure and scene limits) and its ID must be unchanged (ID-01). The staged entries replace the old ones
    /// in a copy-on-write clone, and the clone's complete `issues()` — every integrity rule and every 10 §5 limit —
    /// must have no error; it is checked once, on the final state, so a change spanning entries is validated as a
    /// whole. Only then is the staged snapshot returned; `self` is immutable and is never changed.
    ///
    /// For each entry the result carries the canonical **undo** and **redo** patches (C11-R6-01): the diff from the
    /// committed canonical entry back to the canonical pre-state, and from the pre-state to the committed entry, each
    /// verified to reproduce its target exactly (a whole-entry `replace` is the never-expected safety net).
    ///
    /// # Errors
    /// The first failing stage's errors: a patch's typed error (e.g. `doc.limitExceeded`, `arg.invalid`,
    /// `doc.patchTestFailed`, with `details.pointer`), an entry's input errors (`doc.schemaViolation`,
    /// `arg.invalid`, `doc.limitExceeded`; `details.objectId`), an attempt to change an entry's ID (`arg.invalid`,
    /// ID-01), or the integrity errors of the staged document (codes of 10 §9 with `details.objectId` and
    /// `details.pointer`).
    pub fn with_patched_entries(
        &self,
        changes: &[(EntryKey, Vec<crate::change::PatchOp>)],
    ) -> Result<(Document, Vec<EntryCommit>), Vec<ModelError>> {
        self.staged_commit(changes, true)
    }

    /// [`Document::with_patched_entries`] without deriving the redo patches: each [`EntryCommit::redo`] is empty.
    /// For callers that obtain the redo when they undo (the executor: replaying a step's verified undo returns the
    /// verified patch back, which becomes the step's redo; C1.1 ticket "use the redo returned by undo"). Saves one
    /// verified whole-entry diff per commit (≈ 0.45 s for a 100 000-stroke drawing).
    ///
    /// # Errors
    /// As [`Document::with_patched_entries`].
    pub fn with_patched_entries_undo_only(
        &self,
        changes: &[(EntryKey, Vec<crate::change::PatchOp>)],
    ) -> Result<(Document, Vec<EntryCommit>), Vec<ModelError>> {
        if let Some(fast) = self.appended_strokes(changes) {
            // Debug builds run the general path too and require the same document and commits, so every test that
            // appends strokes checks the fast path against it (C42B-R1-04).
            #[cfg(debug_assertions)]
            {
                let slow = self.staged_commit(changes, false);
                let same = match (&slow, &fast, changes.first().map(|c| &c.0)) {
                    (Ok((sd, sc)), Ok((fd, fc)), Some(EntryKey::Drawing(id))) => {
                        sd.drawing(id) == fd.drawing(id) && sc == fc
                    }
                    _ => false,
                };
                debug_assert!(same, "the append fast path differs from the general path: {slow:?} / {fast:?}");
            }
            return fast;
        }
        if let Some(fast) = self.keyed_element_ops(changes) {
            // As the append path (F-52), with the commit oracle's form (F-21; ruling F-58's differential test runs it in
            // release): test builds (`debug_assertions`, or the `commit-oracle` feature) run the general path too and
            // require the same elements and the same commits, byte for byte, or the same refusal; a difference refuses
            // the commit with `internal`, naming it. Every test that edits keys checks the fast path against it.
            #[cfg(any(debug_assertions, feature = "commit-oracle"))]
            {
                let slow = self.staged_commit(changes, false);
                let differs: Option<String> = match (&slow, &fast) {
                    (Ok((sd, sc)), Ok((fd, fc))) => changes
                        .iter()
                        .find_map(|(k, _)| match k {
                            EntryKey::Element(id) if sd.element(id) != fd.element(id) => {
                                let json = |d: &Document| d.entry_raw_json(k).unwrap_or_default();
                                let paths: Vec<String> = crate::change::diff_json(
                                    &json(sd),
                                    &json(fd),
                                    "",
                                    crate::types::ObjectType::Element,
                                )
                                .into_iter()
                                .map(|o| format!("{} {} {:?} -> {:?}", o.op, o.path, o.old_value, o.value))
                                .collect();
                                Some(format!("element {id}, general -> fast: {paths:?}"))
                            }
                            _ => None,
                        })
                        .or_else(|| (sc != fc).then(|| format!("commits: general {sc:?} / fast {fc:?}"))),
                    (Err(_), Err(_)) => None,
                    (s, f) => Some(format!("outcome: general {:?} / fast {:?}", s.as_ref().err(), f.as_ref().err())),
                };
                if let Some(d) = differs {
                    return Err(vec![ModelError::with_details(
                        codes::INTERNAL,
                        format!("the key fast path differs from the general path: {d}"),
                        json!({ "first": d }),
                    )]);
                }
            }
            #[cfg(any(debug_assertions, feature = "commit-oracle"))]
            if fast.is_ok() {
                KEY_FAST_COMMITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            return fast;
        }
        self.staged_commit(changes, false)
    }

    /// The fast path of the commonest edit (C42B-R1-04: a stroke committed to a 50,000-point drawing spent most of its
    /// time serialising, patching, re-parsing and diffing the whole drawing): one drawing entry whose patch only
    /// appends strokes to one layer (`add …/strokes/-`). The new strokes pass the full object input path on their own
    /// (`from_json`: depth, normalisation, schema, checks), the typed drawing is extended and checked as a whole
    /// (`Check`: unique ids, finite values), and the undo patch is the general path's for an append: one `remove` per
    /// new stroke, last first, carrying its canonical JSON. `None` when the patch has any other shape or anything
    /// would be refused: the general path then runs and reports exactly.
    fn appended_strokes(&self, changes: &[(EntryKey, Vec<crate::change::PatchOp>)]) -> Option<StagedCommit> {
        use crate::entities::drawing::{DrawingNode, Stroke};
        let [(key @ EntryKey::Drawing(id), ops)] = changes else { return None };
        let first = ops.first()?;
        // The container the patch appends to: the drawing's top-level nodes (`/nodes/-`: a new layer, the Brush and
        // Pencil tools' usual commit), or one layer's strokes (`/nodes/<i>[/children/<j>…]/strokes/-`).
        let (container, node_path) = if first.path == "/nodes/-" {
            ("/nodes".to_owned(), None)
        } else {
            let layer = first.path.strip_suffix("/strokes/-")?;
            let tokens: Vec<&str> = layer.strip_prefix('/')?.split('/').collect();
            if !tokens.len().is_multiple_of(2) {
                return None;
            }
            let mut path = Vec::new();
            for (k, pair) in tokens.chunks(2).enumerate() {
                let expected = if k == 0 { "nodes" } else { "children" };
                if pair[0] != expected || pair[1].is_empty() || !pair[1].bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                path.push(pair[1].parse::<usize>().ok()?);
            }
            (format!("{layer}/strokes"), Some(path))
        };
        // The whole entry's depth limit: an appended value sits under the drawing and its container's path.
        let above = container.split('/').count();
        let limit = crate::input::MAX_MODEL_DEPTH;
        let mut values = Vec::with_capacity(ops.len());
        for op in ops {
            if op.op != "add" || op.path != first.path || op.from.is_some() || op.range.is_some() {
                return None;
            }
            let value = op.value.as_ref().filter(|v| v.is_object())?;
            if above + crate::input::depth(value, limit) > limit {
                return None;
            }
            values.push(value);
        }
        let mut drawing: Drawing = (**self.drawings.get(id)?).clone();
        // Each appended object passes the full object input path on its own; its canonical JSON is the undo's old
        // value (what the general path's diff of the committed entry carries).
        let olds: Vec<serde_json::Value>;
        let at;
        match &node_path {
            None => {
                let nodes: Vec<DrawingNode> =
                    values.iter().map(|v| crate::object::from_json::<DrawingNode>(v).ok()).collect::<Option<_>>()?;
                olds = nodes.iter().map(|n| crate::object::to_json(n).ok()).collect::<Option<_>>()?;
                let list = drawing.nodes_mut();
                at = list.len();
                list.extend(nodes);
            }
            Some(path) => {
                let strokes: Vec<Stroke> =
                    values.iter().map(|v| crate::object::from_json::<Stroke>(v).ok()).collect::<Option<_>>()?;
                olds = strokes.iter().map(|n| crate::object::to_json(n).ok()).collect::<Option<_>>()?;
                let list = drawing.layer_strokes_mut(path)?;
                at = list.len();
                list.extend(strokes);
            }
        }
        let undo: Vec<crate::change::PatchOp> = olds
            .into_iter()
            .enumerate()
            .rev()
            .map(|(j, old)| crate::change::PatchOp {
                op: "remove",
                from: None,
                path: format!("{container}/{}", at + j),
                range: None,
                value: None,
                old_value: Some(old),
                elided: false,
            })
            .collect();
        let mut issues = Issues::new(crate::object::MAX_ERRORS);
        drawing.check("", &mut issues);
        if !issues.is_empty() {
            return None;
        }
        let mut next = self.clone();
        next.drawings.insert(id.clone(), Arc::new(drawing));
        next.mark_validated(key);
        if let Err(e) = next.rebuild_derived_from(self, std::iter::once(key.clone()).collect()) {
            return Some(Err(vec![e]));
        }
        if next.issues().iter().any(|i| i.severity == Severity::Error) {
            return None;
        }
        Some(Ok((next, vec![EntryCommit { key: key.clone(), undo, redo: Vec::new() }])))
    }

    /// The fast path of the animation commands' key edits (ruling F-29, design note 5 §3.1 step 1; F-52): element entries
    /// whose patches only add, remove or replace whole keys of a channel (`/channels/<name>/keys/<i>`) or add or remove a
    /// whole channel (`/channels/<name>`). The general path serialises, patches, re-parses and diffs every touched
    /// element whole (3 to 4 s for `anim.key.add` on 200 pegs of 75 to 100 keys); here each new key or channel passes the
    /// object input path on its own (`from_json`: depth, normalisation, schema, checks), the typed element is edited at
    /// the positions given and checked whole (`Check`: ordered unique frames, finite values, unique ids), and the undo
    /// is what the general path's verified diff gives for these shapes: per channel in the element's channel order, the
    /// diff of the committed channel against the channel as it was (`change::diff_json` under `/channels/<name>`), a
    /// channel created by the patch removed, one removed added back. `None` when the patch has any other shape or
    /// anything would be refused: the general path then runs and reports exactly. Debug builds run both and require the
    /// same documents and commits (`with_patched_entries_undo_only`).
    fn keyed_element_ops(&self, changes: &[(EntryKey, Vec<crate::change::PatchOp>)]) -> Option<StagedCommit> {
        use crate::entities::channel::{Channel, Key};
        if changes.is_empty() {
            return None;
        }
        let limit = crate::input::MAX_MODEL_DEPTH;
        let mut next = self.clone();
        let mut keys: BTreeSet<EntryKey> = BTreeSet::new();
        let mut commits = Vec::with_capacity(changes.len());
        for (key, ops) in changes {
            let EntryKey::Element(id) = key else { return None };
            if ops.is_empty() || !keys.insert(key.clone()) {
                return None;
            }
            let before: &Element = self.elements.get(id)?;
            let mut element: Element = before.clone();
            let channels = element.channels.as_mut()?;
            let mut touched: BTreeSet<String> = BTreeSet::new();
            for op in ops {
                if op.from.is_some() || op.range.is_some() {
                    return None;
                }
                let rest = op.path.strip_prefix("/channels/")?;
                let (escaped, tail) = match rest.split_once('/') {
                    Some((n, t)) => (n, Some(t)),
                    None => (rest, None),
                };
                let tokens = crate::pointer::parse(&format!("/{escaped}")).ok()?;
                let [name] = tokens.as_slice() else { return None };
                // Whole values only, within the entry's depth limit (an element, its channels map, the channel, its
                // keys list, the key: five levels above a key's own fields); a member of one key or point (a key
                // move's undo and redo replace its `frame`, ruling F-59 item 3) any value within that limit.
                let member = tail.is_some_and(|t| t.splitn(3, '/').count() == 3);
                if let Some(v) = &op.value
                    && ((!member && !v.is_object()) || 5 + crate::input::depth(v, limit) > limit)
                {
                    return None;
                }
                match (tail, op.op) {
                    // A whole channel added, or put in place of the one there (JSON Patch's `add` on a member that
                    // exists replaces it; a motion path's points are staged whole).
                    (None, "add" | "replace") => {
                        if op.op == "replace" && !channels.contains_key(name) {
                            return None;
                        }
                        let channel: Channel = crate::object::from_json(op.value.as_ref()?).ok()?;
                        channels.insert(name.clone(), channel);
                    }
                    (None, "remove") if channels.contains_key(name) => {
                        channels.remove(name);
                    }
                    // A whole key, or a whole motion point (the undo and redo of a motion path staged whole are its
                    // points' operations, ruling F-59 item 3), added, removed or replaced at its position.
                    (Some(t), _) if t.starts_with("keys/") => {
                        let list = channels.get_mut(name)?.keys.as_mut()?;
                        item_op::<Key>(list, t.strip_prefix("keys/")?, op)?;
                    }
                    (Some(t), _) => {
                        let list = channels.get_mut(name)?.points.as_mut()?;
                        item_op::<crate::entities::channel::MotionPoint>(list, t.strip_prefix("points/")?, op)?;
                    }
                    _ => return None,
                }
                touched.insert(name.clone());
            }
            // The canonical form the general path gives the whole element on input (`Canonicalize for Element`): a
            // spline channel's handles clamped to its key spacing, which an inserted or removed key changes.
            for name in &touched {
                if let Some(ch) = channels.get_mut(name)
                    && ch.curve_type == Some(crate::entities::channel::CurveType::Spline)
                    && let Some(list) = ch.keys.as_mut()
                {
                    crate::entities::channel::clamp_handles(list);
                }
            }
            // The element was valid and only these channels changed: their checks are the element's (`Check for
            // Element` checks each channel on its own: allowed for the kind, named by its key, its own invariants).
            let mut issues = Issues::new(crate::object::MAX_ERRORS);
            let allowed = element.element_type.allowed_channels();
            for name in &touched {
                if let Some(ch) = element.channels.as_ref().and_then(|m| m.get(name)) {
                    if !allowed.contains(&name.as_str()) || &ch.name != name {
                        return None;
                    }
                    ch.check(&format!("/channels/{}", crate::pointer::escape(name)), &mut issues);
                }
            }
            if !issues.is_empty() {
                return None;
            }
            // The undo, as the general path's verified diff of the committed entry against the entry as it was gives it
            // (its object diff walks the channels map in order, so the channels' operations come in that order).
            let was = before.channels.as_ref()?;
            let now = element.channels.as_ref()?;
            let mut undo: Vec<crate::change::PatchOp> = Vec::new();
            for (name, c) in now {
                if !touched.contains(name) {
                    continue;
                }
                let path = format!("/channels/{}", crate::pointer::escape(name));
                match was.get(name) {
                    // Only the keys changed: their diff built from the keys that differ (step 3a), as the object diff
                    // walks the channel and reaches its `keys` alone.
                    Some(b)
                        if shell_eq(b, c)
                            && let (Some(ka), Some(kb)) = (c.keys.as_deref(), b.keys.as_deref())
                            && let Some(ops) = keys_undo(&format!("{path}/keys"), ka, kb) =>
                    {
                        undo.extend(ops);
                    }
                    Some(b) => {
                        let committed = crate::object::to_json(c).ok()?;
                        let old = crate::object::to_json(b).ok()?;
                        undo.extend(crate::change::diff_json(
                            &committed,
                            &old,
                            &path,
                            crate::types::ObjectType::Element,
                        ));
                    }
                    None => undo.push(crate::change::PatchOp {
                        op: "remove",
                        from: None,
                        path,
                        range: None,
                        value: None,
                        old_value: Some(crate::object::to_json(c).ok()?),
                        elided: false,
                    }),
                }
            }
            for (name, b) in was {
                if touched.contains(name) && !now.contains_key(name) {
                    undo.push(crate::change::PatchOp {
                        op: "add",
                        from: None,
                        path: format!("/channels/{}", crate::pointer::escape(name)),
                        range: None,
                        value: Some(crate::object::to_json(b).ok()?),
                        old_value: None,
                        elided: false,
                    });
                }
            }
            next.elements.insert(id.clone(), Arc::new(element));
            next.mark_validated(key);
            commits.push(EntryCommit { key: key.clone(), undo, redo: Vec::new() });
        }
        if let Err(e) = next.rebuild_derived_from(self, keys) {
            return Some(Err(vec![e]));
        }
        if next.issues().iter().any(|i| i.severity == Severity::Error) {
            return None;
        }
        Some(Ok((next, commits)))
    }

    fn staged_commit(
        &self,
        changes: &[(EntryKey, Vec<crate::change::PatchOp>)],
        with_redo: bool,
    ) -> Result<(Document, Vec<EntryCommit>), Vec<ModelError>> {
        fn staged<T: crate::entities::ModelObject + Check>(
            v: &serde_json::Value,
            id: &Id,
        ) -> Result<T, Vec<ModelError>> {
            let parsed: T = crate::object::from_json(v).map_err(|errors| {
                errors
                    .into_iter()
                    .map(|e| {
                        let mut details = e.details().clone();
                        if let Some(m) = details.as_object_mut() {
                            m.insert("objectId".into(), json!(id.as_str()));
                        }
                        ModelError::with_details(e.code(), e.message().to_owned(), details)
                    })
                    .collect::<Vec<_>>()
            })?;
            if parsed.object_id() != id {
                return Err(vec![ModelError::with_details(
                    codes::ARG_INVALID,
                    format!("the id of `{id}` is immutable (10 ID-01)"),
                    json!({ "objectId": id.as_str(), "pointer": format!("/{}", T::TYPE.id_field()) }),
                )]);
            }
            Ok(parsed)
        }
        // Group the patches by entry, keeping their order.
        let mut order: Vec<EntryKey> = Vec::new();
        let mut grouped: BTreeMap<EntryKey, Vec<crate::change::PatchOp>> = BTreeMap::new();
        for (key, patch) in changes {
            if !grouped.contains_key(key) {
                order.push(key.clone());
            }
            grouped.entry(key.clone()).or_default().extend(patch.iter().cloned());
        }
        let mut next = self.clone();
        let mut befores: Vec<(EntryKey, Option<serde_json::Value>)> = Vec::with_capacity(order.len());
        for key in &order {
            let patch = grouped.get(key).map(Vec::as_slice).unwrap_or_default();
            let before = if self.has_entry(key) { Some(self.entry_raw_json(key).map_err(|e| vec![e])?) } else { None };
            let after = entry_after(before.as_ref(), patch, key)?;
            match (&after, key) {
                (None, EntryKey::Project | EntryKey::Library) => {
                    return Err(vec![ModelError::with_details(
                        codes::ARG_INVALID,
                        "the project and library entries cannot be removed",
                        json!({ "pointer": "" }),
                    )]);
                }
                (None, EntryKey::Palette(id)) => {
                    next.palettes.remove(id);
                }
                (None, EntryKey::Bank(id)) => {
                    next.banks.remove(id);
                }
                (None, EntryKey::Drawing(id)) => {
                    next.drawings.remove(id);
                }
                (None, EntryKey::Scene(id)) => {
                    next.scenes.remove(id);
                }
                (None, EntryKey::Element(id)) => {
                    next.elements.remove(id);
                }
                (Some(after), EntryKey::Project) => next.project = Arc::new(staged(after, &self.project.id)?),
                (Some(after), EntryKey::Library) => next.library = Arc::new(staged(after, &self.library.id)?),
                (Some(after), EntryKey::Palette(id)) => {
                    next.palettes.insert(id.clone(), Arc::new(staged(after, id)?));
                }
                (Some(after), EntryKey::Bank(id)) => {
                    next.banks.insert(id.clone(), Arc::new(staged(after, id)?));
                }
                (Some(after), EntryKey::Drawing(id)) => {
                    next.drawings.insert(id.clone(), Arc::new(staged(after, id)?));
                }
                (Some(after), EntryKey::Scene(id)) => {
                    next.scenes.insert(id.clone(), Arc::new(staged(after, id)?));
                }
                (Some(after), EntryKey::Element(id)) => {
                    next.elements.insert(id.clone(), Arc::new(staged(after, id)?));
                }
            }
            if after.is_some() {
                // The staged entry passed the full object input path.
                next.mark_validated(key);
            }
            befores.push((key.clone(), before));
        }
        next.rebuild_derived_from(self, order.iter().cloned().collect()).map_err(|e| vec![e])?;
        let errors: Vec<ModelError> =
            next.issues().into_iter().filter(|i| i.severity == Severity::Error).map(|i| i.to_error()).collect();
        if !errors.is_empty() {
            return Err(errors);
        }
        // Undo and redo describe the **committed** canonical entry (C11-R6-01). Revalidation canonicalises — exposure
        // runs merge, keys reorder, strings normalise — so the raw-JSON inverse of the staged value may name positions
        // that no longer exist or restore the wrong frames. Both are derived from canonical snapshots and verified.
        // An entry created by the commit is undone by removing it (`remove ""`) and one removed by the commit is
        // undone by adding it back (`add ""`), each carrying the canonical entry.
        let mut commits = Vec::with_capacity(befores.len());
        for (key, before) in befores {
            let committed =
                if next.has_entry(&key) { Some(next.entry_raw_json(&key).map_err(|e| vec![e])?) } else { None };
            let root = |op: &'static str, value: Option<serde_json::Value>, old: Option<serde_json::Value>| {
                vec![crate::change::PatchOp {
                    op,
                    from: None,
                    path: String::new(),
                    range: None,
                    value,
                    old_value: old,
                    elided: false,
                }]
            };
            let (undo, redo) = match (&before, &committed) {
                (Some(b), Some(c)) => {
                    let ty = b
                        .get("type")
                        .and_then(serde_json::Value::as_str)
                        .and_then(crate::types::ObjectType::parse)
                        .unwrap_or(crate::types::ObjectType::Project);
                    let undo = verified_diff(c, b, ty);
                    let redo = if with_redo { verified_diff(b, c, ty) } else { Vec::new() };
                    (undo, redo)
                }
                (None, Some(c)) => (
                    root("remove", None, Some(c.clone())),
                    if with_redo { root("add", Some(c.clone()), None) } else { Vec::new() },
                ),
                (Some(b), None) => (
                    root("add", Some(b.clone()), None),
                    if with_redo { root("remove", None, Some(b.clone())) } else { Vec::new() },
                ),
                (None, None) => (Vec::new(), Vec::new()),
            };
            commits.push(EntryCommit { key, undo, redo });
        }
        Ok((next, commits))
    }

    /// Whether the document holds an entry.
    #[must_use]
    pub fn has_entry(&self, key: &EntryKey) -> bool {
        match key {
            EntryKey::Project | EntryKey::Library => true,
            EntryKey::Palette(id) => self.palettes.contains_key(id),
            EntryKey::Bank(id) => self.banks.contains_key(id),
            EntryKey::Drawing(id) => self.drawings.contains_key(id),
            EntryKey::Scene(id) => self.scenes.contains_key(id),
            EntryKey::Element(id) => self.elements.contains_key(id),
        }
    }

    /// Where an object lives (by plain or compound ID string).
    #[must_use]
    pub fn locate(&self, id: &str) -> Option<&Location> {
        self.index.location_str(id)
    }

    /// What this document's own structure holds that `other` does not share, beside its index (M6 C6.1p round 1,
    /// ruling F-30 item 1): the entries of its entry collections (each version of a document has its own collection
    /// trees, of shared entries), and its validated-entry map unless shared.
    #[must_use]
    pub fn structure_owned_beside(&self, other: &Document) -> DocumentOwned {
        DocumentOwned {
            collection_entries: self.palettes.len()
                + self.banks.len()
                + self.drawings.len()
                + self.scenes.len()
                + self.elements.len(),
            validated_entries: if Arc::ptr_eq(&self.validated, &other.validated) { 0 } else { self.validated.len() },
        }
    }

    /// What this document's object index holds that `other`'s does not share (nothing when both are the same index):
    /// the memory bounds weigh it (M6 C6.1p round 1, ruling F-30 item 1).
    #[must_use]
    pub fn index_owned_beside(&self, other: &Document) -> IndexOwned {
        if Arc::ptr_eq(&self.index, &other.index) {
            return IndexOwned::default();
        }
        self.index.owned(&other.index)
    }

    /// The entries of the element → scene, bank → users and drawing → bank maps this document holds that `other` does
    /// not share (0 when a commit left them unchanged and so shared).
    #[must_use]
    pub fn derived_maps_not_shared_with(&self, other: &Document) -> usize {
        let mut n = 0;
        if !Arc::ptr_eq(&self.element_scene, &other.element_scene) {
            n += self.element_scene.len();
        }
        if !Arc::ptr_eq(&self.bank_users, &other.bank_users) {
            n += self.bank_users.values().map(|v| v.len() + 1).sum::<usize>();
        }
        if !Arc::ptr_eq(&self.drawing_bank, &other.drawing_bank) {
            n += self.drawing_bank.len();
        }
        n
    }

    /// The first difference between this document's object index and the full derivation from its entries (`None`:
    /// equal): the commit oracle's comparison, for tests of the documents the session keeps (M6 C6.1p, ruling F-25
    /// item 3).
    #[must_use]
    pub fn index_difference_from_full(&self) -> Option<String> {
        index::Index::build(self).difference(&self.index)
    }

    /// The objects whose `rev` is `rev` (the ones a commit at `rev` stamped), reading only the entries that hold one.
    pub fn locations_with_rev(&self, rev: u64) -> impl Iterator<Item = &Location> {
        self.index.with_rev(rev)
    }

    /// Every addressable object's location: entries in package order (project, palettes, banks, drawings, scenes,
    /// elements, library; each by ID), each entry's objects in document order (C1.2 queries, revision bookkeeping).
    pub fn locations(&self) -> impl Iterator<Item = &Location> {
        self.index.iter()
    }

    /// Element IDs of a scene in Timeline order (depth-first, parents before children).
    #[must_use]
    pub fn tree_order(&self, scene: &Scene) -> Vec<Id> {
        fn walk(nodes: &[TreeNode], out: &mut Vec<Id>, depth: usize) {
            if depth > 1000 {
                return;
            }
            for n in nodes {
                out.push(n.id.clone());
                walk(&n.children, out, depth + 1);
            }
        }
        let mut out = Vec::new();
        walk(&scene.tree, &mut out, 0);
        out
    }

    /// The scene length (10 §4.3, 04 §11.7): the last frame used by any element's exposures, bars or sound
    /// placements; minimum 1.
    #[must_use]
    pub fn scene_length(&self, scene: &Scene) -> u64 {
        let mut len = 1u64;
        for id in scene.elements.ids() {
            let Some(e) = self.element(id) else { continue };
            if let Some(runs) = &e.exposure {
                let mut end = 0u64;
                let mut last_exposed = 0u64;
                for (d, c) in runs {
                    end += u64::from(*c);
                    if d.is_some() {
                        last_exposed = end;
                    }
                }
                len = len.max(last_exposed);
            }
            if let (Some(s), Some(d)) = (e.start, e.duration) {
                len = len.max((u64::from(s) + u64::from(d)).saturating_sub(1));
            }
            for p in e.placements.iter().flatten() {
                len = len.max(u64::from(p.stop_frame));
            }
            for s in e.sequences.iter().flatten() {
                len = len.max(u64::from(s.stop_frame));
            }
        }
        len
    }

    /// Every issue of the document: object-local rules of each entry and the document-level integrity rules.
    #[must_use]
    pub fn issues(&self) -> Vec<Issue> {
        let mut out = self.assembly.as_ref().clone();
        self.object_issues(&mut out);
        self.integrity_issues(&mut out);
        out
    }

    fn object_issues(&self, out: &mut Vec<Issue>) {
        let mut push = |id: &Id, issues: Issues| {
            for e in issues.into_errors() {
                let pointer = e.details().get("pointer").and_then(|p| p.as_str()).unwrap_or("").to_owned();
                out.push(Issue::error(codes::ARG_INVALID, id, &pointer, e.message()));
            }
        };
        let check = |c: &dyn Fn(&mut Issues)| {
            let mut i = Issues::new(200);
            c(&mut i);
            i
        };
        // Entries that passed the full object input path have no object-local issue; skipping them gives the same
        // result as checking them (see `validated`).
        let skip = |key: EntryKey| self.is_validated(&key);
        if !skip(EntryKey::Project) {
            push(&self.project.id, check(&|i| self.project.check("", i)));
        }
        for p in self.palettes.values().filter(|p| !skip(EntryKey::Palette(p.id.clone()))) {
            push(&p.id, check(&|i| p.check("", i)));
        }
        for b in self.banks.values().filter(|b| !skip(EntryKey::Bank(b.id.clone()))) {
            push(&b.id, check(&|i| b.check("", i)));
        }
        for d in self.drawings.values().filter(|d| !skip(EntryKey::Drawing(d.id.clone()))) {
            push(&d.id, check(&|i| d.check("", i)));
        }
        for s in self.scenes.values().filter(|s| !skip(EntryKey::Scene(s.id.clone()))) {
            push(&s.id, check(&|i| s.check("", i)));
        }
        for e in self.elements.values().filter(|e| !skip(EntryKey::Element(e.id.clone()))) {
            push(&e.id, check(&|i| e.check("", i)));
        }
        if !skip(EntryKey::Library) {
            push(&self.library.id, check(&|i| self.library.check("", i)));
        }
    }

    #[allow(clippy::too_many_lines)]
    fn integrity_issues(&self, out: &mut Vec<Issue>) {
        let project_id = &self.project.id;
        // Entry membership: every listed child exists, every entry is listed exactly once.
        let membership =
            |listed: &[Id], present: &BTreeSet<&Id>, what: &str, pointer: &str, owner: &Id, out: &mut Vec<Issue>| {
                for (i, id) in listed.iter().enumerate() {
                    if !present.contains(id) {
                        out.push(Issue::error(
                            codes::REF_DANGLING,
                            owner,
                            &format!("{pointer}/{i}"),
                            format!("{what} `{id}` does not exist"),
                        ));
                    }
                }
            };
        let palette_ids: BTreeSet<&Id> = self.palettes.keys().collect();
        let bank_ids: BTreeSet<&Id> = self.banks.keys().collect();
        let scene_ids: BTreeSet<&Id> = self.scenes.keys().collect();
        membership(self.project.palettes.ids(), &palette_ids, "palette", "/palettes", project_id, out);
        membership(self.project.drawing_banks.ids(), &bank_ids, "drawing bank", "/drawingBanks", project_id, out);
        membership(self.project.scenes.ids(), &scene_ids, "scene", "/scenes", project_id, out);
        for (set, listed, what) in [
            (&palette_ids, self.project.palettes.ids(), "palette"),
            (&bank_ids, self.project.drawing_banks.ids(), "drawing bank"),
            (&scene_ids, self.project.scenes.ids(), "scene"),
        ] {
            for id in set.iter() {
                if !listed.contains(id) {
                    out.push(Issue::error(
                        codes::REF_DANGLING,
                        id,
                        "",
                        format!("{what} `{id}` is not listed by the project"),
                    ));
                }
            }
        }
        if self.project.library.id() != &self.library.id {
            out.push(Issue::error(
                codes::REF_DANGLING,
                project_id,
                "/library",
                "the project's library stub does not match the library",
            ));
        }
        // 10 §3, §4.17: the document's library is the project-local library.
        if self.library.kind != crate::entities::library::LibraryKind::Local {
            out.push(Issue::error(
                codes::ARG_INVALID,
                &self.library.id,
                "/kind",
                "the project's library has kind `local`",
            ));
        }
        // 03 §1.2: at least one visible palette.
        if !self.palettes().any(|p| !p.hidden) {
            out.push(Issue::error(
                codes::ARG_INVALID,
                project_id,
                "/palettes",
                "a project has at least one visible (not hidden) palette",
            ));
        }
        // REV-01/REV-02: an object's rev is the documentRev of a committed transaction, never newer than the document.
        for (key, rev) in self.index.revs_ahead(self.document_rev) {
            out.push(Issue {
                code: codes::ARG_INVALID,
                severity: Severity::Error,
                object_id: Some(key.clone()),
                pointer: "/rev".to_owned(),
                message: format!("rev {rev} is newer than documentRev {}", self.document_rev),
            });
        }
        // ID-01: unique across the project.
        for (id, count) in self.index.duplicates() {
            out.push(Issue::error(codes::ID_DUPLICATE, &id, "", format!("id `{id}` is used by {count} objects")));
        }
        // Names unique in their scope (10 §1.3).
        let mut names = HashMap::new();
        for p in self.palettes() {
            if let Some(prev) = names.insert(p.name.clone(), &p.id) {
                out.push(Issue::error(
                    codes::ARG_INVALID,
                    &p.id,
                    "/name",
                    format!("palette name `{}` is also used by `{prev}`", p.name),
                ));
            }
        }
        let mut scene_names = HashMap::new();
        for s in self.scenes() {
            if let Some(prev) = scene_names.insert(s.name.clone(), &s.id) {
                out.push(Issue::error(
                    codes::ARG_INVALID,
                    &s.id,
                    "/name",
                    format!("scene name `{}` is also used by `{prev}`", s.name),
                ));
            }
        }
        // Banks and drawings.
        let mut drawing_bank: HashMap<&Id, &Id> = HashMap::new();
        for b in self.banks.values() {
            let mut bank_names = HashMap::new();
            for (i, d) in b.drawings.ids().iter().enumerate() {
                match self.drawings.get(d) {
                    None => out.push(Issue::error(
                        codes::REF_DANGLING,
                        &b.id,
                        &format!("/drawings/{i}"),
                        format!("drawing `{d}` does not exist"),
                    )),
                    Some(dr) => {
                        if let Some(prev) = bank_names.insert(dr.name.clone(), &dr.id) {
                            out.push(Issue::error(
                                codes::ARG_INVALID,
                                d,
                                "/name",
                                format!("drawing name `{}` is also used by `{prev}` in the same bank", dr.name),
                            ));
                        }
                    }
                }
                if let Some(prev) = drawing_bank.insert(d, &b.id) {
                    out.push(Issue::error(
                        codes::ID_DUPLICATE,
                        d,
                        "",
                        format!("drawing `{d}` is listed by banks `{prev}` and `{}`", b.id),
                    ));
                }
            }
            if self.bank_users(&b.id).is_empty() {
                out.push(Issue::warning(codes::REF_DANGLING, &b.id, "", "drawing bank is used by no element"));
            }
        }
        for d in self.drawings.keys() {
            if !drawing_bank.contains_key(d) {
                out.push(Issue::error(codes::REF_DANGLING, d, "", "drawing belongs to no bank"));
            }
        }
        // Scenes and elements.
        let mut element_owner: HashMap<&Id, &Id> = HashMap::new();
        for s in self.scenes() {
            self.scene_integrity(s, &mut element_owner, out);
        }
        for e in self.elements.keys() {
            if !element_owner.contains_key(e) {
                out.push(Issue::error(codes::REF_DANGLING, e, "", "element belongs to no scene"));
            }
        }
        // Colour references resolve (warning: colour recovery handles them, 03 §11.2).
        let colours: BTreeSet<&Id> = self.palettes().flat_map(|p| p.swatches.iter().map(|s| &s.colour_id)).collect();
        for (i, pen) in self.project.pens.iter().enumerate() {
            if let Some(c) = &pen.colour_id
                && !colours.contains(c)
            {
                out.push(Issue::warning(
                    "colour.unresolved",
                    project_id,
                    &format!("/pens/{i}/colourId"),
                    format!("colour `{c}` is defined by no palette"),
                ));
            }
        }
        for d in self.drawings.values() {
            for (pointer, c) in render::drawing_colour_refs(d) {
                if !colours.contains(&c) {
                    out.push(Issue::warning(
                        "colour.unresolved",
                        &d.id,
                        &pointer,
                        format!("colour `{c}` is defined by no palette"),
                    ));
                }
            }
        }
    }

    fn scene_integrity<'a>(&'a self, s: &'a Scene, element_owner: &mut HashMap<&'a Id, &'a Id>, out: &mut Vec<Issue>) {
        let members: BTreeSet<&Id> = s.elements.ids().iter().collect();
        let mut element_names = HashMap::new();
        for (i, e) in s.elements.ids().iter().enumerate() {
            match self.elements.get(e) {
                None => out.push(Issue::error(
                    codes::REF_DANGLING,
                    &s.id,
                    &format!("/elements/{i}"),
                    format!("element `{e}` does not exist"),
                )),
                Some(el) => {
                    if let Some(prev) = element_names.insert(el.name.clone(), &el.id) {
                        out.push(Issue::error(
                            codes::ARG_INVALID,
                            e,
                            "/name",
                            format!("element name `{}` is also used by `{prev}` in the scene", el.name),
                        ));
                    }
                }
            }
            if let Some(prev) = element_owner.insert(e, &s.id) {
                out.push(Issue::error(
                    codes::ID_DUPLICATE,
                    e,
                    "",
                    format!("element `{e}` is listed by scenes `{prev}` and `{}`", s.id),
                ));
            }
        }
        // Tree: every element exactly once, no unknown IDs, children only below elements that can have them,
        // parameter elements directly below their effect (10 §4.3, §5; 06 §2.3).
        let mut seen = BTreeSet::new();
        self.tree_integrity(s, &s.tree, None, "/tree", &members, &mut seen, out);
        for e in &members {
            if !seen.contains(*e) {
                out.push(Issue::error(
                    codes::TREE_INVALID,
                    &s.id,
                    "/tree",
                    format!("element `{e}` is missing from the scene tree"),
                ));
            }
        }
        // Column order: exactly the cell-based elements.
        let cells: BTreeSet<&Id> = members
            .iter()
            .copied()
            .filter(|e| self.elements.get(*e).is_some_and(|el| el.element_type.is_cell_based()))
            .collect();
        let listed: BTreeSet<&Id> = s.column_order.iter().collect();
        if cells != listed || listed.len() != s.column_order.len() {
            out.push(Issue::error(
                codes::TREE_INVALID,
                &s.id,
                "/columnOrder",
                "columnOrder lists each cell-based element of the scene exactly once",
            ));
        }
        // Current camera.
        let cameras: Vec<&Id> = members
            .iter()
            .copied()
            .filter(|e| self.elements.get(*e).is_some_and(|el| el.element_type == ElementType::Camera))
            .collect();
        match &s.current_camera_id {
            Some(c) if !cameras.contains(&c) => out.push(Issue::error(
                codes::REF_DANGLING,
                &s.id,
                "/currentCameraId",
                "currentCameraId is not a camera of this scene",
            )),
            None if !cameras.is_empty() => out.push(Issue::error(
                codes::REF_DANGLING,
                &s.id,
                "/currentCameraId",
                "a scene with cameras has a current camera",
            )),
            _ => {}
        }
        // Palette styles: one entry per palette, each a style of that palette.
        let palettes: Vec<&Id> = self.project.palettes.ids().iter().collect();
        let keys: Vec<&Id> = s.palette_styles.keys().collect();
        if palettes.iter().collect::<BTreeSet<_>>() != keys.iter().collect::<BTreeSet<_>>() {
            out.push(Issue::error(
                codes::REF_DANGLING,
                &s.id,
                "/paletteStyles",
                "paletteStyles has exactly one entry per palette",
            ));
        }
        for (p, st) in &s.palette_styles {
            if let Some(pal) = self.palettes.get(p)
                && !pal.styles.iter().any(|x| &x.id == st)
            {
                out.push(Issue::error(
                    codes::REF_DANGLING,
                    &s.id,
                    &format!("/paletteStyles/{p}"),
                    format!("style `{st}` is not a style of palette `{p}`"),
                ));
            }
        }
        // Element references.
        let assets: HashMap<&Id, &crate::entities::asset::Asset> =
            self.project.assets.iter().map(|a| (&a.id, a)).collect();
        for e in members.iter().filter_map(|e| self.elements.get(*e)) {
            self.element_refs(s, e, &assets, &members, out);
        }
        if self.scene_length(s) > MAX_SCENE_LENGTH {
            out.push(Issue::error(
                codes::LIMIT_EXCEEDED,
                &s.id,
                "",
                format!("scene is longer than {MAX_SCENE_LENGTH} frames"),
            ));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tree_integrity(
        &self,
        s: &Scene,
        nodes: &[TreeNode],
        parent: Option<&Element>,
        pointer: &str,
        members: &BTreeSet<&Id>,
        seen: &mut BTreeSet<Id>,
        out: &mut Vec<Issue>,
    ) {
        for (i, n) in nodes.iter().enumerate() {
            let p = format!("{pointer}/{i}");
            if !members.contains(&n.id) {
                out.push(Issue::error(
                    codes::TREE_INVALID,
                    &s.id,
                    &format!("{p}/id"),
                    format!("tree entry `{}` is not an element of the scene", n.id),
                ));
                continue;
            }
            if !seen.insert(n.id.clone()) {
                out.push(Issue::error(
                    codes::TREE_INVALID,
                    &s.id,
                    &format!("{p}/id"),
                    format!("element `{}` appears more than once in the tree", n.id),
                ));
                continue;
            }
            let Some(el) = self.elements.get(&n.id) else { continue };
            if let Some(par) = parent
                && !par.element_type.can_have_children()
            {
                out.push(Issue::error(
                    codes::TREE_INVALID,
                    &s.id,
                    &p,
                    format!("a {} element cannot have children", par.element_type.as_str()),
                ));
            }
            if el.element_type == ElementType::EffectParameter {
                let ok = matches!(
                    (el.slot, parent.map(|p| p.element_type)),
                    (Some(ParamSlot::Mask), Some(ElementType::Clipping))
                        | (Some(ParamSlot::Sprites), Some(ElementType::ParticleNature | ElementType::ParticleImpact))
                        | (Some(ParamSlot::Bones | ParamSlot::Skin), Some(ElementType::Skeleton))
                );
                if !ok {
                    out.push(Issue::error(
                        codes::TREE_INVALID,
                        &s.id,
                        &p,
                        "a parameter element stays directly under its effect",
                    ));
                }
            }
            if let Some(why) =
                skeleton_structure(parent, el, &n.children, |id| self.elements.get(id).map(AsRef::as_ref))
            {
                out.push(Issue::error(codes::TREE_INVALID, &s.id, &p, why));
            }
            self.tree_integrity(s, &n.children, Some(el), &format!("{p}/children"), members, seen, out);
        }
    }

    fn element_refs(
        &self,
        s: &Scene,
        e: &Element,
        assets: &HashMap<&Id, &crate::entities::asset::Asset>,
        members: &BTreeSet<&Id>,
        out: &mut Vec<Issue>,
    ) {
        use crate::entities::asset::{AssetKind, AssetStorage};
        if let Some(bank_id) = &e.drawing_bank_id {
            match self.banks.get(bank_id) {
                None => out.push(Issue::error(
                    codes::REF_DANGLING,
                    &e.id,
                    "/drawingBankId",
                    format!("drawing bank `{bank_id}` does not exist"),
                )),
                Some(bank) => {
                    if e.element_type == ElementType::Image {
                        // 10 §4.10: a drawing of an image element contains exactly one bitmap node.
                        for d in bank.drawings.ids().iter().filter_map(|d| self.drawings.get(d)) {
                            let ok = matches!(d.nodes.as_slice(),
                                [n] if n.kind == crate::entities::drawing::NodeKind::Bitmap);
                            if !ok {
                                out.push(Issue::error(
                                    codes::ARG_INVALID,
                                    &d.id,
                                    "/nodes",
                                    "a drawing of an image element contains exactly one bitmap node",
                                ));
                            }
                        }
                    }
                    let drawings: BTreeSet<&Id> = bank.drawings.ids().iter().collect();
                    for (i, (d, _)) in e.exposure.iter().flatten().enumerate() {
                        if let Some(d) = d
                            && !drawings.contains(d)
                        {
                            out.push(Issue::error(
                                codes::EXPOSURE_INVALID,
                                &e.id,
                                &format!("/exposure/{i}/0"),
                                format!("drawing `{d}` is not in the element's bank"),
                            ));
                        }
                    }
                }
            }
        }
        for (i, p) in e.placements.iter().flatten().enumerate() {
            match assets.get(&p.asset_id) {
                Some(a) if matches!(a.kind, AssetKind::Sound | AssetKind::Movie) => {}
                Some(_) => out.push(Issue::error(
                    codes::REF_WRONG_TYPE,
                    &e.id,
                    &format!("/placements/{i}/assetId"),
                    "placements use sound or movie assets",
                )),
                None => out.push(Issue::error(
                    codes::REF_DANGLING,
                    &e.id,
                    &format!("/placements/{i}/assetId"),
                    format!("asset `{}` does not exist", p.asset_id),
                )),
            }
        }
        for (i, q) in e.sequences.iter().flatten().enumerate() {
            match assets.get(&q.asset_id) {
                Some(a) if a.storage == AssetStorage::Linked => {}
                Some(_) => out.push(Issue::error(
                    codes::REF_WRONG_TYPE,
                    &e.id,
                    &format!("/sequences/{i}/assetId"),
                    "media sequences use linked assets",
                )),
                None => out.push(Issue::error(
                    codes::REF_DANGLING,
                    &e.id,
                    &format!("/sequences/{i}/assetId"),
                    format!("asset `{}` does not exist", q.asset_id),
                )),
            }
        }
        for (i, m) in e.lip_sync_mappings.iter().flatten().enumerate() {
            let target = self.elements.get(&m.drawing_element_id).filter(|t| members.contains(&t.id));
            match target {
                None => out.push(Issue::error(
                    codes::REF_DANGLING,
                    &e.id,
                    &format!("/lipSyncMappings/{i}/drawingElementId"),
                    "the mapped element is not an element of this scene",
                )),
                Some(t) => {
                    let bank: BTreeSet<&Id> = t
                        .drawing_bank_id
                        .as_ref()
                        .and_then(|b| self.banks.get(b))
                        .map(|b| b.drawings.ids().iter().collect())
                        .unwrap_or_default();
                    for shape in [
                        crate::entities::drawing::MouthShape::A,
                        crate::entities::drawing::MouthShape::B,
                        crate::entities::drawing::MouthShape::C,
                        crate::entities::drawing::MouthShape::D,
                        crate::entities::drawing::MouthShape::E,
                        crate::entities::drawing::MouthShape::F,
                        crate::entities::drawing::MouthShape::G,
                        crate::entities::drawing::MouthShape::X,
                    ] {
                        if let Some(d) = m.mapping.get(shape)
                            && !bank.contains(d)
                        {
                            out.push(Issue::error(
                                codes::REF_DANGLING,
                                &e.id,
                                &format!("/lipSyncMappings/{i}/mapping/{shape:?}"),
                                format!("drawing `{d}` is not a drawing of the mapped element"),
                            ));
                        }
                    }
                }
            }
        }
        let _ = s;
    }
}

fn ptr_eq_opt<T>(a: Option<&Arc<T>>, b: Option<&Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// 05 §13.1's structure, an invariant of the document (ruling F-118 item 1): a bone's parent is a bone or its
/// skeleton's bone group; only bones sit in a bone group or under a bone; a skin group holds drawing and image elements
/// only (05 line 919); a skeleton holds exactly its bone group and its skin group. `None` when node `el` (under
/// `parent`, with `children`) keeps it.
fn skeleton_structure<'e>(
    parent: Option<&Element>,
    el: &Element,
    children: &[TreeNode],
    element: impl Fn(&Id) -> Option<&'e Element>,
) -> Option<String> {
    let slot = |e: &Element| if e.element_type == ElementType::EffectParameter { e.slot } else { None };
    let parent_type = parent.map(|p| (p.element_type, slot(p)));
    let bone_place =
        matches!(parent_type, Some((ElementType::Bone, _) | (ElementType::EffectParameter, Some(ParamSlot::Bones))));
    if el.element_type == ElementType::Bone && !bone_place {
        return Some(format!("bone `{}` sits under its skeleton's bone group or under another bone (05 §13.1)", el.id));
    }
    if bone_place && el.element_type != ElementType::Bone {
        return Some(format!(
            "only bones sit in a bone group or under a bone (05 §13.1); `{}` is a {} element",
            el.id,
            el.element_type.as_str()
        ));
    }
    if matches!(parent_type, Some((ElementType::EffectParameter, Some(ParamSlot::Skin))))
        && !matches!(el.element_type, ElementType::Drawing | ElementType::Image)
    {
        return Some(format!(
            "a skin group holds drawing and image elements only (05 line 919); `{}` is a {} element",
            el.id,
            el.element_type.as_str()
        ));
    }
    if el.element_type == ElementType::Skeleton {
        let slots: Vec<Option<ParamSlot>> = children.iter().map(|c| element(&c.id).and_then(&slot)).collect();
        let count = |s: ParamSlot| slots.iter().filter(|x| **x == Some(s)).count();
        if count(ParamSlot::Bones) != 1 || count(ParamSlot::Skin) != 1 || slots.len() != 2 {
            return Some(format!("skeleton `{}` holds exactly its bone group and its skin group (05 §13.1)", el.id));
        }
    }
    None
}
