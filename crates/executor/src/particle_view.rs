//! Particles in a Camera view (`docs/canvas-format.md` §25; M7 C7.3b, design note
//! `reviews/M7-design-particles-window.md` §3): a block's draw in the scene answer, and its places at the frame, which
//! the window asks for by the draw's stamp.
//!
//! The places come from the function that feeds the final renderer ([`particles::placed`]), so their order, their
//! perspective and their opacity are the renderer's. They are made off the document thread ([`crate::offload`]).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem::{discriminant, size_of};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::json;
use tt_anim::camera::CameraView;
use tt_anim::matrix::Mat4;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::effect::ParticleType;
use tt_registry::CommandError;

use crate::commands::colour_model::Styles;
use crate::jobs::JobTable;
use crate::offload::Work;
use crate::particles::{self, Sprites, Swarm};
use crate::planar::SharedCache;
use crate::swarm_jobs::{Need, Stand, SwarmJobs, Viewer};

/// Most blocks one request asks for.
pub const MAX_STAMPS: usize = 64;
/// Most places one answer holds, the most draws of a scene.
pub const MAX_PLACES: usize = crate::effect_scene::MAX_DRAWS;

/// A block at a frame, as one draw of the scene answer.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneParticles {
    /// The particle effect.
    pub effect_id: String,
    /// The block shown at the frame.
    pub block_id: String,
    /// The places: what they depend on, as 16 lower-case hexadecimal digits. The window asks for them by it.
    pub stamp: String,
    /// The artwork: what the sprites' pictures depend on, in the same form.
    pub sprites: String,
    /// As an entry's: below 1 where the selection display fades what is not selected.
    pub opacity: f32,
    /// The sky behind the block: its colours at the top and at the bottom of the frame. Absent: none, as in a shadow.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<[[u8; 4]; 2]>,
}

/// What the places of an answer's blocks are made from: the document as it was, by reference count.
#[derive(Clone)]
pub struct Shown {
    pub doc: Document,
    /// The colours of its scene.
    pub styles: Styles,
    view: CameraView,
    blocks: Vec<Drawn>,
}

/// A block an answer drew.
#[derive(Clone)]
struct Drawn {
    stamp: u64,
    /// The artwork's.
    sprites: u64,
    swarm: Swarm,
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.stamps()).finish()
    }
}

/// Two with the same stamps make the same places.
impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        self.stamps().eq(other.stamps())
    }
}

impl Shown {
    /// The blocks, each with its frame.
    pub(crate) fn needs(&self) -> Vec<Need> {
        let of = |s: &Swarm| Need { block: s.block.clone(), input: Arc::clone(&s.input), frame: s.frame };
        self.blocks.iter().map(|b| of(&b.swarm)).collect()
    }

    fn stamps(&self) -> impl Iterator<Item = u64> {
        self.blocks.iter().map(|b| b.stamp)
    }
}

/// Writes the draws of an answer's blocks and keeps what their places are made from.
pub(crate) struct Writer<'a> {
    doc: &'a Document,
    view: &'a CameraView,
    styles: &'a Styles,
    /// What the colours depend on ([`crate::canvas::palette_stamp`]).
    colours: u64,
    /// The opacity the selection display gives an effect's particles.
    opacity: &'a dyn Fn(&Id) -> f32,
    blocks: Vec<Drawn>,
}

