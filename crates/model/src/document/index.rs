//! The ID index of a snapshot: where every addressable object lives.
//!
//! **Shared between revisions (M6 C6.1p, design note `reviews/M6-design-commit-path.md` §3).** The index is one shard
//! per package entry (its objects' locations, in document order) and global lookups split into a fixed number of hash
//! shards (key → the entries claiming it; plain local ID → the entries' local keys). A commit rebuilds the shards of the
//! entries it touched and copies only the hash shards their keys fall in; every other shard is shared with the
//! previous revision through `Arc`. The answers are exactly the full build's ([`Index::build`], kept as the reference
//! the commit oracle compares with): the same winner for a key claimed twice (the last in the build's order: entry
//! kind, then ID, then document order inside the entry), the same local candidates in the same order, the same
//! duplicate counts and the same objects ahead of the document's revision. No answer is taken from a hash map's
//! iteration order (ruling F-25 item 1): the hash shards are only looked up; iteration is over the entries in
//! [`EntryKey`] order and each entry's objects in document order.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::Document;
use crate::entities::drawing::DrawingNode;
use crate::entities::library::LibraryNode;
use crate::id::Id;
use crate::types::ObjectType;

/// The package entry an object lives in (10 §6.3).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EntryKey {
    /// `project.json`.
    Project,
    /// `palettes/<id>.json`.
    Palette(Id),
    /// `banks/<id>/bank.json`.
    Bank(Id),
    /// `banks/<bankId>/<id>.json`.
    Drawing(Id),
    /// `scenes/<id>/scene.json`.
    Scene(Id),
    /// `scenes/<sceneId>/elements/<id>.json`.
    Element(Id),
    /// `library/library.json`.
    Library,
}

/// Where an object lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// Its type.
    pub ty: ObjectType,
    /// The entry holding it.
    pub entry: EntryKey,
    /// The index key of the containing object: the bank of a drawing, the scene of an element, the node of a stroke
    /// (`<drawingId>/<nodeId>`), the channel of a key, …; `None` for the project.
    pub parent: Option<String>,
    /// The key of the object in the index (`<containerId>/<localId>` for container-local IDs, 10 ID-03).
    pub key: String,
    /// The plain (local) ID.
    pub id: Id,
    /// The object's `rev` (10 REV-02), for `expectRev` checks (REV-05).
    pub rev: u64,
}

/// A fixed hash of `key` (FNV-1a, no per-process seed): the same in every process.
fn hash(key: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The width of each level of a [`Radix`].
const FAN: usize = 256;

/// A map from strings in 256 × 256 leaves on two levels, each level behind `Arc`: a change copies one top-level
/// table of 256 pointers per middle node it touches and the leaves it changes, nothing else; the rest is shared with
/// every other version. Only looked up, never iterated for an answer (F-25 item 1).
#[derive(Debug, Clone)]
struct Radix<V> {
    top: Vec<Arc<Middle<V>>>,
}

/// A middle node of a [`Radix`]: 256 leaves.
type Middle<V> = Vec<Arc<HashMap<String, V>>>;

/// What an index holds that another does not share, as counts (M6 C6.1p round 1, ruling F-30 item 1: the memory bounds
/// count what a kept document holds alone, E-73 and E-77). The executor weighs them (`crates/executor/src/session.rs`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IndexOwned {
    /// The entries of its entry tree: each version's tree is its own (a clone of the one it was updated from).
    pub tree_entries: usize,
    /// Its radix tables of 256 pointers: the two top tables (each version's own) and the middle tables not shared.
    pub tables: usize,
    /// The keys of its radix leaves that are not shared.
    pub leaf_keys: usize,
    /// The entries of its cross-claim map (each version's own).
    pub cross_entries: usize,
    /// The objects of its entry shards that are not shared (a shard replaced for its entry, or for a changed derived
    /// parent only).
    pub shard_objects: usize,
}

impl<V: Clone + PartialEq> Radix<V> {
    fn new() -> Self {
        let middle: Arc<Middle<V>> = Arc::new((0..FAN).map(|_| Arc::new(HashMap::new())).collect());
        Self { top: (0..FAN).map(|_| middle.clone()).collect() }
    }

    fn slot(key: &str) -> (usize, usize) {
        let h = hash(key);
        (((h >> 8) % FAN as u64) as usize, (h % FAN as u64) as usize)
    }

