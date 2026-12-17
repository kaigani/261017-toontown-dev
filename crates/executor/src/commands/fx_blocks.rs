//! The blocks of a particle effect as a list (06 §3.8.2 to §3.8.4; design note reviews/M7-design-particles.md §4; M7
//! C7.3a): splitting, merging, moving and cropping them. Nothing here reads a call or the document; the commands are in
//! [`super::fx_block`].
//!
//! A block's frames are absolute. Its `simulationStart` goes with its first frame wherever that moves, so the pre-roll
//! keeps its length; its keyframes are absolute too and move only with the whole block.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use tt_fx::types::{Defaults, Kind};
use tt_model::Id;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::effect::{
    BlockStatic, DYNAMIC_PARAMS, DynamicParam, FrameValue, ParticleBackground, ParticleBlock, ParticleType, StoredType,
};
use tt_registry::CommandError;

use super::timing::{internal, to_json};

/// A block being changed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Block {
    pub id: Id,
    pub ty: StoredType,
    pub variant: Option<String>,
    pub preset: Option<String>,
    pub seed: u32,
    pub sprites: Option<String>,
    pub fixed: BlockStatic,
    pub dynamic: BTreeMap<String, DynamicParam>,
    /// The members of the stored record that no command here changes: its revision, notes and extension data.
    rest: Map<String, Value>,
    /// The record of a block of a type this version does not know, and what this one read of it: only what a command
    /// changed is written into it (06 §3.8.5).
    unknown: Option<Box<(Map<String, Value>, Map<String, Value>)>>,
}

/// The keyframes that went from a block, for `fx.keyframesDropped`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dropped {
    pub block: Id,
    pub frames: Vec<u32>,
}

/// Why a block's picture on its old frames is another one, for `fx.blockPictureChanged` (G-31 condition 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Changed {
    /// Its simulation starts at another frame.
    EarlierStart,
    /// Its place in the effect is another one, and the place seeds its random choices (SI-268).
    Index,
}

fn constants(d: &Defaults) -> [f64; 8] {
    let v = &d.values;
    let [ew, ns, fb] = v.direction;
    [v.intensity, v.scale, v.bounciness, v.speed_min, v.speed_max, ew, ns, fb]
}

impl Block {
    /// A new block of a kind with its defaults.
    pub(crate) fn new(id: Id, kind: Kind, seed: u32, first: u32, duration: u32) -> Self {
        let mut b = Self {
            id,
            ty: kind.ty().into(),
            variant: None,
            preset: None,
            seed,
            sprites: None,
            fixed: BlockStatic {
                background: ParticleBackground::Transparent,
                simulation_start: first as i32,
                first_frame: first,
                duration,
                max_particles: 0,
                lifetime_frames: 0,
                fade: false,
                area_width: 0.0,
                area_height: 0.0,
                area_depth: 0.0,
                floor_level: 0.0,
            },
            dynamic: BTreeMap::new(),
            rest: Map::from_iter([("rev".to_owned(), json!(0))]),
            unknown: None,
        };
        b.load_defaults(kind);
        b
    }

    /// Takes a kind with its defaults: everything but the block's frames, its seed and its identity.
    pub(crate) fn load_defaults(&mut self, kind: Kind) {
        let d = kind.defaults();
        self.ty = kind.ty().into();
        self.unknown = None;
        self.variant = kind.variant().map(str::to_owned);
        self.preset = None;
        self.sprites = None;
        let [width, height, depth] = d.area;
        self.fixed = BlockStatic {
            background: ParticleBackground::Transparent,
            simulation_start: self.fixed.simulation_start,
            first_frame: self.fixed.first_frame,
            duration: self.fixed.duration,
            max_particles: d.max_particles,
            lifetime_frames: d.lifetime,
            fade: d.fade,
            area_width: width,
            area_height: height,
            area_depth: depth,
            floor_level: d.floor,
        };
        self.dynamic = DYNAMIC_PARAMS
            .iter()
            .zip(constants(&d))
            .map(|((name, _, _), value)| ((*name).to_owned(), DynamicParam::Value { value }))
            .collect();
    }