impl<'a> Writer<'a> {
    pub(crate) const fn new(
        doc: &'a Document,
        view: &'a CameraView,
        (styles, colours): (&'a Styles, u64),
        opacity: &'a dyn Fn(&Id) -> f32,
    ) -> Self {
        Self { doc, view, styles, colours, opacity, blocks: Vec::new() }
    }

    /// The draw of a block; `mask`: it shapes a clip, where the display fades nothing.
    pub(crate) fn draw(&mut self, s: &Swarm, mask: bool) -> SceneParticles {
        let sprites = self.artwork(s);
        let stamp = stamp(s, self.view, sprites);
        if self.blocks.iter().all(|b| b.stamp != stamp) {
            self.blocks.push(Drawn { stamp, sprites, swarm: s.clone() });
        }
        SceneParticles {
            effect_id: s.effect.as_str().to_owned(),
            block_id: s.block.as_str().to_owned(),
            stamp: hex(stamp),
            sprites: hex(sprites),
            opacity: if mask { 1.0 } else { (self.opacity)(&s.effect) },
            background: particles::sky(s.background).filter(|_| s.moved.is_none()),
        }
    }

    /// What was drawn; `None` without a block.
    pub(crate) fn shown(self) -> Option<Arc<Shown>> {
        (!self.blocks.is_empty()).then(|| {
            let (doc, styles) = (self.doc.clone(), self.styles.clone());
            Arc::new(Shown { doc, styles, view: *self.view, blocks: self.blocks })
        })
    }

    /// The stamp of a block's artwork: the set or the drawings, with the colours they have in the scene, and for a
    /// shatter the pieces they break into. Another type or variant has an artwork of its own, also with the same drawings,
    /// so a view never shows the particles of one for those of the other (ruling G-58 condition 2).
    fn artwork(&self, s: &Swarm) -> u64 {
        let mut h = DefaultHasher::new();
        (discriminant(&s.input.kind.ty()), s.input.kind.variant()).hash(&mut h);
        match &s.sprites {
            Sprites::Set(set) => {
                (0u8, &set.id).hash(&mut h);
                for swatch in &set.palette.swatches {
                    self.colour(&swatch.id).hash(&mut h);
                }
            }
            Sprites::Drawings(drawings) => {
                (1u8, self.colours).hash(&mut h);
                for id in drawings.iter() {
                    (id.as_str(), self.doc.drawing(id).map(|d| *d.rev())).hash(&mut h);
                }
            }
        }
        if s.input.kind.ty() == ParticleType::Shatter {
            (2u8, s.input.max_particles, s.input.seed, s.input.index).hash(&mut h);
        }
        h.finish()
    }

    /// The project's own value of one of a set's colours, when a palette has it, by its revision.
    fn colour(&self, id: &str) -> Option<(&str, &str, u64)> {
        self.doc.palettes().find_map(|p| {
            let swatch = p.swatches().iter().find(|s| s.colour_id().as_str() == id)?;
            Some((p.id().as_str(), self.styles.get(p.id())?.as_str(), *swatch.rev()))
        })
    }
}

pub(crate) fn hex(stamp: u64) -> String {
    format!("{stamp:016x}")
}

/// A stamp as [`hex`] writes it, and no other way.
pub(crate) fn read_stamp(text: &str) -> Option<u64> {
    u64::from_str_radix(text, 16).ok().filter(|n| hex(*n) == *text)
}

/// What a block's places depend on: its simulation's whole input, the frame, the way from the effect's space to the
/// output pixels, and for a shatter the pictures its pieces come from.
fn stamp(s: &Swarm, view: &CameraView, sprites: u64) -> u64 {
    // By name, so that a new member of the input is missed by no stamp.
    let tt_fx::engine::Block {
        kind,
        seed,
        index,
        start,
        max_particles,
        lifetime,
        fade,
        area,
        floor,
        variants,
        pieces,
        values,
        values_from,
    } = &*s.input;
    let mut h = DefaultHasher::new();
    (discriminant(&kind.ty()), kind.variant(), discriminant(&kind.flight())).hash(&mut h);
    (seed, index, start, max_particles, lifetime, fade, variants, values_from, s.frame).hash(&mut h);
    let mut numbers = |of: &[f64]| of.iter().for_each(|v| v.to_bits().hash(&mut h));
    numbers(area);
    numbers(&[*floor]);
    for piece in pieces.iter() {
        numbers(piece);
    }
    for v in values.iter() {
        numbers(&[v.intensity, v.scale, v.bounciness, v.speed_min, v.speed_max]);
        numbers(&v.direction);
    }
    numbers(&s.to_scene().0);
    numbers(&view.view.0);
    numbers(&[view.fov, view.width, view.height]);
    if kind.ty() == ParticleType::Shatter {
        sprites.hash(&mut h);
    }
    h.finish()
}

/// What the window asks for: the places of one scene answer's blocks.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlacesRequest {
    /// The Camera view.
    pub view_id: String,
    /// The draws' stamps.
    pub stamps: Vec<String>,
    /// The scene answer's `opening`.
    pub opening: u64,
}

/// One place, as [`Places::to_bytes`] writes it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    transform: [f32; 6],
    nearer: f32,
    variant: u16,
    alpha: u16,
}

/// The answer for one block.
#[derive(Debug)]
enum Made {
    Places(Vec<Place>),
    /// The renderer refuses the block too: why.
    Refused(String),
    /// Its frame is far away: the job that simulates it.
    Pending(String),
    /// The person cancelled that job, and the view still needs the same.
    Cancelled,
}