    fn get(&self, key: &str) -> Option<&V> {
        let (t, l) = Self::slot(key);
        self.top[t][l].get(key)
    }

    /// The leaf holding `key`, copied first if another version shares it.
    fn leaf_mut(&mut self, key: &str) -> &mut HashMap<String, V> {
        let (t, l) = Self::slot(key);
        Arc::make_mut(&mut Arc::make_mut(&mut self.top[t])[l])
    }

    /// `(tables, leaf keys)` this radix holds that `other` does not share: its own top table, and the middle tables
    /// and leaves at positions where `other` holds another.
    fn owned(&self, other: &Self) -> (usize, usize) {
        let mut tables = 1;
        let mut keys = 0;
        for (a, b) in self.top.iter().zip(&other.top) {
            if Arc::ptr_eq(a, b) {
                continue;
            }
            tables += 1;
            keys += a.iter().zip(b.iter()).filter(|(x, y)| !Arc::ptr_eq(x, y)).map(|(x, _)| x.len()).sum::<usize>();
        }
        (tables, keys)
    }

    /// The first key whose value differs from `other`'s (oracle).
    fn difference(&self, other: &Self) -> Option<String> {
        for (a, b) in self.top.iter().zip(&other.top) {
            if Arc::ptr_eq(a, b) {
                continue;
            }
            for (x, y) in a.iter().zip(b.iter()) {
                if Arc::ptr_eq(x, y) || x == y {
                    continue;
                }
                let k = x
                    .iter()
                    .find(|(k, v)| y.get(*k) != Some(*v))
                    .map(|(k, _)| k.clone())
                    .or_else(|| y.keys().find(|k| !x.contains_key(*k)).cloned());
                return Some(k.unwrap_or_default());
            }
        }
        None
    }
}

/// An entry's `(plain local ID, key)` pairs grouped by the ID, each group in document order.
fn group_locals(v: &[(String, String)]) -> HashMap<&str, Vec<&str>> {
    let mut m: HashMap<&str, Vec<&str>> = HashMap::new();
    for (p, k) in v {
        m.entry(p.as_str()).or_default().push(k.as_str());
    }
    m
}

/// The container of a container-local key `<container>/<local>` (IDs hold no `/`), `None` for a plain key.
fn container_of(key: &str) -> Option<&str> {
    key.split_once('/').map(|(c, _)| c)
}

/// One entry's objects, as the full build inserts them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct EntryIndex {
    /// Every insertion, in document order (a key inserted twice appears twice).
    seq: Vec<Location>,
    /// Key → position in `seq` of its last insertion (the one that wins inside the entry).
    last: HashMap<String, usize>,
    /// The plain IDs of the overwrites inside the entry (a key inserted again), in order.
    inner_dups: Vec<Id>,
    /// `(plain local ID, key)` of the container-local objects whose first insertion in the entry was local, in order.
    locals: Vec<(String, String)>,
    /// The entry's distinct plain keys (its objects that are not container-local).
    plain: Vec<String>,
    /// The number of its distinct container-local keys.
    local_count: usize,
    /// The highest `rev` inserted (the entry has objects ahead of a document revision below it).
    max_rev: u64,
}

impl EntryIndex {
    fn insert(&mut self, loc: Location, local: bool) {
        self.max_rev = self.max_rev.max(loc.rev);
        let pos = self.seq.len();
        match self.last.insert(loc.key.clone(), pos) {
            Some(_) => self.inner_dups.push(loc.id.clone()),
            None => {
                if container_of(&loc.key).is_some() {
                    self.local_count += 1;
                } else {
                    self.plain.push(loc.key.clone());
                }
                if local {
                    self.locals.push((loc.id.as_str().to_owned(), loc.key.clone()));
                }
            }
        }
        self.seq.push(loc);
    }

    fn get(&self, key: &str) -> Option<&Location> {
        self.last.get(key).and_then(|p| self.seq.get(*p))
    }
}

/// The global summary of a plain local ID: how many `(entry, key)` first local insertions carry it, and those pairs
/// while there are at most two (in entry order, then document order); past two only the count (a lookup that needs
/// the list then reads the entries).
#[derive(Debug, Clone, Default, PartialEq)]
struct Plain {
    count: usize,
    pairs: Vec<(EntryKey, String)>,
}

/// While a plain local ID has at most this many pairs, they are kept in its summary.
const PAIRS_KEPT: usize = 2;

