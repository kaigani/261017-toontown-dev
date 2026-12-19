//! Particle blocks in a frame's picture (06 §3.8, §4; design note reviews/M7-design-particles.md §7, §8; M7 C7.3a): what
//! a render list holds of one, and the renderer's batch made of it.
//!
//! A [`Swarm`] holds the block's inputs alone. Its simulation is stepped where the picture is made, off the document
//! thread, as the rest of the picture is.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::json;
use tt_anim::camera::CameraView;
use tt_anim::matrix::Mat4;
use tt_fx::engine::{self, Place, Stopped, Values};
use tt_fx::rng::{BLOCK_STREAM, Rng};
use tt_fx::types::Kind;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::effect::{DynamicParam, ParticleBackground, ParticleType};
use tt_model::entities::element::{Element, ElementType, ParamSlot};
use tt_model::entities::scene::TreeNode;
use tt_registry::CommandError;
use tt_render::scope::{ColourTransform, Stamp, Variant};
use tt_render::{El, Item, Paint, Rule};
use tt_vector::geom::{Affine, P, Rect};

use crate::commands::draw_render::Builder;
use crate::commands::fx_blocks::{Block, Blocks, value_at};
use crate::commands::render_list::plane_to_pixel;
use crate::commands::render_tree::Key;
use crate::planar::{SharedCache, drawing_zones};
use crate::sprites::{self, SpriteSet};

/// Particle units of a field (06 §4).
pub(crate) const UNITS_PER_FIELD: f64 = 100.0;
/// Where a region's bottom stands in the effect's space, in fields: a region of a type's own size then covers the camera's
/// frame (SI-276).
const BOTTOM: f64 = -6.0;

/// A place in a block's region, in the effect's space in fields.
pub(crate) fn in_fields(pos: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = pos.map(|v| v / UNITS_PER_FIELD);
    [x, y + BOTTOM, z]
}

/// The artwork of a block's particles.
#[derive(Debug, Clone)]
pub(crate) enum Sprites {
    /// A built-in set.
    Set(&'static SpriteSet),
    /// The drawings attached to the effect (06 §3.8.6), each a variant.
    Drawings(Arc<[Id]>),
}

impl Sprites {
    /// How many variants a birth chooses from.
    pub(crate) fn count(&self) -> usize {
        match self {
            Self::Set(s) => s.variants.len(),
            Self::Drawings(d) => d.len(),
        }
    }

    /// How they fly: a set says it, a person's drawings fly as the type has it.
    pub(crate) const fn flight(&self) -> engine::Flight {
        match self {
            Self::Set(s) => s.flight(),
            Self::Drawings(_) => engine::Flight::Type,
        }
    }