    /// A stored block.
    ///
    /// # Errors
    /// `internal` when it cannot be read as JSON.
    pub(crate) fn read(b: &ParticleBlock) -> Result<Self, CommandError> {
        let mut rest = match tt_model::object::to_json(b).map_err(internal)? {
            Value::Object(m) => m,
            _ => return Err(internal("a block is an object")),
        };
        for own in ["id", "type", "particleType", "variant", "presetId", "seed", "spriteSetId", "static", "dynamic"] {
            rest.remove(own);
        }
        let record = b.unknown().clone();
        if record.is_some() {
            // Of the members this version does not know none outlives a change to a type it knows.
            rest.retain(|k, v| k == "rev" || k == "meta" && v.is_object() || k == "ext" && is_ext(v));
        }
        let mut read = Self {
            id: b.id().clone(),
            ty: b.particle_type().clone(),
            variant: b.variant().clone(),
            preset: b.preset_id().clone(),
            seed: *b.seed(),
            sprites: b.sprite_set_id().clone(),
            fixed: b.statics().clone(),
            dynamic: b.dynamic().clone(),
            rest,
            unknown: None,
        };
        if let Some(record) = record {
            read.unknown = Some(Box::new((record, read.members()?)));
        }
        Ok(read)
    }

    /// The record the document keeps.
    ///
    /// # Errors
    /// `internal` when a member cannot be written.
    pub(crate) fn record(&self) -> Result<Value, CommandError> {
        let now = self.members()?;
        let Some((record, was)) = self.unknown.as_deref() else { return Ok(Value::Object(now)) };
        let mut m = record.clone();
        for (k, v) in &now {
            match (v, was.get(k), m.get_mut(k)) {
                (v, Some(w), _) if v == w => {}
                (Value::Object(v), Some(Value::Object(w)), Some(Value::Object(m))) => {
                    m.extend(v.iter().filter(|(k, v)| w.get(*k) != Some(v)).map(|(k, v)| (k.clone(), v.clone())));
                }
                _ => {
                    m.insert(k.clone(), v.clone());
                }
            }
        }
        Ok(Value::Object(m))
    }

    /// Its members as this version writes them.
    fn members(&self) -> Result<Map<String, Value>, CommandError> {
        let mut m = self.rest.clone();
        m.insert("id".to_owned(), json!(self.id.as_str()));
        m.insert("type".to_owned(), json!("particleBlock"));
        m.insert("particleType".to_owned(), to_json(&self.ty)?);
        m.insert("variant".to_owned(), json!(self.variant));
        m.insert("presetId".to_owned(), json!(self.preset));
        m.insert("seed".to_owned(), json!(self.seed));
        m.insert("spriteSetId".to_owned(), json!(self.sprites));
        m.insert("static".to_owned(), to_json(&self.fixed)?);
        m.insert("dynamic".to_owned(), to_json(&self.dynamic)?);
        Ok(m)
    }

    /// Its kind; a stored variant its type does not have counts as none. `None` for a type this version does not know.
    pub(crate) fn kind(&self) -> Option<Kind> {
        let ty = self.ty.known()?;
        Kind::new(ty, self.variant.as_deref()).or_else(|| Kind::new(ty, None))
    }

    /// Its type, for a command that changes more of it than its frames.
    ///
    /// # Errors
    /// `doc.unknownValue` for a type this version does not know: what its values mean is not this one's to say.
    pub(crate) fn known(&self) -> Result<ParticleType, CommandError> {
        self.ty.known().ok_or_else(|| {
            CommandError::with_details(
                "doc.unknownValue",
                "the block is of a particle type of another version; only its frames and its type can be changed",
                json!({ "blockId": self.id.as_str(), "particleType": self.ty }),
            )
            .hint("fx.block.type.set or a preset gives it a type of this version")
        })
    }

    pub(crate) const fn first(&self) -> u32 {
        self.fixed.first_frame
    }

    /// Its last frame.
    pub(crate) const fn last(&self) -> u32 {
        self.fixed.first_frame.saturating_add(self.fixed.duration).saturating_sub(1)
    }

    pub(crate) const fn shows(&self, frame: i64) -> bool {
        frame >= self.first() as i64 && frame <= self.last() as i64
    }

    /// The frames where any value has a keyframe.
    pub(crate) fn keyed(&self) -> BTreeSet<u32> {
        self.dynamic
            .values()
            .filter_map(|p| match p {
                DynamicParam::Keyframes { keyframes } => Some(keyframes.iter().map(|k| k.frame)),
                DynamicParam::Value { .. } => None,
            })
            .flatten()
            .collect()
    }