/// The places of a scene answer's blocks.
#[derive(Debug)]
pub struct Places {
    opening: u64,
    blocks: Vec<(u64, Made)>,
}

/// The first bytes of [`Places::to_bytes`].
const MAGIC: &[u8; 4] = b"TTPP";
const HEADER: usize = 40;
const ENTRY: usize = 24;
const PLACE: usize = 32;

impl Places {
    /// The binary answer (`docs/canvas-format.md` §25.3): little-endian, a header of 40 bytes, 24 bytes for each block
    /// and 32 for each place, then the texts: a refused
    /// block's reason, a pending one's job.
    #[must_use]
    pub fn to_bytes(&self, generation: u64) -> Vec<u8> {
        let len = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let size = |m: &Made| match m {
            Made::Places(p) => p.len() * PLACE,
            Made::Refused(text) | Made::Pending(text) => text.len(),
            Made::Cancelled => 0,
        };
        let places: usize = self.blocks.iter().map(|(_, m)| if let Made::Places(p) = m { p.len() } else { 0 }).sum();
        let first = HEADER + self.blocks.len() * ENTRY;
        let total = first + self.blocks.iter().map(|(_, m)| size(m)).sum::<usize>();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&generation.to_le_bytes());
        out.extend_from_slice(&self.opening.to_le_bytes());
        out.extend_from_slice(&count(self.blocks.len()).to_le_bytes());
        out.extend_from_slice(&count(places).to_le_bytes());
        out.extend_from_slice(&len(total).to_le_bytes());
        // The texts stand after every place, so a place begins at a multiple of its numbers' size.
        let (mut at, mut text) = (first, first + places * PLACE);
        for (stamp, made) in &self.blocks {
            let (state, n, from) = match made {
                Made::Places(p) => (0u32, p.len(), &mut at),
                Made::Refused(why) => (1, why.len(), &mut text),
                Made::Pending(job) => (2, job.len(), &mut text),
                Made::Cancelled => (3, 0, &mut text),
            };
            out.extend_from_slice(&stamp.to_le_bytes());
            out.extend_from_slice(&state.to_le_bytes());
            out.extend_from_slice(&count(n).to_le_bytes());
            out.extend_from_slice(&len(*from).to_le_bytes());
            *from += size(made);
        }
        for (_, made) in &self.blocks {
            let Made::Places(places) = made else { continue };
            for p in places {
                for v in p.transform.iter().chain([&p.nearer]) {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                out.extend_from_slice(&p.variant.to_le_bytes());
                out.extend_from_slice(&p.alpha.to_le_bytes());
            }
        }
        for (_, made) in &self.blocks {
            if let Made::Refused(text) | Made::Pending(text) = made {
                out.extend_from_slice(text.as_bytes());
            }
        }
        out
    }
}

// A place's size is written above and read by the window.
const _: () = assert!(size_of::<Place>() == PLACE);

/// The answers of one view whose places can still be asked for: the last and the one before it, the newest first.
#[derive(Debug, Clone, Default)]
pub(crate) struct Kept([Option<Arc<Shown>>; 2]);

impl Kept {
    /// A new answer of the view. One that shows the same particles as the last takes its place.
    pub(crate) fn keep(&mut self, shown: Option<Arc<Shown>>) {
        let [last, before] = &mut self.0;
        if shown.is_none() || *last != shown {
            *before = last.take();
        }
        *last = shown;
    }

    /// Whether it holds nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    fn find(&self, stamp: u64) -> Option<(&Arc<Shown>, &Swarm)> {
        self.0.iter().flatten().find_map(|shown| Some((shown, &shown.blocks.iter().find(|b| b.stamp == stamp)?.swarm)))
    }

    /// A block drawn with the artwork of this stamp.
    pub(crate) fn artwork(&self, sprites: u64) -> Option<(&Arc<Shown>, &Swarm)> {
        self.0
            .iter()
            .flatten()
            .find_map(|shown| Some((shown, &shown.blocks.iter().find(|b| b.sprites == sprites)?.swarm)))
    }
}