/// The index.
#[derive(Debug, Clone)]
pub(super) struct Index {
    entries: BTreeMap<EntryKey, Arc<EntryIndex>>,
    /// Plain key → the entries claiming it, ascending (the last wins, as in the full build). A container-local key
    /// is found through its container's claim: it lives in the container's entry.
    claims: Radix<Vec<EntryKey>>,
    /// Plain local ID → its summary.
    locals: Radix<Plain>,
    /// Plain keys claimed by more than one entry, with how many.
    cross: BTreeMap<String, usize>,
    /// Distinct plain keys.
    plain_count: usize,
    /// The entries' container-local keys, summed (a key two entries hold counts twice; see [`Index::len`]).
    local_total: usize,
}

impl Default for Index {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            claims: Radix::new(),
            locals: Radix::new(),
            cross: BTreeMap::new(),
            plain_count: 0,
            local_total: 0,
        }
    }
}

/// Every entry key of `doc`, in [`EntryKey`] order.
fn entry_keys(doc: &Document) -> Vec<EntryKey> {
    let mut out = vec![EntryKey::Project];
    out.extend(doc.palettes.keys().map(|k| EntryKey::Palette(k.clone())));
    out.extend(doc.banks.keys().map(|k| EntryKey::Bank(k.clone())));
    out.extend(doc.drawings.keys().map(|k| EntryKey::Drawing(k.clone())));
    out.extend(doc.scenes.keys().map(|k| EntryKey::Scene(k.clone())));
    out.extend(doc.elements.keys().map(|k| EntryKey::Element(k.clone())));
    out.push(EntryKey::Library);
    out
}

impl Index {
    /// The full build (the reference): every entry's shard from `doc`.
    pub(super) fn build(doc: &Document) -> Index {
        let mut idx = Index::default();
        for key in entry_keys(doc) {
            if let Some(e) = entry_index(doc, &key) {
                idx.insert_entry(key, Arc::new(e));
            }
        }
        idx
    }

    /// The index of `doc`, which differs from the document this index describes in the entries `changed` (created,
    /// replaced or deleted) only: their shards are rebuilt, the others shared.
    pub(super) fn updated(&self, doc: &Document, changed: &BTreeSet<EntryKey>) -> Index {
        let mut idx = self.clone();
        // An entry replaced (present before and after) updates the global lookups for the keys it gained or lost only;
        // an entry created or deleted inserts or removes all of its keys.
        let mut replaced: Vec<(EntryKey, Arc<EntryIndex>)> = Vec::new();
        let mut created: Vec<(EntryKey, Arc<EntryIndex>)> = Vec::new();
        for key in changed {
            match (idx.entries.contains_key(key), entry_index(doc, key)) {
                (true, Some(e)) => replaced.push((key.clone(), Arc::new(e))),
                (true, None) => idx.remove_entry(key),
                (false, Some(e)) => created.push((key.clone(), Arc::new(e))),
                (false, None) => {}
            }
        }
        for (key, e) in replaced {
            idx.replace_entry(key, e);
        }
        for (key, e) in created {
            idx.insert_entry(key, e);
        }
        idx
    }

    /// The index with the revisions `stamps` (entry → key → rev) written into the locations they name: a commit's
    /// stamping changes `rev` values only, so the global lookups and every other shard stay shared (design note §3
    /// item 2).
    pub(super) fn restamped(&self, stamps: &BTreeMap<EntryKey, BTreeMap<String, u64>>) -> Index {
        let mut idx = self.clone();
        for (entry, revs) in stamps {
            let Some(shard) = idx.entries.get_mut(entry) else { continue };
            let e = Arc::make_mut(shard);
            for l in &mut e.seq {
                if let Some(r) = revs.get(&l.key) {
                    l.rev = *r;
                }
            }
            e.max_rev = e.seq.iter().map(|l| l.rev).max().unwrap_or(0);
        }
        idx
    }