    /// Moves the first frame, the last one staying: the start of the simulation goes with it.
    fn start_at(&mut self, first: u32) {
        let last = self.last();
        let by = i64::from(first) - i64::from(self.fixed.first_frame);
        self.fixed.first_frame = first;
        self.fixed.duration = last.saturating_add(1).saturating_sub(first).max(1);
        self.fixed.simulation_start = moved(i64::from(self.fixed.simulation_start), by);
    }

    /// Moves the whole block with its keyframes.
    pub(crate) fn shift(&mut self, by: i64) {
        if by == 0 {
            return;
        }
        self.fixed.first_frame = frame(i64::from(self.fixed.first_frame) + by);
        self.fixed.simulation_start = moved(i64::from(self.fixed.simulation_start), by);
        for p in self.dynamic.values_mut() {
            if let DynamicParam::Keyframes { keyframes } = p {
                for k in keyframes {
                    k.frame = frame(i64::from(k.frame) + by);
                }
            }
        }
    }

    /// Moves the keyframes in proportion to a new length, as a stretched bar moves its curves' (04 §13.9); of two that
    /// meet at a frame the later one stays.
    fn stretch(&mut self, duration: u32) {
        let first = u64::from(self.first());
        let (old, new) = (u64::from(self.fixed.duration), u64::from(duration));
        for p in self.dynamic.values_mut() {
            let DynamicParam::Keyframes { keyframes } = p else { continue };
            let mut at: BTreeMap<u32, f64> = BTreeMap::new();
            for k in keyframes.iter() {
                let from = u64::from(k.frame).saturating_sub(first);
                // round(from (new - 1) / (old - 1)), half up, in whole numbers.
                let to = if old <= 1 { 0 } else { (from * (new - 1) * 2 + (old - 1)) / ((old - 1) * 2) };
                at.insert(u32::try_from(first + to).unwrap_or(u32::MAX), k.value);
            }
            *keyframes = at.into_iter().map(|(frame, value)| FrameValue { frame, value }).collect();
        }
    }

    /// Takes the keyframes outside the block's frames away, the curve keeping its values inside them: a keyframe at the
    /// cut with the value the curve has there (SI-089, G-31 condition 1). Answers the frames that went.
    pub(super) fn crop(&mut self) -> Vec<u32> {
        let (first, last) = (self.first(), self.last());
        let mut gone = BTreeSet::new();
        for p in self.dynamic.values_mut() {
            let DynamicParam::Keyframes { keyframes } = p else { continue };
            let outside: Vec<u32> = keyframes.iter().map(|k| k.frame).filter(|f| *f < first || *f > last).collect();
            if outside.is_empty() {
                continue;
            }
            let mut kept: Vec<FrameValue> =
                keyframes.iter().copied().filter(|k| (first..=last).contains(&k.frame)).collect();
            let at = |f: u32| FrameValue { frame: f, value: curve(keyframes, f64::from(f)) };
            if kept.is_empty() && (outside.iter().all(|f| *f < first) || outside.iter().all(|f| *f > last)) {
                // Every keyframe lies on one side: the curve is flat over the block.
                let value = at(first).value;
                gone.extend(outside);
                *p = DynamicParam::Value { value };
                continue;
            }
            if outside.iter().any(|f| *f < first) && kept.first().is_none_or(|k| k.frame != first) {
                kept.insert(0, at(first));
            }
            if outside.iter().any(|f| *f > last) && kept.last().is_none_or(|k| k.frame != last) {
                kept.push(at(last));
            }
            gone.extend(outside);
            *keyframes = kept;
        }
        gone.into_iter().collect()
    }
}

/// Whether a value is extension data that a block of this version may have.
fn is_ext(v: &Value) -> bool {
    v.as_object().is_some_and(|m| m.iter().all(|(k, v)| tt_model::entities::is_ext_key(k) && v.is_object()))
}