/// Checks a request and takes what its places are made from.
///
/// # Errors
/// `arg.invalid`; `canvas.stale` when a stamp is of neither of the view's last two answers.
pub(crate) fn plan(
    r: &PlacesRequest,
    (opening, kept): (u64, Option<&Kept>),
    with: With,
) -> Result<Work<Places>, CommandError> {
    let bad = |pointer: String, why: String| {
        CommandError::with_details(tt_registry::codes::ARG_INVALID, why, json!({ "pointer": pointer }))
    };
    if r.stamps.len() > MAX_STAMPS {
        let why = format!("a request asks for at most {MAX_STAMPS} blocks, not {}", r.stamps.len());
        return Err(bad("/stamps".to_owned(), why));
    }
    let gone = || CommandError::with_details("canvas.stale", "the view shows other particles by now", json!({}));
    if r.opening != opening {
        return Err(gone());
    }
    let mut asked = Vec::with_capacity(r.stamps.len());
    for (i, text) in r.stamps.iter().enumerate() {
        let stamp = read_stamp(text).ok_or_else(|| bad(format!("/stamps/{i}"), format!("`{text}` is not a stamp")))?;
        let (shown, swarm) = kept.and_then(|k| k.find(stamp)).ok_or_else(gone)?;
        asked.push((stamp, Arc::clone(shown), swarm.clone()));
    }
    let viewer = Viewer { opening, view: r.view_id.clone() };
    Ok(Box::new(move || made(&viewer, asked, &with)))
}

/// What the places of a request are made with.
pub(crate) struct With {
    pub cache: SharedCache,
    pub jobs: Arc<JobTable>,
    pub swarms: Arc<SwarmJobs>,
}

/// Steps the blocks that are near enough and places their particles; the others go to a job ([`crate::swarm_jobs`]).
fn made(viewer: &Viewer, asked: Vec<(u64, Arc<Shown>, Swarm)>, with: &With) -> Result<Places, CommandError> {
    let cache = &with.cache;
    let mut found = Vec::with_capacity(asked.len());
    let mut needs = Vec::new();
    for (stamp, shown, s) in asked {
        let of = match s.prepared(&shown.doc, cache) {
            Ok(of) => {
                needs.push(Need { block: s.block.clone(), input: Arc::clone(of.input()), frame: s.frame });
                Ok(of)
            }
            // What the renderer refuses too: the block's own reason, beside the others' places.
            Err(e) if e.code == tt_registry::codes::LIMIT_EXCEEDED => Err(e.message),
            Err(e) => return Err(e),
        };
        found.push((stamp, shown, s, of));
    }
    // A caller that no longer waits starts no job.
    crate::commands::render::observe_cancel()?;
    let runs = Arc::clone(&crate::planar::lock(cache).runs);
    let mut stands = with.swarms.ask(&with.jobs, &runs, viewer, &needs)?.into_iter();
    let mut blocks = Vec::with_capacity(found.len());
    let mut count = 0usize;
    for (stamp, shown, s, of) in found {
        let of = match of {
            Ok(of) => of,
            Err(why) => {
                blocks.push((stamp, Made::Refused(why)));
                continue;
            }
        };
        let of = match stands.next() {
            Some(Stand::Pending(job)) => {
                blocks.push((stamp, Made::Pending(job)));
                continue;
            }
            Some(Stand::Cancelled) => {
                blocks.push((stamp, Made::Cancelled));
                continue;
            }
            Some(Stand::Refused(why)) => {
                blocks.push((stamp, Made::Refused(why)));
                continue;
            }
            Some(Stand::Here(from)) => of.run(cache, from)?,
            None => of.run(cache, None)?,
        };
        let world = s.to_scene();
        let depth = |at: [f64; 3]| shown.view.project(at).depth;
        let origin = depth(world.translation());
        let placed = particles::placed(&of, &world, &shown.view);
        count = count.saturating_add(placed.len());
        if count > MAX_PLACES {
            return Err(CommandError::with_details(
                tt_registry::codes::LIMIT_EXCEEDED,
                format!("the view's particles at this frame are more than {MAX_PLACES}"),
                json!({ "limit": "places", "maximum": MAX_PLACES }),
            ));
        }
        let place = |(p, at): (tt_render::scope::Stamp, [f64; 3])| {
            let nearer = origin / depth(at);
            Some(Place {
                transform: p.transform.map(|v| v as f32),
                // An effect whose own plane is not in front of the camera has no held move there.
                nearer: if origin > 0.0 && nearer.is_finite() { nearer as f32 } else { 0.0 },
                variant: u16::try_from(p.variant).ok()?,
                alpha: (p.alpha.clamp(0.0, 1.0) * 65_535.0).round() as u16,
            })
        };
        let made = placed.into_iter().map(place).collect::<Option<Vec<_>>>();
        blocks.push((
            stamp,
            made.map_or_else(|| Made::Refused("a block has more than 65,536 sprites".to_owned()), Made::Places),
        ));
    }
    Ok(Places { opening: viewer.opening, blocks })
}