    /// The drawing a variant is, when it is one.
    pub(crate) fn drawing(&self, variant: u32) -> Option<String> {
        match self {
            Self::Set(_) => None,
            Self::Drawings(d) => d.get(usize::try_from(variant).ok()?).map(|d| d.as_str().to_owned()),
        }
    }
}

/// A particle block at a frame, as one draw of a render list.
#[derive(Debug, Clone)]
pub(crate) struct Swarm {
    pub effect: Id,
    pub block: Id,
    /// What the simulation depends on.
    pub input: Arc<engine::Block>,
    pub frame: i32,
    pub background: ParticleBackground,
    pub sprites: Sprites,
    /// The effect's own space, in fields → the scene.
    pub world: Mat4,
    /// A shadow's copy: the map of the scene applied after `world`.
    pub moved: Option<Mat4>,
    pub colour: ColourTransform,
    pub live: bool,
    pub fixed: bool,
    pub key: Key,
}

/// The simulation of block `b`, the `index`-th of its effect, with `variants` sprites.
pub(crate) fn input(b: &Block, kind: Kind, index: usize, variants: usize) -> engine::Block {
    let keys = || {
        b.dynamic.values().flat_map(|p| match p {
            DynamicParam::Keyframes { keyframes } => keyframes.as_slice(),
            DynamicParam::Value { .. } => &[],
        })
    };
    // Before the first keyframe and after the last the values hold: the frames between are all there are.
    let first = keys().map(|k| k.frame).min().unwrap_or(1);
    let last = keys().map(|k| k.frame).max().unwrap_or(first);
    let d = kind.defaults().values;
    let at = |frame: u32| {
        let v = |name: &str, own: f64| b.dynamic.get(name).map_or(own, |p| value_at(p, f64::from(frame)));
        Values {
            intensity: v("intensity", d.intensity),
            scale: v("scale", d.scale),
            bounciness: v("bounciness", d.bounciness),
            speed_min: v("speedMin", d.speed_min),
            speed_max: v("speedMax", d.speed_max),
            direction: [
                v("directionEW", d.direction[0]),
                v("directionNS", d.direction[1]),
                v("directionFB", d.direction[2]),
            ],
        }
    };
    // Values that hold at either end are one value, so a block that never changes has one.
    let mut values: Vec<Values> = (first..=last).map(at).collect();
    while let [.., a, b] = &*values
        && a == b
    {
        values.pop();
    }
    let held = values.windows(2).take_while(|w| w.first() == w.last()).count();
    values.drain(..held);
    let values_from = if values.len() == 1 { 1 } else { i64::from(first) + i64::try_from(held).unwrap_or(0) };
    let f = &b.fixed;
    engine::Block {
        kind,
        seed: b.seed,
        index: u32::try_from(index).unwrap_or(u32::MAX),
        start: f.simulation_start,
        max_particles: f.max_particles,
        lifetime: f.lifetime_frames,
        fade: f.fade,
        area: [f.area_width, f.area_height, f.area_depth],
        floor: f.floor_level,
        variants: u32::try_from(variants).unwrap_or(u32::MAX),
        pieces: Arc::default(),
        values: values.into(),
        values_from: i32::try_from(values_from).unwrap_or(i32::MAX),
    }
}

/// The artwork of block `b` of effect `e`: what is attached to the effect, else the block's set, else its type's.
pub(crate) fn sprites_of(doc: &Document, e: &Element, node: Option<&TreeNode>, b: &Block, kind: Kind) -> Sprites {
    let own = node.map(|n| attached(doc, e, n)).unwrap_or_default();
    if !own.is_empty() {
        return Sprites::Drawings(own.into());
    }
    let named = b.sprites.as_deref().and_then(sprites::set);
    named
        .or_else(|| sprites::set(sprites::default_set(kind)))
        .map_or_else(|| Sprites::Drawings(Arc::new([])), Sprites::Set)
}

/// The drawings under the effect's `sprites` (06 §3.8.6; design note §7): each distinct one the visible drawing and image
/// elements expose in the effect's span, in Timeline order and then by its first frame. An empty drawing is none.
pub(crate) fn attached(doc: &Document, effect: &Element, node: &TreeNode) -> Vec<Id> {
    fn walk(doc: &Document, nodes: &[TreeNode], span: (u64, u64), seen: &mut BTreeSet<Id>, out: &mut Vec<Id>) {
        for n in nodes {
            let Some(e) = doc.element(&n.id).filter(|e| *e.visible_in_scene()) else { continue };
            if matches!(e.element_type(), ElementType::Drawing | ElementType::Image) {
                let mut at = 1u64;
                for (drawing, count) in e.exposure().iter().flatten() {
                    let end = at.saturating_add(u64::from(*count));
                    if let Some(d) = drawing.as_ref().filter(|_| at < span.1 && end > span.0)
                        && doc.drawing(d).is_some_and(|d| !d.nodes().is_empty())
                        && seen.insert(d.clone())
                    {
                        out.push(d.clone());
                    }
                    at = end;
                }
            }
            walk(doc, &n.children, span, seen, out);
        }
    }
    let start = u64::from(effect.start().unwrap_or(1));
    let span = (start, start + u64::from(effect.duration().unwrap_or(1).max(1)));
    let mut out = Vec::new();
    for slot in &node.children {
        let sprites = doc.element(&slot.id).filter(|p| *p.slot() == Some(ParamSlot::Sprites));
        if sprites.is_some_and(|p| *p.visible_in_scene()) {
            walk(doc, &slot.children, span, &mut BTreeSet::new(), &mut out);
        }
    }
    out
}

/// The block of effect `e` shown at a frame, with what its simulation depends on. `None` outside every block, and for a
/// type this version does not know.
///
/// # Errors
/// `internal` when a stored block cannot be read.
pub(crate) fn shown(
    doc: &Document,
    e: &Element,
    node: Option<&TreeNode>,
    frame: u32,
) -> Result<Option<(Block, Arc<engine::Block>, Sprites)>, CommandError> {
    let blocks = Blocks::read(e.blocks().as_ref())?;
    let Some(index) = blocks.at(i64::from(frame)) else { return Ok(None) };
    let Some(b) = blocks.list.get(index).cloned() else { return Ok(None) };
    let of = of_block(doc, e, node, &b, index);
    Ok(of.map(|(input, sprites)| (b, input, sprites)))
}

/// What the simulation of the `index`-th block of effect `e` depends on, and its artwork; `None` for a type this version
/// does not know.
pub(crate) fn of_block(
    doc: &Document,
    e: &Element,
    node: Option<&TreeNode>,
    b: &Block,
    index: usize,
) -> Option<(Arc<engine::Block>, Sprites)> {
    let kind = b.kind()?;
    let sprites = sprites_of(doc, e, node, b, kind);
    Some((Arc::new(input(b, kind.flying(sprites.flight()), index, sprites.count())), sprites))
}

/// A block's particles at a frame, in birth order, and for a shatter the picture that breaks and its pieces.
#[derive(Debug, Default)]
pub(crate) struct Stepped {
    pub places: Vec<Place>,
    pub broken: Option<Broken>,
}

/// A picture in pieces (06 §3.8.6). A particle's variant is its piece's place in the list.
#[derive(Debug)]
pub(crate) struct Broken {
    /// The variant of the block's artwork that breaks.
    pub picture: u32,
    /// The pieces, the nearest to the impact point first.
    pub pieces: Vec<Piece>,
}

/// A piece: its outline, even-odd, in drawing units of the picture, and the point it turns about.
#[derive(Debug)]
pub(crate) struct Piece {
    pub rings: Vec<Vec<P>>,
    pub centre: P,
}

/// Most steps, one a frame and one a particle a block may hold, that a step of a batch makes: a batch holds the document
/// thread whole (ruling G-56 item 2).
pub(crate) const MAX_BATCH_STEPS: u64 = 3_000_000;

/// What the running step of a batch has asked for.
#[derive(Debug, Default)]
struct Asked {
    blocks: BTreeSet<(Id, i32)>,
    steps: u64,
}

thread_local! {
    /// `None` outside a batch.
    static ASKED: RefCell<Option<Asked>> = const { RefCell::new(None) };
}

/// Runs `f`, a step of a batch, within [`MAX_BATCH_STEPS`].
pub(crate) fn in_batch<T>(f: impl FnOnce() -> T) -> T {
    /// Puts back what was there, whichever way `f` ends.
    struct Back(Option<Asked>);
    impl Drop for Back {
        fn drop(&mut self) {
            ASKED.with(|a| *a.borrow_mut() = self.0.take());
        }
    }
    let _back = Back(ASKED.with(|a| a.borrow_mut().replace(Asked::default())));
    f()
}

/// Refuses the frame of a block that takes a batch's step over [`MAX_BATCH_STEPS`]. What is kept does not count, so the
/// answer depends on the document alone.
fn charge(id: &Id, input: &engine::Block, frame: i32) -> Result<(), CommandError> {
    let frames = u64::try_from(i64::from(frame) - i64::from(input.start) + 1).unwrap_or(0);
    let steps = frames.saturating_mul(u64::from(input.max_particles));
    let asked = ASKED.with(|a| {
        let mut a = a.borrow_mut();
        let a = a.as_mut()?;
        if a.blocks.insert((id.clone(), frame)) {
            a.steps = a.steps.saturating_add(steps);
        }
        Some(a.steps)
    });
    match asked.filter(|n| *n > MAX_BATCH_STEPS) {
        None => Ok(()),
        Some(n) => Err(CommandError::with_details(
            tt_registry::codes::LIMIT_EXCEEDED,
            format!("this step needs {n} particle steps; a step of a batch may make {MAX_BATCH_STEPS}: ask outside the batch"),
            json!({ "limit": "batchParticleSteps", "maximum": MAX_BATCH_STEPS, "actual": n, "blockId": id.as_str(), "frame": frame }),
        )
        .hint("call the command by itself, not as a step of a batch")),
    }
}

/// Steps block `id` to a frame. The work runs where the picture is made, off the document thread but in a batch.
///
/// # Errors
/// `limit.exceeded` in a batch, past [`MAX_BATCH_STEPS`]; `command.timeout` when the caller no longer waits; the planar
/// map's errors for a shatter's second drawing.
pub(crate) fn stepped(
    doc: &Document,
    cache: &SharedCache,
    sprites: &Sprites,
    (id, input): (&Id, &Arc<engine::Block>),
    frame: i32,
) -> Result<Stepped, CommandError> {
    charge(id, input, frame)?;
    let (input, broken) = whole(doc, cache, sprites, input)?;
    run_to(cache, &input, broken, frame)
}

/// Steps what [`whole`] made ready to a frame.
fn run_to(
    cache: &SharedCache,
    input: &Arc<engine::Block>,
    broken: Option<Broken>,
    frame: i32,
) -> Result<Stepped, CommandError> {
    let runs = Arc::clone(&crate::planar::lock(cache).runs);
    let (found, _) = crate::runs::lock(&runs).start(input, frame);
    run_from(&runs, input, broken, frame, found)
}

/// As [`run_to`], from `found`, a state of `input` at `frame` or before it, or else from the first step.
fn run_from(
    runs: &crate::runs::SharedRuns,
    input: &Arc<engine::Block>,
    broken: Option<Broken>,
    frame: i32,
    found: Option<Arc<engine::Simulation>>,
) -> Result<Stepped, CommandError> {
    let stop = &mut tt_vector::work::cancel_requested;
    let places = match crate::runs::walk_from(runs, input, found, i64::from(frame), stop, &mut |_| ()) {
        Ok(state) => state.places(),
        Err(Stopped) => {
            crate::commands::render::observe_cancel()?;
            Vec::new()
        }
    };
    Ok(Stepped { places, broken })
}

/// Simulates a block from its first step to a frame (`fx.simulation.run`); `each` sees how many particles there are
/// after each step and says whether to go on. `false`: it was stopped.
///
/// # Errors
/// As [`stepped`].
pub(crate) fn simulated_whole(
    doc: &Document,
    cache: &SharedCache,
    sprites: &Sprites,
    input: &Arc<engine::Block>,
    frame: i32,
    each: &mut dyn FnMut(usize) -> bool,
) -> Result<bool, CommandError> {
    let (input, _) = whole(doc, cache, sprites, input)?;
    let runs = Arc::clone(&crate::planar::lock(cache).runs);
    Ok(crate::runs::whole(&runs, &input, frame, &mut |s| each(s.count())).is_ok())
}

/// Steps a block to a frame for whoever asks later, unless that takes more than `most` steps of a particle.
///
/// # Errors
/// As [`stepped`].
pub(crate) fn step_ahead(
    doc: &Document,
    cache: &SharedCache,
    sprites: &Sprites,
    (id, input): (&Id, &Arc<engine::Block>),
    frame: i32,
    most: u64,
) -> Result<(), CommandError> {
    charge(id, input, frame)?;
    let (input, broken) = whole(doc, cache, sprites, input)?;
    let runs = Arc::clone(&crate::planar::lock(cache).runs);
    let (found, frames) = crate::runs::lock(&runs).start(&input, frame);
    if frames > 0 && frames.saturating_mul(u64::from(input.max_particles)) <= most {
        run_from(&runs, &input, broken, frame, found)?;
    }
    Ok(())
}

/// A block whose pieces are known, so that its steps can be counted before they are made.
pub(crate) struct Prepared {
    input: Arc<engine::Block>,
    broken: Option<Broken>,
    frame: i32,
}

impl Prepared {
    pub(crate) const fn input(&self) -> &Arc<engine::Block> {
        &self.input
    }