/// Refuses a patch that gives a block a particle type this version does not know: only a file brings one, and a block
/// that has one keeps it (06 §3.8.5).
///
/// # Errors
/// `doc.schemaViolation`, as for any other value the schema does not name.
pub(crate) fn no_new_unknown(before: &Document, after: &Document, patched: &[EntryKey]) -> Result<(), CommandError> {
    for e in patched {
        let EntryKey::Element(id) = e else { continue };
        let blocks = |d: &Document| d.element(id).and_then(|e| e.blocks().clone()).unwrap_or_default();
        let was = blocks(before);
        for (i, b) in blocks(after).iter().enumerate() {
            if b.particle_type().known().is_none()
                && !was.iter().any(|w| w.id() == b.id() && w.particle_type() == b.particle_type())
            {
                return Err(CommandError::with_details(
                    tt_model::codes::SCHEMA_VIOLATION,
                    "a block is given one of the particle types fx.types.list names",
                    json!({ "pointer": format!("/blocks/{i}/particleType"), "elementId": id.as_str(),
                            "particleType": b.particle_type() }),
                ));
            }
        }
    }
    Ok(())
}

/// A frame of the scene, held above 0.
fn frame(f: i64) -> u32 {
    u32::try_from(f.max(1)).unwrap_or(u32::MAX)
}

fn moved(start: i64, by: i64) -> i32 {
    i32::try_from(start.saturating_add(by)).unwrap_or(if by < 0 { i32::MIN } else { i32::MAX })
}

/// A block value's curve at a frame: straight between its keyframes, flat before the first and after the last.
pub(crate) fn curve(keys: &[FrameValue], at: f64) -> f64 {
    let next = keys.partition_point(|k| f64::from(k.frame) <= at);
    match (next.checked_sub(1).and_then(|i| keys.get(i)), keys.get(next)) {
        (Some(a), Some(b)) => {
            let (fa, fb) = (f64::from(a.frame), f64::from(b.frame));
            a.value + (b.value - a.value) * ((at - fa) / (fb - fa))
        }
        (Some(k), None) | (None, Some(k)) => k.value,
        (None, None) => 0.0,
    }
}

/// A block value at a frame.
pub(crate) fn value_at(p: &DynamicParam, at: f64) -> f64 {
    match p {
        DynamicParam::Value { value } => *value,
        DynamicParam::Keyframes { keyframes } => curve(keyframes, at),
    }
}

/// The blocks of one effect, in order, and what a change did to them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Blocks {
    pub list: Vec<Block>,
    pub dropped: Vec<Dropped>,
    pub changed: Vec<(Id, Changed)>,
}

impl Blocks {
    /// The blocks an effect stores.
    ///
    /// # Errors
    /// As [`Block::read`].
    pub(crate) fn read(stored: Option<&Vec<ParticleBlock>>) -> Result<Self, CommandError> {
        let list = stored.into_iter().flatten().map(Block::read).collect::<Result<Vec<_>, _>>()?;
        Ok(Self { list, ..Self::default() })
    }

    /// The place of the block that shows a frame.
    pub(crate) fn at(&self, frame: i64) -> Option<usize> {
        self.list.iter().position(|b| b.shows(frame))
    }

    /// The first and the last frame of all of them.
    pub(crate) fn span(&self) -> Option<(u32, u32)> {
        Some((self.list.first()?.first(), self.list.last()?.last()))
    }

    fn crop(&mut self, i: usize) {
        if let Some(b) = self.list.get_mut(i) {
            let frames = b.crop();
            if !frames.is_empty() {
                self.dropped.push(Dropped { block: b.id.clone(), frames });
            }
        }
    }

    /// The blocks from place `from` on have another index now.
    fn renumbered(&mut self, from: usize) {
        let ids: Vec<Id> = self.list.iter().skip(from).map(|b| b.id.clone()).collect();
        self.changed.extend(ids.into_iter().map(|id| (id, Changed::Index)));
    }

    /// Ends block `i` before `new`, which takes the rest of its frames. The old one keeps its picture on the frames it
    /// keeps.
    pub(crate) fn split(&mut self, i: usize, new: Block) {
        let Some(old) = self.list.get_mut(i) else { return };
        old.fixed.duration = new.first().saturating_sub(old.first()).max(1);
        self.list.insert(i + 1, new);
        self.crop(i);
        self.renumbered(i + 2);
    }