    /// Replaces entry `key`'s shard with `e`, updating the global lookups for the difference only.
    fn replace_entry(&mut self, key: EntryKey, e: Arc<EntryIndex>) {
        let Some(old) = self.entries.get(&key).cloned() else {
            self.insert_entry(key, e);
            return;
        };
        let (was, now): (BTreeSet<&String>, BTreeSet<&String>) = (old.plain.iter().collect(), e.plain.iter().collect());
        for k in was.difference(&now) {
            self.drop_claim(k, &key);
        }
        for k in now.difference(&was) {
            self.add_claim(k, &key);
        }
        self.local_total = self.local_total - old.local_count + e.local_count;
        // The local IDs whose keys in this entry changed: their pairs leave and come back in the new order.
        let (og, ng) = (group_locals(&old.locals), group_locals(&e.locals));
        let mut touched: BTreeSet<String> = BTreeSet::new();
        for (p, ks) in &og {
            if ng.get(p) != Some(ks) {
                touched.insert((*p).to_owned());
            }
        }
        for p in ng.keys() {
            if !og.contains_key(p) {
                touched.insert((*p).to_owned());
            }
        }
        // The old shard leaves the map while its pairs leave (a refill reads the other entries only), the new one comes
        // in before its pairs do.
        self.entries.remove(&key);
        let mut refill: BTreeSet<String> = BTreeSet::new();
        for p in &touched {
            let n = og.get(p.as_str()).map_or(0, Vec::len);
            if n > 0 {
                self.drop_locals(p, &key, n, &mut refill);
            }
        }
        self.refill(refill);
        self.entries.insert(key.clone(), e.clone());
        for p in &touched {
            for k in ng.get(p.as_str()).into_iter().flatten() {
                self.add_local(p, &key, k);
            }
        }
    }

    fn add_claim(&mut self, k: &str, key: &EntryKey) {
        let leaf = self.claims.leaf_mut(k);
        let list = leaf.entry(k.to_owned()).or_default();
        if list.is_empty() {
            self.plain_count += 1;
        }
        let at = list.partition_point(|x| x < key);
        if list.get(at) != Some(key) {
            list.insert(at, key.clone());
        }
        if list.len() > 1 {
            self.cross.insert(k.to_owned(), list.len());
        }
    }

    fn drop_claim(&mut self, k: &str, key: &EntryKey) {
        let leaf = self.claims.leaf_mut(k);
        if let Some(list) = leaf.get_mut(k) {
            list.retain(|x| x != key);
            match list.len() {
                0 => {
                    leaf.remove(k);
                    self.plain_count -= 1;
                    self.cross.remove(k);
                }
                1 => {
                    self.cross.remove(k);
                }
                n => {
                    self.cross.insert(k.to_owned(), n);
                }
            }
        }
    }

    fn add_local(&mut self, plain: &str, key: &EntryKey, k: &str) {
        let leaf = self.locals.leaf_mut(plain);
        let summary = leaf.entry(plain.to_owned()).or_default();
        summary.count += 1;
        if summary.count <= PAIRS_KEPT {
            // After every pair of an earlier entry, keeping this entry's pairs in their order.
            let at = summary.pairs.partition_point(|(x, _)| x <= key);
            summary.pairs.insert(at, (key.clone(), k.to_owned()));
        } else {
            summary.pairs.clear();
        }
    }

    /// Takes `n` pairs of entry `key` out of `plain`'s summary; a summary back within the kept pairs after holding
    /// only a count goes to `refill`.
    fn drop_locals(&mut self, plain: &str, key: &EntryKey, n: usize, refill: &mut BTreeSet<String>) {
        let leaf = self.locals.leaf_mut(plain);
        if let Some(summary) = leaf.get_mut(plain) {
            summary.count -= n;
            if summary.count == 0 {
                leaf.remove(plain);
            } else if summary.count <= PAIRS_KEPT {
                if summary.pairs.is_empty() {
                    refill.insert(plain.to_owned());
                } else {
                    summary.pairs.retain(|(x, _)| x != key);
                }
            }
        }
    }

    /// The pairs of summaries back within the kept pairs, read again from the entries.
    fn refill(&mut self, refill: BTreeSet<String>) {
        for plain in refill {
            let pairs: Vec<(EntryKey, String)> = self
                .entries
                .iter()
                .flat_map(|(ek, en)| {
                    en.locals.iter().filter(|(p, _)| *p == plain).map(move |(_, k)| (ek.clone(), k.clone()))
                })
                .collect();
            if let Some(summary) = self.locals.leaf_mut(&plain).get_mut(&plain) {
                summary.pairs = pairs;
            }
        }
    }