    /// Steps it to its frame from `found`, a state at that frame or before it, or else from its first step.
    ///
    /// # Errors
    /// `command.timeout` when the caller no longer waits.
    pub(crate) fn run(
        self,
        cache: &SharedCache,
        found: Option<Arc<engine::Simulation>>,
    ) -> Result<Stepped, CommandError> {
        let runs = Arc::clone(&crate::planar::lock(cache).runs);
        run_from(&runs, &self.input, self.broken, self.frame, found)
    }
}

impl Swarm {
    /// What its simulation needs (ruling G-58 condition 1).
    ///
    /// # Errors
    /// As [`stepped`], which is this and then [`Prepared::run`].
    pub(crate) fn prepared(&self, doc: &Document, cache: &SharedCache) -> Result<Prepared, CommandError> {
        charge(&self.block, &self.input, self.frame)?;
        let (input, broken) = whole(doc, cache, &self.sprites, &self.input)?;
        Ok(Prepared { input, broken, frame: self.frame })
    }

    /// Whether its particles at its frame need no step: the document thread, which never steps a block (ruling G-31
    /// item 7), asks before it draws one.
    pub(crate) fn ready(&self, doc: &Document, cache: &SharedCache) -> Result<bool, CommandError> {
        let (input, _) = whole(doc, cache, &self.sprites, &self.input)?;
        let runs = Arc::clone(&crate::planar::lock(cache).runs);
        let ready = crate::runs::lock(&runs).ready(&input, self.frame);
        Ok(ready)
    }
}

/// How many particles a block has at a frame, where its state there is kept.
///
/// # Errors
/// As [`whole`].
pub(crate) fn count_kept(
    doc: &Document,
    cache: &SharedCache,
    sprites: &Sprites,
    input: &Arc<engine::Block>,
    frame: i32,
) -> Result<Option<usize>, CommandError> {
    let (input, _) = whole(doc, cache, sprites, input)?;
    let runs = Arc::clone(&crate::planar::lock(cache).runs);
    let count = crate::runs::lock(&runs).count(&input, frame);
    Ok(count)
}

/// What a block's simulation depends on, a shatter's pieces included.
fn whole(
    doc: &Document,
    cache: &SharedCache,
    sprites: &Sprites,
    input: &Arc<engine::Block>,
) -> Result<(Arc<engine::Block>, Option<Broken>), CommandError> {
    let Some(b) = broken(doc, cache, sprites, input)? else { return Ok((Arc::clone(input), None)) };
    let (middle, scale) = (input.middle(), input.at(input.start).scale / 100.0);
    let at = |p: &Piece| [middle[0] + p.centre.x * scale, middle[1] + p.centre.y * scale, middle[2]];
    let pieces = b.pieces.iter().map(at).collect();
    Ok((Arc::new(engine::Block { pieces, ..(**input).clone() }), Some(b)))
}

/// What a shatter breaks and into what (06 §3.8.6): the first drawing attached, into the closed shapes of the second, or
/// into cells where there is none; without drawings, a picture of the block's set that its seed chooses. `None` for
/// every other type.
pub(crate) fn broken(
    doc: &Document,
    cache: &SharedCache,
    sprites: &Sprites,
    input: &engine::Block,
) -> Result<Option<Broken>, CommandError> {
    if input.kind.ty() != ParticleType::Shatter {
        return Ok(None);
    }
    let drawing = |d: &Id| doc.drawing_shared(d);
    let (picture, rings): (u32, Vec<Vec<Vec<P>>>) = match sprites {
        Sprites::Set(set) => {
            let picture = Rng::birth(input.seed, input.index, BLOCK_STREAM, 1).below(input.variants);
            (picture, cells(set.items(usize::try_from(picture).unwrap_or(usize::MAX)).1, input))
        }
        Sprites::Drawings(drawings) => {
            let rings = match &**drawings {
                [_, shapes, ..] => {
                    let mut rings = Vec::new();
                    for layer in drawing(shapes).map_or_else(|| Ok(Vec::new()), |d| drawing_zones(cache, d))? {
                        rings.extend((0..layer.map.zones.len()).map(|z| layer.map.zone_rings(z)));
                    }
                    rings
                }
                [only] => drawing(only)
                    .map_or(Ok(None), |d| crate::fonts_gate::drawing_bounds(d, false))?
                    .map_or_else(Vec::new, |bounds| cells(bounds, input)),
                [] => Vec::new(),
            };
            (0, rings)
        }
    };
    let mut pieces: Vec<Piece> = rings
        .into_iter()
        .filter_map(|rings| {
            let outer: Vec<[f64; 2]> = rings.first()?.iter().map(|p| [p.x, p.y]).collect();
            let ([x, y], area) = tt_fx::shatter::centre(&outer);
            (area > 0.0).then_some(Piece { rings, centre: P { x, y } })
        })
        .collect();
    let far = |p: &Piece| p.centre.x * p.centre.x + p.centre.y * p.centre.y;
    pieces.sort_by(|a, b| far(a).total_cmp(&far(b)));
    Ok(Some(Broken { picture, pieces }))
}

/// As many cells of a picture's box as the block may hold pieces.
fn cells(bounds: Rect, input: &engine::Block) -> Vec<Vec<Vec<P>>> {
    let (min, max) = ([bounds.min_x, bounds.min_y], [bounds.max_x, bounds.max_y]);
    tt_fx::shatter::cells(min, max, [0.0; 2], input.max_particles, input.seed, input.index)
        .into_iter()
        .map(|cell| vec![cell.into_iter().map(|[x, y]| P { x, y }).collect()])
        .collect()
}

impl Piece {
    /// Its outline as the renderer's path.
    pub(crate) fn outline(&self) -> Vec<El> {
        let mut out = Vec::new();
        for ring in &self.rings {
            for (i, p) in ring.iter().enumerate() {
                out.push(if i == 0 { El::MoveTo(p.x, p.y) } else { El::LineTo(p.x, p.y) });
            }
            out.push(El::Close);
        }
        out
    }
}

/// The pictures of a block's sprites as the document has them, about their own origins.
pub(crate) fn pictures(
    b: &mut Builder<'_>,
    doc: &Document,
    cache: &SharedCache,
    sprites: &Sprites,
) -> Result<Vec<Vec<Item>>, CommandError> {
    match sprites {
        Sprites::Set(set) => set.variants.iter().map(|v| b.sprite(set, v)).collect(),
        Sprites::Drawings(drawings) => drawings
            .iter()
            .map(|d| {
                let Some(d) = doc.drawing_shared(d) else { return Ok(Vec::new()) };
                let zones = drawing_zones(cache, d)?;
                b.drawing(d, &zones.into_iter().map(|lz| (lz.layer.id.clone(), lz)).collect())?;
                Ok(b.take_items())
            })
            .collect(),
    }
}

/// What the places of a block show: its sprites' pictures, or the pieces of the one that breaks.
pub(crate) fn variants(pictures: Vec<Vec<Item>>, broken: Option<&Broken>) -> Vec<Variant> {
    let Some(b) = broken else { return pictures.into_iter().map(Variant::from).collect() };
    let picture = usize::try_from(b.picture).ok().and_then(|i| pictures.get(i)).map_or(&[][..], Vec::as_slice);
    b.pieces.iter().map(|p| Variant::piece(picture, p.outline())).collect()
}

/// The particles back to front (06 §3.8.7) with the matrix of each, its sprite's plane → the scene: farther first, equal
/// depths in the order of their births. `world` is the effect's.
pub(crate) fn ordered<'p>(places: &'p [Place], world: &Mat4) -> Vec<(&'p Place, Mat4)> {
    let mut out: Vec<(f64, &Place, Mat4)> = places
        .iter()
        .map(|p| {
            let [x, y, z] = in_fields(p.pos);
            let m =
                world.mul(&Mat4::translate(x, y, z)).mul(&Mat4::rotate(p.rotation)).mul(&Mat4::scale(p.size, p.size));
            // The two zeros are one depth.
            (m.translation()[2] + 0.0, p, m)
        })
        .collect();
    out.sort_by(|(az, a, _), (bz, b, _)| az.total_cmp(bz).then(a.order.cmp(&b.order)));
    out.into_iter().map(|(_, p, m)| (p, m)).collect()
}

