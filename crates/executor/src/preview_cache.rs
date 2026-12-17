//! The effect preview's rendered frames (06 §5.2; design note reviews/M7-design-particles.md §10; ruling G-31 condition
//! 10): finished pictures by scene, size and frame, the least recently used first out.
//!
//! **A commit drops a scene's pictures unless its whole change is of a kind no renderer reads** ([`Reach::of`]). A
//! frame that was being rendered when such a commit came is not kept: its [`Ticket`] went with the pictures. Tickets are
//! taken and commits judged on the document thread, so there is no moment between the two.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use tt_model::Id;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::element::ElementType;

use crate::commands::fx_preview::Size;

/// Most pictures kept, whatever the budget: a small camera's are smaller than what is known of each.
pub(crate) const MAX_PICTURES: usize = 10_000;

/// Which picture.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Key {
    pub scene: Id,
    pub size: Size,
    pub frame: u32,
}

/// A finished frame: straight RGBA rows, as a render's file holds them.
#[derive(Debug, Clone)]
pub(crate) struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<Vec<u8>>,
}

#[derive(Debug, Clone)]
struct Kept {
    picture: Picture,
    used: u64,
}

/// The right to keep one frame, until a change reaches its scene.
#[derive(Debug, Clone)]
pub(crate) struct Ticket {
    number: u64,
    lost: Arc<AtomicBool>,
}

impl Ticket {
    /// Whether a change reached the scene: the frame would be out of date, so its renderer stops.
    pub(crate) fn lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }
}

/// A frame being rendered.
#[derive(Debug)]
struct Making {
    scene: Id,
    lost: Arc<AtomicBool>,
}

impl Drop for Making {
    fn drop(&mut self) {
        self.lost.store(true, Ordering::Release);
    }
}

/// The pictures of the open project.
#[derive(Debug, Default)]
pub(crate) struct Previews {
    /// The opening of the project they belong to ([`crate::session::OpenProject::generation`]).
    generation: u64,
    pictures: BTreeMap<Key, Kept>,
    making: BTreeMap<u64, Making>,
    bytes: u64,
    tick: u64,
    /// A test holds the renderer between a frame's start and its pixels.
    #[cfg(feature = "test-hooks")]
    pub held: bool,
}

/// The pictures, shared by the session's invocations and the job that makes them.
pub(crate) type SharedPreviews = Arc<Mutex<Previews>>;

/// Locks them (a poisoned lock still holds usable pictures).
pub(crate) fn lock(p: &SharedPreviews) -> std::sync::MutexGuard<'_, Previews> {
    p.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Previews {
    /// Belongs to the open project from now on (`0`: none is open) and forgets another's pictures. **Only the document
    /// thread calls it**, after every call and where a job found its project open (ruling G-56 item 6): the copy of the
    /// session a query reads off that thread may be of a project that is closed since.
    pub(crate) fn follow(&mut self, generation: u64) -> &mut Self {
        if self.generation != generation {
            self.pictures.clear();
            self.making.clear();
            self.bytes = 0;
            self.generation = generation;
        }
        self
    }

    /// The pictures if they are of the opening `generation`.
    pub(crate) fn of(&mut self, generation: u64) -> Option<&mut Self> {
        (self.generation == generation).then_some(self)
    }

    /// The same pictures for a session that only simulates: what it does to them stays with it.
    pub(crate) fn copy(&self) -> Self {
        Self {
            generation: self.generation,
            pictures: self.pictures.clone(),
            bytes: self.bytes,
            tick: self.tick,
            ..Self::default()
        }
    }

    /// A frame of a scene is about to be rendered from the document as it is.
    pub(crate) fn begin(&mut self, scene: &Id) -> Ticket {
        self.tick += 1;
        let lost = Arc::new(AtomicBool::new(false));
        self.making.insert(self.tick, Making { scene: scene.clone(), lost: Arc::clone(&lost) });
        Ticket { number: self.tick, lost }
    }

    /// A frame that will not be finished.
    pub(crate) fn give_up(&mut self, t: &Ticket) {
        self.making.remove(&t.number);
    }

    /// Keeps a finished frame, and gives the ones that had to go for it; `None` when the scene changed since its ticket
    /// was taken.
    pub(crate) fn keep(&mut self, t: &Ticket, key: Key, picture: Picture, budget: u64) -> Option<Vec<Key>> {
        self.making.remove(&t.number)?;
        self.tick += 1;
        self.bytes += size_of(&picture);
        if let Some(old) = self.pictures.insert(key, Kept { picture, used: self.tick }) {
            self.bytes = self.bytes.saturating_sub(size_of(&old.picture));
        }
        Some(self.fit(budget))
    }

    /// Drops the pictures used least recently until they fit; which.
    pub(crate) fn fit(&mut self, budget: u64) -> Vec<Key> {
        let mut gone = Vec::new();
        while self.bytes > budget || self.pictures.len() > MAX_PICTURES {
            let Some(key) = self.pictures.iter().min_by_key(|(_, k)| k.used).map(|(key, _)| key.clone()) else { break };
            self.drop_one(&key);
            gone.push(key);
        }
        gone
    }

    fn drop_one(&mut self, key: &Key) {
        if let Some(old) = self.pictures.remove(key) {
            self.bytes = self.bytes.saturating_sub(size_of(&old.picture));
        }
    }

    /// A kept picture, used now.
    pub(crate) fn get(&mut self, key: &Key) -> Option<Picture> {
        self.tick += 1;
        let kept = self.pictures.get_mut(key)?;
        kept.used = self.tick;
        Some(kept.picture.clone())
    }

    /// The frames kept of a scene, by size and frame.
    pub(crate) fn frames(&self, scene: &Id) -> Vec<(Size, u32)> {
        self.pictures.keys().filter(|k| k.scene == *scene).map(|k| (k.size, k.frame)).collect()
    }

    /// The bytes held.
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Drops every picture; the bytes they held. A frame being rendered is still kept.
    pub(crate) fn clear(&mut self) -> u64 {
        self.pictures.clear();
        std::mem::take(&mut self.bytes)
    }

    /// Whether a frame is being rendered.
    #[cfg(feature = "test-hooks")]
    pub(crate) fn begun(&self) -> bool {
        !self.making.is_empty()
    }

    /// Whether a commit has to be judged.
    pub(crate) fn watching(&self) -> bool {
        !(self.pictures.is_empty() && self.making.is_empty())
    }

    /// Drops what a change reaches; the scenes that lost a picture.
    pub(crate) fn changed(&mut self, reach: &Reach) -> BTreeSet<Id> {
        self.making.retain(|_, m| !reach.holds(&m.scene));
        let gone: Vec<Key> = self.pictures.keys().filter(|k| reach.holds(&k.scene)).cloned().collect();
        gone.iter().for_each(|k| self.drop_one(k));
        gone.into_iter().map(|k| k.scene).collect()
    }
}