    fn insert_entry(&mut self, key: EntryKey, e: Arc<EntryIndex>) {
        for k in &e.plain {
            self.add_claim(k, &key);
        }
        self.local_total += e.local_count;
        for (plain, k) in &e.locals {
            self.add_local(plain, &key, k);
        }
        self.entries.insert(key, e);
    }

    fn remove_entry(&mut self, key: &EntryKey) {
        let Some(e) = self.entries.remove(key) else { return };
        for k in &e.plain {
            self.drop_claim(k, key);
        }
        self.local_total -= e.local_count;
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for (plain, _) in &e.locals {
            *counts.entry(plain.as_str()).or_insert(0) += 1;
        }
        let mut refill: BTreeSet<String> = BTreeSet::new();
        for (plain, n) in counts {
            self.drop_locals(plain, key, n, &mut refill);
        }
        self.refill(refill);
    }

    /// The entries that may hold `key`: a plain key's claimants, a container-local key's container's.
    fn holders(&self, key: &str) -> Option<&Vec<EntryKey>> {
        self.claims.get(container_of(key).unwrap_or(key))
    }

    /// The entry whose location of `key` wins: the last holder that has it.
    fn winning_entry(&self, key: &str) -> Option<&EntryKey> {
        let holders = self.holders(key)?;
        if container_of(key).is_none() {
            return holders.last();
        }
        holders.iter().rev().find(|e| self.entries.get(*e).is_some_and(|x| x.last.contains_key(key)))
    }

    /// The winning location of `key` (the last claimant's last insertion).
    fn winner(&self, key: &str) -> Option<&Location> {
        let entry = self.winning_entry(key)?;
        self.entries.get(entry)?.get(key)
    }

    /// Looks up a plain or compound ID. A plain ID that only exists as a container-local ID resolves when it is
    /// unique among local IDs.
    pub(super) fn location_str(&self, key: &str) -> Option<&Location> {
        if let Some(l) = self.winner(key) {
            return Some(l);
        }
        match self.local_candidates(key).as_slice() {
            [only] => self.winner(only),
            _ => None,
        }
    }

    /// Keys of container-local objects whose local ID is `plain` (more than one = ambiguous), in the order the full
    /// build first meets them: a key counts once, for the first entry holding it, when that entry first inserted it as
    /// a local object.
    pub(super) fn local_candidates(&self, plain: &str) -> Vec<String> {
        let Some(summary) = self.locals.get(plain) else { return Vec::new() };
        let all: Vec<(EntryKey, String)>;
        let pairs: &[(EntryKey, String)] = if summary.count <= PAIRS_KEPT {
            &summary.pairs
        } else {
            all = self
                .entries
                .iter()
                .flat_map(|(ek, en)| {
                    en.locals.iter().filter(|(p, _)| p == plain).map(move |(_, k)| (ek.clone(), k.clone()))
                })
                .collect();
            &all
        };
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for (entry, key) in pairs {
            let first = self
                .holders(key)
                .and_then(|h| h.iter().find(|e| self.entries.get(*e).is_some_and(|x| x.last.contains_key(key))));
            if first == Some(entry) && seen.insert(key.as_str()) {
                out.push(key.clone());
            }
        }
        out
    }

    /// Container-local keys held by more than one entry (their container is claimed by several), with how many.
    fn cross_locals(&self) -> Vec<(String, Id, usize)> {
        let mut counts: BTreeMap<String, (Id, usize)> = BTreeMap::new();
        for container in self.cross.keys() {
            let prefix = format!("{container}/");
            for ek in self.claims.get(container).into_iter().flatten() {
                let Some(en) = self.entries.get(ek) else { continue };
                for (k, pos) in en.last.iter().filter(|(k, _)| k.starts_with(&prefix)) {
                    let id = en.seq[*pos].id.clone();
                    counts.entry(k.clone()).or_insert((id, 0)).1 += 1;
                }
            }
        }
        counts.into_iter().filter(|(_, (_, n))| *n > 1).map(|(k, (id, n))| (k, id, n)).collect()
    }

    /// IDs used by more than one object, with how many (an object inserted again counts once more).
    pub(super) fn duplicates(&self) -> Vec<(Id, usize)> {
        let mut out: BTreeMap<Id, usize> = BTreeMap::new();
        for e in self.entries.values() {
            for id in &e.inner_dups {
                *out.entry(id.clone()).or_insert(1) += 1;
            }
        }
        for (k, n) in &self.cross {
            if let Some(l) = self.winner(k) {
                *out.entry(l.id.clone()).or_insert(1) += n - 1;
            }
        }
        for (_, id, n) in self.cross_locals() {
            *out.entry(id).or_insert(1) += n - 1;
        }
        out.into_iter().collect()
    }

