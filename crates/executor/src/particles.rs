//! Particle blocks in a frame's picture (06 §3.8, §4; design note reviews/M7-design-particles.md §7, §8; M7 C7.3a): what
//! a render list holds of one, and the renderer's batch made of it.
//!
//! A [`Swarm`] holds the block's inputs alone. Its simulation is stepped where the picture is made, off the document
//! thread, as the rest of the picture is.

use std::collections::BTreeSet;
use std::sync::Arc;

use tt_anim::camera::CameraView;
use tt_anim::matrix::Mat4;
use tt_fx::engine::{self, Place, Simulation, Values};
use tt_fx::types::Kind;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::effect::{DynamicParam, ParticleBackground};
use tt_model::entities::element::{Element, ElementType, ParamSlot};
use tt_model::entities::scene::TreeNode;
use tt_registry::CommandError;
use tt_render::scope::{ColourTransform, Stamp};
use tt_render::{El, Item, Paint, Rule};

use crate::commands::fx_blocks::{Block, Blocks, value_at};
use crate::commands::render_list::plane_to_pixel;
use crate::commands::render_tree::Key;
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
        values: (first..=last).map(at).collect(),
        values_from: i32::try_from(first).unwrap_or(i32::MAX),
    }
}

/// The artwork of block `b` of effect `e`: what is attached to the effect, else the block's set, else its type's.
pub(crate) fn sprites_of(doc: &Document, e: &Element, node: Option<&TreeNode>, b: &Block, kind: Kind) -> Sprites {
    let own = node.map(|n| attached(doc, e, n)).unwrap_or_default();
    if !own.is_empty() {
        return Sprites::Drawings(own.into());
    }
    let named = b.sprites.as_deref().and_then(sprites::set);
    named.or_else(|| sprites::set(sprites::default_set(kind))).map_or_else(|| Sprites::Drawings(Arc::new([])), Sprites::Set)
}

/// The drawings under the effect's `sprites` (06 §3.8.6; design note §7): each distinct one the visible drawing and image
/// elements expose in the effect's span, in Timeline order and then by its first frame. An empty drawing is none.
fn attached(doc: &Document, effect: &Element, node: &TreeNode) -> Vec<Id> {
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
    Some((Arc::new(input(b, kind, index, sprites.count())), sprites))
}

/// The particles of a block at a frame, in birth order.
///
/// # Errors
/// `command.timeout` when the caller no longer waits.
pub(crate) fn places(input: &Arc<engine::Block>, frame: i32) -> Result<Vec<Place>, CommandError> {
    let mut s = Simulation::new(Arc::clone(input));
    if s.run_to(frame, &mut tt_vector::work::cancel_requested).is_err() {
        crate::commands::render::observe_cancel()?;
    }
    Ok(s.places())
}

/// The particles back to front (06 §3.8.7) with the matrix of each, its sprite's plane → the scene: farther first, equal
/// depths in the order of their births. `world` is the effect's.
pub(crate) fn ordered<'p>(places: &'p [Place], world: &Mat4) -> Vec<(&'p Place, Mat4)> {
    let mut out: Vec<(f64, &Place, Mat4)> = places
        .iter()
        .map(|p| {
            let [x, y, z] = in_fields(p.pos);
            let m = world.mul(&Mat4::translate(x, y, z)).mul(&Mat4::rotate(p.rotation)).mul(&Mat4::scale(p.size, p.size));
            (m.translation()[2], p, m)
        })
        .collect();
    out.sort_by(|(az, a, _), (bz, b, _)| {
        az.total_cmp(bz).then(b.age.cmp(&a.age)).then(a.group.cmp(&b.group)).then(a.number.cmp(&b.number))
    });
    out.into_iter().map(|(_, p, m)| (p, m)).collect()
}

/// Where the particles are drawn, back to front.
pub(crate) fn stamps(places: &[Place], world: &Mat4, view: &CameraView) -> Vec<Stamp> {
    ordered(places, world)
        .into_iter()
        .filter_map(|(p, m)| {
            let transform = plane_to_pixel(view, &m)?.0;
            let drawn = transform.iter().all(|v| v.is_finite()) && p.alpha > 0.0;
            drawn.then_some(Stamp { transform, variant: p.variant, alpha: p.alpha.min(1.0) as f32 })
        })
        .collect()
}

/// The background of a block (06 §3.8.3): a vertical gradient over the frame, `width x height` output pixels. It goes on
/// past the frame's edges, so a blur over it has something to take in there.
pub(crate) fn background(b: ParticleBackground, (width, height): (u32, u32)) -> Option<Item> {
    let (top, bottom) = match b {
        ParticleBackground::Transparent => return None,
        ParticleBackground::DarkSkyGradient => ([10, 16, 38, 255], [58, 78, 122, 255]),
        ParticleBackground::LightSkyGradient => ([86, 160, 226, 255], [214, 236, 250, 255]),
    };
    let (w, h) = (f64::from(width), f64::from(height));
    let past = w.max(h);
    let (x0, y0, x1, y1) = (-past, -past, w + past, h + past);
    Some(Item::Fill {
        path: vec![El::MoveTo(x0, y0), El::LineTo(x1, y0), El::LineTo(x1, y1), El::LineTo(x0, y1), El::Close],
        rule: Rule::NonZero,
        paint: Paint::Linear { stops: vec![(0.0, top), (1.0, bottom)], unit_to_pixel: [0.0, h, 1.0, 0.0, 0.0, 0.0] },
    })
}