fn size_of(p: &Picture) -> u64 {
    p.pixels.len() as u64
}

/// The scenes whose pictures a change can reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Every scene: a drawing, a colour and the project's settings are every scene's.
    All,
    /// These.
    Scenes(BTreeSet<Id>),
}

impl Reach {
    fn holds(&self, scene: &Id) -> bool {
        match self {
            Self::All => true,
            Self::Scenes(s) => s.contains(scene),
        }
    }

    /// What the step from `before` to `after` can reach. Only a change named here reaches nothing: the members no
    /// renderer reads ([`unseen`]), and a sound's own entry. A kind of change that is not known reaches everything it
    /// could.
    pub(crate) fn of(before: &Document, after: &Document) -> Self {
        let keys: BTreeSet<EntryKey> = before.entry_keys().into_iter().chain(after.entry_keys()).collect();
        let mut scenes = BTreeSet::new();
        for key in keys.iter().filter(|k| !before.same_entry(after, k)) {
            match key {
                EntryKey::Element(id) => {
                    let sound = |d: &Document| d.element(id).is_some_and(|e| *e.element_type() == ElementType::Sound);
                    if (sound(before) && sound(after)) || same_seen(before, after, key) {
                        continue;
                    }
                    scenes.extend([before, after].into_iter().filter_map(|d| d.scene_of(id)).cloned());
                }
                EntryKey::Scene(id) => {
                    if !same_seen(before, after, key) {
                        scenes.insert(id.clone());
                    }
                }
                EntryKey::Project | EntryKey::Palette(_) => {
                    if !same_seen(before, after, key) {
                        return Self::All;
                    }
                }
                // A drawing is shown by every scene whose elements share its bank.
                EntryKey::Bank(_) | EntryKey::Drawing(_) | EntryKey::Library => return Self::All,
            }
        }
        Self::Scenes(scenes)
    }
}

/// Whether an entry reads the same without what no renderer reads.
fn same_seen(before: &Document, after: &Document, key: &EntryKey) -> bool {
    match (before.entry_json(key), after.entry_json(key)) {
        (Ok(mut b), Ok(mut a)) => {
            unseen(key, &mut b);
            unseen(key, &mut a);
            a == b
        }
        // Made or deleted.
        _ => false,
    }
}

/// Takes out of an entry what no renderer reads: names and notes, locks, how the Timeline shows a row, the project's own
/// facts, and the order of a palette's swatches (a colour is found by its id).
fn unseen(key: &EntryKey, entry: &mut Value) {
    let names: &[&str] = match key {
        EntryKey::Element(_) => &[
            "name",
            "note",
            "cellNotes",
            "locked",
            "collapsed",
            "markerColour",
            "backgroundColour",
            "columnWidth",
            "modifiedAt",
            "meta",
        ],
        EntryKey::Project => &["name", "createdAt", "modifiedAt", "meta"],
        EntryKey::Palette(_) => &["name", "meta"],
        EntryKey::Scene(_) => &["modifiedAt", "meta"],
        _ => &[],
    };
    if let Some(o) = entry.as_object_mut() {
        names.iter().for_each(|n| drop(o.remove(*n)));
    }
    if matches!(key, EntryKey::Palette(_)) {
        for list in ["styles", "swatches"] {
            let Some(items) = entry.get_mut(list).and_then(Value::as_array_mut) else { continue };
            for item in items.iter_mut().filter_map(Value::as_object_mut) {
                item.remove("name");
            }
            if list == "swatches" {
                items.sort_by(|a, b| swatch(a).cmp(swatch(b)));
            }
        }
    }
    revisions(entry);
}