    /// Objects whose `rev` is newer than `document_rev` (impossible by REV-01/REV-02), in the build's order.
    pub(super) fn revs_ahead(&self, document_rev: u64) -> Vec<(String, u64)> {
        let mut out = Vec::new();
        for e in self.entries.values().filter(|e| e.max_rev > document_rev) {
            out.extend(e.seq.iter().filter(|l| l.rev > document_rev).map(|l| (l.key.clone(), l.rev)));
        }
        out
    }

    /// What this index holds that `other` does not share ([`IndexOwned`]). The shards are compared in one ordered walk of
    /// both entry trees (pointer equality), linear in the entries.
    pub(super) fn owned(&self, other: &Index) -> IndexOwned {
        let (claim_tables, claim_keys) = self.claims.owned(&other.claims);
        let (local_tables, local_keys) = self.locals.owned(&other.locals);
        let mut shard_objects = 0;
        let mut theirs = other.entries.iter().peekable();
        for (k, e) in &self.entries {
            while theirs.peek().is_some_and(|(o, _)| *o < k) {
                theirs.next();
            }
            let shared = theirs.peek().is_some_and(|(o, f)| *o == k && Arc::ptr_eq(e, f));
            if !shared {
                shard_objects += e.seq.len();
            }
        }
        IndexOwned {
            tree_entries: self.entries.len(),
            tables: claim_tables + local_tables,
            leaf_keys: claim_keys + local_keys,
            cross_entries: self.cross.len(),
            shard_objects,
        }
    }

    /// Distinct keys.
    pub(super) fn len(&self) -> usize {
        let doubled: usize =
            if self.cross.is_empty() { 0 } else { self.cross_locals().iter().map(|(_, _, n)| n - 1).sum() };
        self.plain_count + self.local_total - doubled
    }

    /// Every object once (its winning location), entries in [`EntryKey`] order, each in document order.
    pub(super) fn iter(&self) -> impl Iterator<Item = &Location> {
        self.locations_of(self.entries.iter())
    }

    /// The objects stamped with revision `rev` (their `rev` equals it), once each, in [`Index::iter`]'s order: only the
    /// entries holding an object at `rev` or above are read.
    pub(super) fn with_rev(&self, rev: u64) -> impl Iterator<Item = &Location> {
        self.locations_of(self.entries.iter().filter(move |(_, e)| e.max_rev >= rev)).filter(move |l| l.rev == rev)
    }

    /// The objects whose `rev` is newer than `rev` (their winning locations, once each, in [`Index::iter`]'s order): only
    /// the entries holding such an object are read.
    pub(super) fn newer_than(&self, rev: u64) -> impl Iterator<Item = &Location> {
        self.locations_of(self.entries.iter().filter(move |(_, e)| e.max_rev > rev)).filter(move |l| l.rev > rev)
    }

    fn locations_of<'a>(
        &'a self,
        entries: impl Iterator<Item = (&'a EntryKey, &'a Arc<EntryIndex>)> + 'a,
    ) -> impl Iterator<Item = &'a Location> + 'a {
        // Without a key claimed by two entries, every object's own entry is its winning one.
        let single = self.cross.is_empty();
        entries
            .flat_map(move |(entry, e)| {
                e.seq.iter().enumerate().filter(move |(pos, l)| {
                    e.last.get(&l.key) == Some(pos) && (single || self.winning_entry(&l.key) == Some(entry))
                })
            })
            .map(|(_, l)| l)
    }

    /// The first difference between this index and `other` (`None`: equal), for the commit oracle.
    pub(super) fn difference(&self, other: &Index) -> Option<String> {
        if (self.plain_count, self.local_total) != (other.plain_count, other.local_total) {
            return Some(format!(
                "object counts {}+{} against {}+{}",
                self.plain_count, self.local_total, other.plain_count, other.local_total
            ));
        }
        let keys: BTreeSet<&EntryKey> = self.entries.keys().chain(other.entries.keys()).collect();
        for k in keys {
            match (self.entries.get(k), other.entries.get(k)) {
                (Some(a), Some(b)) if Arc::ptr_eq(a, b) || a == b => {}
                (Some(a), Some(b)) => {
                    let at = a.seq.iter().zip(&b.seq).find(|(x, y)| x != y).map(|(x, _)| x.key.clone());
                    return Some(format!("entry {k:?}: object `{}`", at.unwrap_or_else(|| "(count)".into())));
                }
                _ => return Some(format!("entry {k:?} present on one side only")),
            }
        }
        if let Some(k) = self.claims.difference(&other.claims) {
            return Some(format!("claims of `{k}`"));
        }
        if let Some(k) = self.locals.difference(&other.locals) {
            return Some(format!("local candidates of `{k}`"));
        }
        if self.cross != other.cross {
            return Some("the keys claimed by several entries".to_owned());
        }
        None
    }
}