    /// Takes block `i` away and gives its frames to the block before it, or after it when it is the first. Answers that
    /// block's id; `None` when there is no other block.
    pub(crate) fn remove(&mut self, i: usize) -> Option<Id> {
        if self.list.len() < 2 || i >= self.list.len() {
            return None;
        }
        let gone = self.list.remove(i);
        if i == 0 {
            let next = self.list.first_mut()?;
            next.start_at(gone.first());
            let id = next.id.clone();
            self.changed.push((id.clone(), Changed::EarlierStart));
            self.renumbered(0);
            return Some(id);
        }
        let before = self.list.get_mut(i - 1)?;
        before.fixed.duration = before.fixed.duration.saturating_add(gone.fixed.duration);
        let id = before.id.clone();
        self.renumbered(i);
        Some(id)
    }

    /// Gives block `i` another length, its keyframes in proportion with `scale`; the blocks after it move with their
    /// keyframes, so all stay consecutive.
    pub(crate) fn resize(&mut self, i: usize, duration: u32, scale: bool) {
        let Some(b) = self.list.get_mut(i) else { return };
        let by = i64::from(duration) - i64::from(b.fixed.duration);
        if scale {
            b.stretch(duration);
        }
        b.fixed.duration = duration;
        self.crop(i);
        for b in self.list.iter_mut().skip(i + 1) {
            b.shift(by);
        }
    }

    /// Moves the first frame of block `i`, its last one staying. The block before it ends where it starts.
    pub(crate) fn start_at(&mut self, i: usize, first: u32) {
        let Some(b) = self.list.get_mut(i) else { return };
        let was = b.first();
        if was == first {
            return;
        }
        b.start_at(first);
        let id = b.id.clone();
        self.crop(i);
        self.changed.push((id, Changed::EarlierStart));
        if let Some(before) = i.checked_sub(1) {
            if let Some(b) = self.list.get_mut(before) {
                b.fixed.duration = first.saturating_sub(b.first()).max(1);
            }
            self.crop(before);
        }
    }

    /// Moves them all.
    pub(crate) fn shift(&mut self, by: i64) {
        for b in &mut self.list {
            b.shift(by);
        }
    }