/// A swatch's own id.
fn swatch(v: &Value) -> &str {
    v.get("colourId").and_then(Value::as_str).unwrap_or_default()
}

/// Takes every object's revision out: it counts the changes of its members, seen or not.
fn revisions(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.remove("rev");
            o.values_mut().for_each(revisions);
        }
        Value::Array(a) => a.iter_mut().for_each(revisions),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u64) -> Id {
        use tt_model::id::IdGenerator;
        IdGenerator::seeded(n, 1).next(tt_model::ObjectType::Scene).unwrap()
    }

    fn key(scene: &Id, frame: u32) -> Key {
        Key { scene: scene.clone(), size: Size::Quarter, frame }
    }

    fn picture(bytes: usize) -> Picture {
        Picture { width: 1, height: 1, pixels: Arc::new(vec![0; bytes]) }
    }

    /// The pictures keep to their budget, the least recently used first out, and the bytes are those held.
    #[test]
    fn the_least_recently_used_goes_first() {
        let (mut p, s) = (Previews::default(), id(1));
        for frame in 1..=4 {
            let t = p.begin(&s);
            assert!(p.keep(&t, key(&s, frame), picture(100), 400).is_some());
        }
        assert!(p.get(&key(&s, 1)).is_some());
        let t = p.begin(&s);
        assert!(p.keep(&t, key(&s, 5), picture(150), 400).is_some());
        assert_eq!(p.frames(&s).iter().map(|f| f.1).collect::<Vec<_>>(), [1, 4, 5]);
        assert_eq!(p.bytes(), 350);
        // The same frame again takes the place of the older one.
        let t = p.begin(&s);
        assert!(p.keep(&t, key(&s, 5), picture(50), 400).is_some());
        assert_eq!(p.bytes(), 250);
        // One that is larger than the budget alone is not kept, and takes the others with it.
        let t = p.begin(&s);
        assert!(p.keep(&t, key(&s, 6), picture(401), 400).is_some());
        assert_eq!((p.frames(&s).len(), p.bytes()), (0, 0));
    }

    /// The order of a palette's swatches is no renderer's, and their colours are.
    #[test]
    fn a_palette_reads_the_same_in_another_order() {
        let doc = tt_model::fixture::sample_document(1).unwrap();
        let key = EntryKey::Palette(doc.palettes().find(|p| p.swatches().len() > 1).unwrap().id().clone());
        let read = |change: &dyn Fn(&mut Vec<Value>)| {
            let mut entry = doc.entry_json(&key).unwrap();
            change(entry["swatches"].as_array_mut().unwrap());
            unseen(&key, &mut entry);
            entry
        };
        let own = read(&|_| ());
        assert_eq!(read(&|s| s.reverse()), own);
        assert_ne!(read(&|s| drop(s.pop())), own);
    }

    /// A change drops the pictures of the scenes it reaches and the frames being made of them, and no others.
    #[test]
    fn a_change_takes_the_frames_being_made_too() {
        let (mut p, a, b) = (Previews::default(), id(1), id(2));
        for s in [&a, &b] {
            let t = p.begin(s);
            assert!(p.keep(&t, key(s, 1), picture(10), 400).is_some());
        }
        let (of_a, of_b) = (p.begin(&a), p.begin(&b));
        assert_eq!(p.changed(&Reach::Scenes([a.clone()].into())), [a.clone()].into());
        assert!(of_a.lost() && !of_b.lost(), "its renderer stops");
        assert!(p.keep(&of_a, key(&a, 2), picture(10), 400).is_none());
        assert!(p.keep(&of_b, key(&b, 2), picture(10), 400).is_some());
        assert_eq!((p.frames(&a).len(), p.frames(&b).len(), p.bytes()), (0, 2, 20));
        assert!(p.changed(&Reach::Scenes(BTreeSet::new())).is_empty());
        assert_eq!(p.changed(&Reach::All), [b].into());
        assert!(!p.watching());
        // Another project has none of them.
        let t = p.begin(&a);
        assert!(p.follow(7).keep(&t, key(&a, 1), picture(10), 400).is_none());
        // A reader of the older opening finds none, and takes nothing from the one that is open.
        let t = p.begin(&a);
        assert!(p.keep(&t, key(&a, 1), picture(10), 400).is_some());
        let making = p.begin(&a);
        assert!(p.of(0).is_none());
        assert!(p.of(7).is_some_and(|p| p.frames(&a).len() == 1) && !making.lost());
    }
}