/// The shard of entry `key` from `doc` (`None` when the document has no such entry).
fn entry_index(doc: &Document, key: &EntryKey) -> Option<EntryIndex> {
    let mut b = Builder { index: EntryIndex::default() };
    match key {
        EntryKey::Project => {
            let p = &doc.project;
            b.add(ObjectType::Project, &p.id, key, None, p.rev);
            b.add(ObjectType::Transition, &p.start_transition.id, key, Some(&p.id), p.start_transition.rev);
            for pen in &p.pens {
                b.add(ObjectType::Pen, &pen.id, key, Some(&p.id), pen.rev);
            }
            for a in &p.assets {
                b.add(ObjectType::Asset, &a.id, key, Some(&p.id), a.rev);
            }
        }
        EntryKey::Palette(id) => {
            let pal = doc.palettes.get(id)?;
            b.add(ObjectType::Palette, &pal.id, key, Some(&doc.project.id), pal.rev);
            for s in &pal.styles {
                b.add(ObjectType::PaletteStyle, &s.id, key, Some(&pal.id), s.rev);
            }
            for s in &pal.swatches {
                b.add(ObjectType::Swatch, &s.colour_id, key, Some(&pal.id), s.rev);
            }
        }
        EntryKey::Bank(id) => {
            let bank = doc.banks.get(id)?;
            b.add(ObjectType::DrawingBank, &bank.id, key, Some(&doc.project.id), bank.rev);
        }
        EntryKey::Drawing(id) => {
            let d = doc.drawings.get(id)?;
            b.add(ObjectType::Drawing, &d.id, key, doc.drawing_bank.get(&d.id), d.rev);
            b.nodes(&d.id, d.id.as_str(), &d.nodes, key);
        }
        EntryKey::Scene(id) => {
            let s = doc.scenes.get(id)?;
            b.add(ObjectType::Scene, &s.id, key, Some(&doc.project.id), s.rev);
            b.add(ObjectType::Transition, &s.out_transition.id, key, Some(&s.id), s.out_transition.rev);
        }
        EntryKey::Element(id) => {
            let el = doc.elements.get(id)?;
            b.add(ObjectType::Element, &el.id, key, doc.element_scene.get(&el.id), el.rev);
            for ch in el.channels.iter().flat_map(|m| m.values()) {
                b.add(ObjectType::Channel, &ch.id, key, Some(&el.id), ch.rev);
                for k in ch.keys.iter().flatten() {
                    b.add_local(ObjectType::Key, &ch.id, &k.id, key, ch.id.as_str().to_owned(), k.rev);
                }
                for mp in ch.points.iter().flatten() {
                    b.add_local(ObjectType::MotionPoint, &ch.id, &mp.id, key, ch.id.as_str().to_owned(), mp.rev);
                }
            }
            for x in el.blocks.iter().flatten() {
                b.add(ObjectType::ParticleBlock, &x.id, key, Some(&el.id), x.rev);
            }
            for x in el.placements.iter().flatten() {
                b.add(ObjectType::SoundPlacement, &x.id, key, Some(&el.id), x.rev);
            }
            for x in el.sequences.iter().flatten() {
                b.add(ObjectType::MediaSequence, &x.id, key, Some(&el.id), x.rev);
            }
        }
        EntryKey::Library => {
            let lib = &doc.library;
            b.add(ObjectType::Library, &lib.id, key, Some(&doc.project.id), lib.rev);
            b.library(&lib.id, &lib.children);
        }
    }
    Some(b.index)
}

struct Builder {
    index: EntryIndex,
}