impl Swarm {
    /// The effect's own space, in fields → the scene, through the shadows of a copy.
    pub(crate) fn to_scene(&self) -> Mat4 {
        self.moved.map_or(self.world, |m| m.mul(&self.world))
    }
}

#[cfg(test)]
mod tests {
    use tt_fx::types::Kind;

    use super::*;
    use crate::commands::fx_blocks::Block;

    fn swarm(ty: ParticleType, max_particles: u32, frame: i32) -> Swarm {
        let id = |of| tt_model::IdGenerator::seeded(1, 1).next(of).unwrap();
        let kind = Kind::new(ty, None).unwrap();
        let block = id(tt_model::ObjectType::ParticleBlock);
        let mut stored = Block::new(block.clone(), kind, 0, 1, 100_000);
        stored.fixed.max_particles = max_particles;
        let sprites = Sprites::Set(crate::sprites::set(crate::sprites::default_set(kind)).unwrap());
        Swarm {
            effect: id(tt_model::ObjectType::Element),
            block,
            input: Arc::new(particles::input(&stored, kind, 0, sprites.count())),
            frame,
            background: tt_model::entities::effect::ParticleBackground::Transparent,
            sprites,
            world: Mat4::IDENTITY,
            moved: None,
            colour: tt_render::scope::ColourTransform::IDENTITY,
            live: true,
            fixed: false,
            key: crate::commands::render_tree::Key { tier: 0, z: 0.0, rank: 0 },
        }
    }

    /// A block the renderer refuses has its reason in the answer, beside the places of the others; its text stands after
    /// every place.
    #[test]
    fn a_refused_block_says_why_beside_the_others() {
        let shown = Arc::new(Shown {
            doc: tt_model::fixture::sample_document(1).unwrap(),
            view: CameraView::new(&Mat4::translate(0.0, 0.0, 16.0), 41.0, 1920.0, 1080.0),
            styles: Styles::default(),
            blocks: Vec::new(),
        });
        // In a batch a block past the step's bound is refused before it is stepped, as a shatter past a planar map's is.
        let asked = vec![
            (4, Arc::clone(&shown), swarm(ParticleType::Snow, 300, 30)),
            (3, shown, swarm(ParticleType::Snow, 3000, 5000)),
        ];
        let viewer = Viewer { opening: 9, view: "cameraView".to_owned() };
        let with = With { cache: SharedCache::default(), jobs: Arc::default(), swarms: Arc::default() };
        let made = particles::in_batch(|| made(&viewer, asked, &with)).unwrap();
        let [(4, Made::Places(places)), (3, Made::Refused(why))] = &*made.blocks else { panic!("{made:?}") };
        assert!(why.contains("particle steps") && !places.is_empty());
        let bytes = made.to_bytes(5);
        assert_eq!(bytes.len(), 40 + 2 * 24 + places.len() * 32 + why.len());
        assert!(bytes.ends_with(why.as_bytes()));
        let at = |from: usize| u64::from_le_bytes(bytes[from..from + 8].try_into().unwrap());
        assert_eq!((at(8), at(16), at(32)), (5, 9, bytes.len() as u64));
        assert_eq!((at(40), at(56), at(64), at(80)), (4, 88, 3, (bytes.len() - why.len()) as u64));
    }

    /// The last two answers that differ are kept; nothing is kept of a view whose last two show no particles.
    #[test]
    fn two_answers_are_kept() {
        let answer = |stamp: u64| {
            let doc = tt_model::fixture::sample_document(1).unwrap();
            let view = CameraView::new(&Mat4::IDENTITY, 41.0, 1920.0, 1080.0);
            let blocks = vec![Drawn { stamp, sprites: stamp + 10, swarm: swarm(ParticleType::Snow, 3, 1) }];
            Some(Arc::new(Shown { doc, styles: Styles::default(), view, blocks }))
        };
        let mut kept = Kept::default();
        for stamp in [1, 2, 2, 2] {
            kept.keep(answer(stamp));
        }
        assert!(kept.find(1).is_some() && kept.find(2).is_some() && kept.find(3).is_none());
        kept.keep(answer(3));
        assert!(kept.find(1).is_none() && kept.find(2).is_some());
        assert!(kept.artwork(11).is_none() && kept.artwork(12).is_some() && kept.artwork(13).is_some());
        kept.keep(None);
        assert!(!kept.is_empty() && kept.find(3).is_some());
        kept.keep(None);
        assert!(kept.is_empty());
    }
}