/// Where the particles are drawn, back to front.
pub(crate) fn stamps(of: &Stepped, world: &Mat4, view: &CameraView) -> Vec<Stamp> {
    placed(of, world, view).into_iter().map(|(p, _)| p).collect()
}

/// Where the particles are drawn, back to front, and the place of each in the scene.
pub(crate) fn placed(of: &Stepped, world: &Mat4, view: &CameraView) -> Vec<(Stamp, [f64; 3])> {
    let pieces = of.broken.as_ref().map(|b| &b.pieces);
    ordered(&of.places, world)
        .into_iter()
        .filter_map(|(p, m)| {
            let mut to_pixel = plane_to_pixel(view, &m)?;
            if let Some(pieces) = pieces {
                // A piece keeps its picture's units and turns about its own middle.
                let c = pieces.get(usize::try_from(p.variant).ok()?)?.centre;
                to_pixel = to_pixel.then_after(&Affine([1.0, 0.0, 0.0, 1.0, -c.x, -c.y]));
            }
            let transform = to_pixel.0;
            let drawn = transform.iter().all(|v| v.is_finite()) && p.alpha > 0.0;
            let stamp = Stamp { transform, variant: p.variant, alpha: p.alpha.min(1.0) as f32 };
            drawn.then(|| (stamp, m.translation()))
        })
        .collect()
}