impl Builder {
    fn add(&mut self, ty: ObjectType, id: &Id, entry: &EntryKey, parent: Option<&Id>, rev: u64) {
        let key = id.as_str().to_owned();
        let loc = Location {
            ty,
            entry: entry.clone(),
            parent: parent.map(|p| p.as_str().to_owned()),
            key,
            id: id.clone(),
            rev,
        };
        self.index.insert(loc, false);
    }

    fn add_local(&mut self, ty: ObjectType, container: &Id, id: &Id, entry: &EntryKey, parent: String, rev: u64) {
        let key = format!("{container}/{id}");
        let loc = Location { ty, entry: entry.clone(), parent: Some(parent), key, id: id.clone(), rev };
        self.index.insert(loc, true);
    }

    fn nodes(&mut self, drawing: &Id, parent: &str, nodes: &[DrawingNode], entry: &EntryKey) {
        for n in nodes {
            let key = format!("{drawing}/{}", n.id);
            self.add_local(ObjectType::DrawingNode, drawing, &n.id, entry, parent.to_owned(), n.rev);
            for s in n.strokes.iter().flatten() {
                self.add_local(ObjectType::Stroke, drawing, &s.id, entry, key.clone(), s.rev);
            }
            if let Some(children) = &n.children {
                self.nodes(drawing, &key, children, entry);
            }
        }
    }

    fn library(&mut self, parent: &Id, children: &[LibraryNode]) {
        for c in children {
            match c {
                LibraryNode::Folder(f) => {
                    self.add(ObjectType::LibraryFolder, &f.id, &EntryKey::Library, Some(parent), f.rev);
                    self.library(&f.id, &f.children);
                }
                LibraryNode::Item(i) => {
                    self.add(ObjectType::LibraryItem, &i.id, &EntryKey::Library, Some(parent), i.rev);
                }
            }
        }
    }
}

#[cfg(test)]
mod measurements {
    use super::*;

    /// Ruling F-30 item 1: the per-commit cost of a version's own entry tree (each version of the index clones the
    /// tree of the one it was updated from), at 20,000 and 200,000 entries. Release, ignored:
    /// `cargo test --release -p tt-model --lib index_tree_clone -- --ignored --nocapture`. Prints one line
    /// `MEASURE {...}` per size: the mean and the 95th percentile of 200 clones, in milliseconds.
    #[test]
    #[ignore = "release measurement"]
    fn index_tree_clone() {
        let mut ids = crate::id::IdGenerator::seeded(5, 1_770_000_000_000);
        for n in [20_000usize, 200_000] {
            let mut idx = Index::default();
            for _ in 0..n {
                let id = ids.next(crate::types::ObjectType::Element).expect("an element ID");
                idx.insert_entry(EntryKey::Element(id), Arc::new(EntryIndex::default()));
            }
            // The other copies each version makes (counted by the same ruling): a document's entry collection tree
            // (`BTreeMap<Id, Arc<_>>`) and its validated-entry map (`HashMap<EntryKey, usize>`), at the same size.
            let collection: BTreeMap<Id, Arc<()>> = idx
                .entries
                .keys()
                .filter_map(|k| if let EntryKey::Element(id) = k { Some((id.clone(), Arc::new(()))) } else { None })
                .collect();
            let validated: HashMap<EntryKey, usize> = idx.entries.keys().cloned().zip(0..).collect();
            let time = |f: &dyn Fn()| {
                let mut times: Vec<f64> = (0..200)
                    .map(|_| {
                        let t = std::time::Instant::now();
                        f();
                        t.elapsed().as_secs_f64() * 1000.0
                    })
                    .collect();
                times.sort_by(f64::total_cmp);
                (times.iter().sum::<f64>() / times.len() as f64, times[times.len() * 95 / 100])
            };
            for (what, (mean, p95)) in [
                ("indexTreeClone", time(&|| drop(idx.clone()))),
                ("collectionTreeClone", time(&|| drop(collection.clone()))),
                ("validatedMapClone", time(&|| drop(validated.clone()))),
            ] {
                let line = format!(
                    "MEASURE {{\"what\": \"{what}\", \"entries\": {n}, \"meanMs\": {mean:.3}, \"p95Ms\": {p95:.3}}}
"
                );
                std::io::Write::write_all(&mut std::io::stdout(), line.as_bytes()).expect("stdout");
            }
        }
    }
}