    /// Their records.
    ///
    /// # Errors
    /// As [`Block::record`].
    pub(crate) fn records(&self) -> Result<Value, CommandError> {
        Ok(Value::Array(self.list.iter().map(Block::record).collect::<Result<_, _>>()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u64) -> Id {
        tt_model::IdGenerator::seeded(n, n).next(tt_model::ObjectType::ParticleBlock).expect("an id")
    }

    fn block(n: u64, first: u32, duration: u32) -> Block {
        Block::new(id(n), Kind::new(ParticleType::Snow, None).expect("snow"), n as u32, first, duration)
    }

    fn keys(b: &mut Block, name: &str, list: &[(u32, f64)]) {
        let keyframes = list.iter().map(|(frame, value)| FrameValue { frame: *frame, value: *value }).collect();
        b.dynamic.insert(name.to_owned(), DynamicParam::Keyframes { keyframes });
    }

    fn values(b: &Block, name: &str, frames: std::ops::RangeInclusive<u32>) -> Vec<f64> {
        frames.map(|f| value_at(&b.dynamic[name], f64::from(f))).collect()
    }

    fn spans(b: &Blocks) -> Vec<(u32, u32)> {
        b.list.iter().map(|b| (b.first(), b.last())).collect()
    }

    /// G-31 condition 1: the old block's curve keeps every value up to the cut, and the new block has no keyframe.
    #[test]
    fn a_split_keeps_the_old_curve_up_to_the_cut() {
        for cut in 2..=24 {
            let mut old = block(1, 1, 24);
            keys(&mut old, "intensity", &[(1, 0.0), (9, 80.0), (20, 25.0)]);
            let was = values(&old, "intensity", 1..=cut - 1);
            let mut b = Blocks { list: vec![old], ..Blocks::default() };
            b.split(0, block(2, cut, 25 - cut));
            assert_eq!(spans(&b), [(1, cut - 1), (cut, 24)]);
            let now = values(&b.list[0], "intensity", 1..=cut - 1);
            assert!(was.iter().zip(&now).all(|(a, b)| (a - b).abs() < 1e-9), "cut {cut}: {was:?} {now:?}");
            assert!(b.list[0].keyed().iter().all(|f| *f < cut));
            assert!(b.list[1].keyed().is_empty());
            let went: Vec<u32> = [1, 9, 20].into_iter().filter(|f| *f >= cut).collect();
            assert_eq!(b.dropped.iter().flat_map(|d| d.frames.clone()).collect::<Vec<_>>(), went);
        }
    }

    #[test]
    fn a_removed_first_block_starts_the_next_earlier_and_says_so() {
        let mut second = block(2, 13, 12);
        second.fixed.simulation_start = 3;
        keys(&mut second, "scale", &[(15, 10.0), (20, 90.0)]);
        let mut b = Blocks { list: vec![block(1, 1, 12), second, block(3, 25, 6)], ..Blocks::default() };
        assert_eq!(b.remove(0), Some(id(2)));
        assert_eq!(spans(&b), [(1, 24), (25, 30)]);
        // The pre-roll keeps its length; the keyframes stay where they are.
        assert_eq!(b.list[0].fixed.simulation_start, -9);
        assert_eq!(b.list[0].keyed(), BTreeSet::from([15, 20]));
        assert_eq!(b.changed, [(id(2), Changed::EarlierStart), (id(2), Changed::Index), (id(3), Changed::Index)]);
        assert_eq!(b.remove(1), Some(id(2)));
        assert_eq!(spans(&b), [(1, 30)]);
        assert_eq!(b.remove(0), None);
    }

    #[test]
    fn a_resized_block_moves_the_ones_after_it_with_their_keyframes() {
        let mut second = block(2, 11, 10);
        keys(&mut second, "scale", &[(11, 10.0), (20, 90.0)]);
        let mut b = Blocks { list: vec![block(1, 1, 10), second], ..Blocks::default() };
        b.resize(0, 4, false);
        assert_eq!(spans(&b), [(1, 4), (5, 14)]);
        assert_eq!((b.list[1].keyed(), b.list[1].fixed.simulation_start), (BTreeSet::from([5, 14]), 5));
        // In proportion: no keyframe goes.
        let mut c = b.clone();
        c.resize(1, 19, true);
        assert_eq!((c.list[1].keyed(), c.list[1].last()), (BTreeSet::from([5, 23]), 23));
        c.resize(1, 5, true);
        assert_eq!((c.list[1].keyed(), c.dropped.len()), (BTreeSet::from([5, 9]), 0));
        b.resize(1, 5, false);
        assert_eq!(b.list[1].keyed(), BTreeSet::from([5, 9]));
        assert_eq!(b.dropped, [Dropped { block: id(2), frames: vec![14] }]);
    }

    #[test]
    fn a_boundary_moved_keeps_both_curves_where_they_still_show() {
        let (mut one, mut two) = (block(1, 1, 10), block(2, 11, 10));
        keys(&mut one, "scale", &[(1, 0.0), (10, 90.0)]);
        keys(&mut two, "scale", &[(11, 0.0), (20, 90.0)]);
        let mut b = Blocks { list: vec![one, two], ..Blocks::default() };
        b.start_at(1, 14);
        assert_eq!(spans(&b), [(1, 13), (14, 20)]);
        assert!((value_at(&b.list[1].dynamic["scale"], 14.0) - 30.0).abs() < 1e-9);
        assert_eq!(b.list[0].keyed(), BTreeSet::from([1, 10]));
        b.start_at(1, 4);
        assert_eq!(spans(&b), [(1, 3), (4, 20)]);
        assert!((value_at(&b.list[0].dynamic["scale"], 3.0) - 20.0).abs() < 1e-9);
        // Every keyframe on one side of what is left: the value there, and no keyframe.
        let mut late = block(3, 1, 10);
        keys(&mut late, "scale", &[(6, 40.0), (9, 90.0)]);
        let mut b = Blocks { list: vec![late], ..Blocks::default() };
        b.resize(0, 5, false);
        assert_eq!(b.list[0].dynamic["scale"], DynamicParam::Value { value: 40.0 });
    }

    #[test]
    fn a_record_read_back_is_the_same_block() {
        let b = block(1, 5, 20);
        let mut stored = b.record().expect("a record");
        stored["rev"] = json!(3);
        stored["meta"] = json!({ "note": "kept" });
        let p: ParticleBlock = serde_json::from_value(stored.clone()).expect("a stored block");
        assert_eq!(Block::read(&p).expect("read").record().expect("a record"), stored);
    }
}