/// A block's sky (06 §3.8.3): its colours at the frame's top and bottom.
pub(crate) const fn sky(b: ParticleBackground) -> Option<[[u8; 4]; 2]> {
    match b {
        ParticleBackground::Transparent => None,
        ParticleBackground::DarkSkyGradient => Some([[10, 16, 38, 255], [58, 78, 122, 255]]),
        ParticleBackground::LightSkyGradient => Some([[86, 160, 226, 255], [214, 236, 250, 255]]),
    }
}

/// The background of a block: a vertical gradient over the frame, `width x height` output pixels. It goes on past the
/// frame's edges, so a blur over it has something to take in there.
pub(crate) fn background(b: ParticleBackground, (width, height): (u32, u32)) -> Option<Item> {
    let [top, bottom] = sky(b)?;
    let (w, h) = (f64::from(width), f64::from(height));
    let past = w.max(h);
    let (x0, y0, x1, y1) = (-past, -past, w + past, h + past);
    Some(Item::Fill {
        path: vec![El::MoveTo(x0, y0), El::LineTo(x1, y0), El::LineTo(x1, y1), El::LineTo(x0, y1), El::Close],
        rule: Rule::NonZero,
        paint: Paint::Linear { stops: vec![(0.0, top), (1.0, bottom)], unit_to_pixel: [0.0, h, 1.0, 0.0, 0.0, 0.0] },
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::commands::fx_blocks::Block as Stored;

    /// G-56 item 4: frames where nothing changes hold one set of values, and every frame has its own all the same.
    #[test]
    fn values_that_hold_are_held_once() {
        let kind = Kind::new(ParticleType::Snow, None).unwrap();
        let id = tt_model::IdGenerator::seeded(1, 1).next(tt_model::ObjectType::ParticleBlock).unwrap();
        for (keys, sets) in [
            (vec![(1, 40.0), (100_000, 40.0)], 1),
            (vec![(1, 40.0), (50_000, 40.0), (50_010, 90.0), (100_000, 90.0)], 11),
            (vec![(7, 10.0), (12, 60.0)], 6),
        ] {
            let mut b = Stored::new(id.clone(), kind, 0, 1, 100_000);
            let keyframes = serde_json::from_value(json!(
                keys.iter().map(|(f, v)| json!({ "frame": f, "value": v })).collect::<Vec<_>>()
            ))
            .unwrap();
            let scale = DynamicParam::Keyframes { keyframes };
            let of = |f: i32| value_at(&scale, f64::from(f));
            let wanted: Vec<f64> = [-5, 1, 7, 9, 12, 13, 50_000, 50_004, 50_010, 99_999].map(of).into();
            b.dynamic.insert("scale".into(), scale);
            let made = input(&b, kind, 0, 3);
            assert_eq!(made.values.len(), sets, "{keys:?}");
            let got = [-5, 1, 7, 9, 12, 13, 50_000, 50_004, 50_010, 99_999].map(|f| made.at(f).scale);
            assert_eq!(got.to_vec(), wanted, "{keys:?}");
        }
    }

    /// 06 §3.8.7: equal depths keep the order of the births, over all groups (G-56 item 3). A starting age, a group and
    /// the sign of a zero say nothing about it.
    #[test]
    fn equal_depths_are_drawn_in_the_order_of_their_births() {
        for (ty, variant) in [
            (ParticleType::Explosion, Some("blast")),
            (ParticleType::Explosion, Some("fireworks")),
            (ParticleType::Magic, Some("glitter")),
            (ParticleType::Splash, None),
            (ParticleType::Celestial, Some("meteorRain")),
        ] {
            let kind = Kind::new(ty, variant).unwrap();
            let id = tt_model::IdGenerator::seeded(1, 1).next(tt_model::ObjectType::ParticleBlock).unwrap();
            let mut b = input(&Stored::new(id, kind, 0, 1, 24), kind, 0, 3);
            b.area[2] = 0.0;
            let still = |v: &Values| Values { speed_min: 0.0, speed_max: 0.0, direction: [0.0; 3], ..*v };
            b.values = b.values.iter().map(still).collect();
            let mut run = engine::Simulation::new(Arc::new(b));
            let mut born: BTreeMap<(u32, u64), i64> = BTreeMap::new();
            for _ in 0..24 {
                run.step();
                for p in run.places() {
                    born.entry((p.group, p.number)).or_insert(run.frame());
                }
            }
            for world in [Mat4::IDENTITY, Mat4::scale(1.0, -1.0), Mat4::translate(0.0, 0.0, -0.0)] {
                let places = run.places();
                let drawn = ordered(&places, &world);
                // The frame of a birth, then the group: the order in which a step bears.
                let key = |(p, m): &(&Place, Mat4)| (m.translation()[2], born[&(p.group, p.number)], p.group, p.number);
                assert!(drawn.len() > 2, "{ty:?}: {}", drawn.len());
                for pair in drawn.windows(2) {
                    let (a, b) = (key(&pair[0]), key(&pair[1]));
                    assert!(a < b, "{ty:?} {variant:?}: {a:?} before {b:?}");
                }
            }
        }
        let place = |order: u64, z: f64, age: u32| Place {
            group: 0,
            number: order,
            order,
            pos: [0.0, 0.0, z],
            vel: [0.0; 3],
            size: 1.0,
            rotation: 0.0,
            alpha: 1.0,
            age,
            variant: 0,
        };
        let two = [place(1, -0.0, 9), place(0, 0.0, 2), place(2, -5.0, 0)];
        let order: Vec<u64> = ordered(&two, &Mat4::IDENTITY).iter().map(|(p, _)| p.order).collect();
        assert_eq!(order, [2, 0, 1], "farther first, the zeros one depth");
    }
}
