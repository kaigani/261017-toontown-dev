//! Effects in a frame's render list (06 §2.4, §3, §6.2; M7 C7.2a, design note `reviews/M7-design-render-pipeline.md`
//! §3, §5, §6): the effects' values at a frame, and the tree of scopes the compositor draws from.
//!
//! A scene's elements are walked once, each effect changing what its sub-tree made, inside out:
//! - Colour Transform: each drawable's transform, or a flatten scope;
//! - Clipping: a clip scope with the mask sub-tree beside the content;
//! - Blur: a blur scope;
//! - Drop Shadow: a silhouette scope of the sub-tree's copy, directly behind it;
//! - Shake: the sub-tree moved.
//!
//! Outside its span an effect does nothing, but what stands under its parameter elements is never content.

use tt_anim::camera::CameraView;
use tt_anim::eval::Evaluator;
use tt_anim::matrix::Mat4;
use tt_anim::node::NodeData;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::effect::{
    AxesTransform, BlurParams, ClippingParams, ColourTransformParams, DropShadowParams, ParentColourTransformMode,
    ShakeAxis, ShakeParams,
};
use tt_model::entities::element::{Element, ElementType, ParamSlot};
use tt_registry::CommandError;
use tt_render::scope::ColourTransform;
use tt_vector::geom::{Affine, Rect};

use super::anim_common::eval_error;
use super::render_list::{DEPTH_TIE, moved_by};
use super::render_skin::SkinPlacement;
use crate::particles::Swarm;

/// What an effect does to its sub-tree at a frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Look {
    /// 06 §3.2.
    Colour { transform: ColourTransform, flatten: bool },
    /// 06 §3.3.
    Clip { inverted: bool },
    /// 06 §3.4.
    Shadow(DropShadowParams),
    /// 06 §3.5; the radius in pixels of the scene's output size.
    Blur { radius: f64, angle: Option<f64> },
    /// 06 §3.6; fields, in the effect's own space.
    Shake([f64; 3]),
    /// Nothing to the elements under it: a particle effect only adds to them (06 §3.8.1).
    Plain,
}

/// Whether effect `e` acts at scene frame `frame` (06 §2.6).
pub(crate) fn in_span(e: &Element, frame: f64) -> bool {
    let start = f64::from(e.start().unwrap_or(1));
    let end = start + f64::from(e.duration().unwrap_or(1).max(1));
    (start..end).contains(&frame)
}

/// An effect's typed parameters (validated when they were stored).
pub(crate) fn params<P: serde::de::DeserializeOwned + Default>(e: &Element) -> P {
    let stored = e.params().clone().unwrap_or_default();
    serde_json::from_value(serde_json::Value::Object(stored)).unwrap_or_default()
}

/// An animatable parameter at cycle frame `t`: its curve held to the parameter's range, or its constant.
pub(crate) fn value(data: &NodeData, name: &str, constant: f64, t: f64, (low, high): (f64, f64)) -> f64 {
    data.curve_at(name, t).map_or(constant, |v| v.clamp(low, high))
}

/// What effect `e` does at scene frame `frame` (held to its span, so its values can be read outside it too).
///
/// # Errors
/// The evaluator's typed refusals.
pub(crate) fn look(ev: &mut Evaluator<'_, CommandError>, e: &Element, frame: f64) -> Result<Look, CommandError> {
    let data = ev.node(e.id()).map_err(eval_error)?;
    let (t, _) = data.bar.cycle_frame(data.bar.local(frame));
    Ok(match e.element_type() {
        ElementType::ColourTransform => {
            let p: ColourTransformParams = params(e);
            let mult = |n, v| value(data, n, v, t, (0.0, 1.0));
            let add = |n, v| value(data, n, f64::from(v), t, (-255.0, 255.0));
            Look::Colour {
                transform: ColourTransform {
                    mult: [
                        mult("multRed", p.mult_red),
                        mult("multGreen", p.mult_green),
                        mult("multBlue", p.mult_blue),
                        mult("multAlpha", p.mult_alpha),
                    ],
                    add: [
                        add("addRed", p.add_red),
                        add("addGreen", p.add_green),
                        add("addBlue", p.add_blue),
                        add("addAlpha", p.add_alpha),
                    ],
                },
                flatten: p.flatten,
            }
        }
        ElementType::Clipping => Look::Clip { inverted: params::<ClippingParams>(e).inverted },
        ElementType::DropShadow => Look::Shadow(params(e)),
        ElementType::Blur => {
            let p: BlurParams = params(e);
            let angle = value(data, "angle", p.angle, t, (0.0, 360.0));
            Look::Blur { radius: value(data, "radius", p.radius, t, (0.0, 100.0)), angle: (!p.radial).then_some(angle) }
        }
        ElementType::Shake => Look::Shake(shake(data, &params(e), t)),
        _ => Look::Plain,
    })
}

/// A Shake's displacement at cycle frame `t` along the axes it moves (06 §3.6).
pub(crate) fn shake(data: &NodeData, p: &ShakeParams, t: f64) -> [f64; 3] {
    let keys = data.curves.get("amplitude").into_iter().flat_map(|c| c.keys.iter().map(|k| k.frame));
    let impulse = tt_anim::shake::impulse(t, keys, |f| value(data, "amplitude", p.amplitude, f, (0.0, 100.0)));
    let d = tt_anim::shake::displacement(t, impulse, f64::from(p.wave_time.max(1)), p.decay_half_life_frames);
    let on = match p.axis {
        ShakeAxis::X => [1.0, 0.0, 0.0],
        ShakeAxis::Y => [0.0, 1.0, 0.0],
        ShakeAxis::Xy => [1.0, 1.0, 0.0],
        ShakeAxis::Z => [0.0, 0.0, 1.0],
        ShakeAxis::Xyz => [1.0, 1.0, 1.0],
    };
    [d[0] * on[0], d[1] * on[1], d[2] * on[2]]
}

/// A displacement in the space of a node with world matrix `world`, as one in the scene's.
pub(crate) fn turned(world: &Mat4, d: [f64; 3]) -> [f64; 3] {
    let (o, p) = (world.translation(), world.apply(d));
    [p[0] - o[0], p[1] - o[1], p[2] - o[2]]
}

/// How far the Shakes above node `id` displace it at scene frame `frame` (fields, the scene's space): what the walk of
/// the render list adds to it on its way down.
///
/// # Errors
/// The evaluator's typed refusals.
pub(crate) fn shift_above(
    doc: &Document,
    ev: &mut Evaluator<'_, CommandError>,
    id: &Id,
    frame: f64,
) -> Result<[f64; 3], CommandError> {
    let mut shift = [0.0; 3];
    let mut below = id.clone();
    for above in super::anim_bone::ancestors(doc, id).unwrap_or_default() {
        // A parameter element (a mask, sprites) is not content: its effect does not move it.
        let parameter =
            doc.element(&below).is_some_and(|e| matches!(e.slot(), Some(ParamSlot::Mask | ParamSlot::Sprites)));
        if let Some(e) = doc.element(&above)
            && *e.element_type() == ElementType::Shake
            && !parameter
            && in_span(e, frame)
            && let Look::Shake(d) = look(ev, e, frame)?
        {
            let d = turned(&ev.world(&above, frame).map_err(eval_error)?, d);
            shift = [shift[0] + d[0], shift[1] + d[1], shift[2] + d[2]];
        }
        below = above;
    }
    Ok(shift)
}

/// The view a frame `width x height` pixels large is drawn through: the camera where it stands, moved by the Shakes
/// above it (06 §2.4, §3.6) unless `effects` are off. Everything that reads the picture's projection reads it here;
/// the evaluator's own camera is where it stands without them, which its handles, its path and the read-backs show.
///
/// # Errors
/// The evaluator's typed refusals.
pub(crate) fn picture_camera(
    doc: &Document,
    ev: &mut Evaluator<'_, CommandError>,
    camera: &Id,
    frame: f64,
    effects: bool,
    (width, height): (u32, u32),
) -> Result<CameraView, CommandError> {
    let still = ev.camera(camera, frame).map_err(eval_error)?;
    let world = ev.world(camera, frame).map_err(eval_error)?;
    let shift = if effects { shift_above(doc, ev, camera, frame)? } else { [0.0; 3] };
    Ok(CameraView::new(&moved_by(&world, shift), still.fov, f64::from(width), f64::from(height)))
}

/// [`picture_camera`] of a whole output picture: what a point of the scene's output pixel is asked of (05 line 70).
///
/// # Errors
/// The evaluator's typed refusals.
pub(crate) fn output_camera(
    doc: &Document,
    ev: &mut Evaluator<'_, CommandError>,
    camera: &Id,
    frame: f64,
) -> Result<CameraView, CommandError> {
    let still = ev.camera(camera, frame).map_err(eval_error)?;
    picture_camera(doc, ev, camera, frame, true, (still.width as u32, still.height as u32))
}

/// A shadow transform (fields, the effect's own space) as a map of the scene, for an effect with world matrix `world`;
/// `None` when it flattens the shadow to a line or a point.
pub(crate) fn shadow_map(world: &Mat4, t: &AxesTransform) -> Option<Mat4> {
    let mut m = Mat4::IDENTITY;
    for (at, v) in
        [(0, t.x_axis.x), (1, t.y_axis.x), (3, t.origin.x), (4, t.x_axis.y), (5, t.y_axis.y), (7, t.origin.y)]
    {
        if let Some(c) = m.0.get_mut(at) {
            *c = v;
        }
    }
    if t.x_axis.x * t.y_axis.y - t.x_axis.y * t.y_axis.x == 0.0 {
        return None;
    }
    world.inverse().map(|back| world.mul(&m).mul(&back))
}

/// Where something stands back to front: role tier, world Z, Timeline rank. Ranks are even for elements; a shadow takes
/// the odd one just behind its rearmost element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Key {
    pub tier: u8,
    pub z: f64,
    pub rank: i64,
}

/// One drawing of a content element.
#[derive(Debug, Clone)]
pub(crate) struct Placed {
    /// Which of the list's entries.
    pub entry: usize,
    /// A shadow's copy: the map of the scene applied after the element's own place. `None`: the element itself.
    pub moved: Option<Mat4>,
    /// The colour transforms above it that have no image of their own.
    pub colour: ColourTransform,
    /// Whether it is drawn at all: something visible at the frame, and not left out by an effect.
    pub live: bool,
    /// Only its place is kept ([`super::render_list::Request::stand`]): it has nothing to draw.
    pub vacant: bool,
    /// Colour transforms above it do not reach it (06 §3.4 `shadowOnly`).
    pub fixed: bool,
    pub key: Key,
    /// Where a shadow's copy is drawn (the element itself: as its entry says).
    pub to_pixel: Option<Affine>,
    pub skin: Option<SkinPlacement>,
}

/// What a scope does.
#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Clip {
        mask: Vec<Draw>,
        inverted: bool,
    },
    Flatten(ColourTransform),
    /// The radius in pixels of the scene's output size.
    Blur {
        radius: f64,
        angle: Option<f64>,
    },
    Shadow {
        colour: [u8; 3],
        opacity: u8,
    },
}

/// A compositing scope.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    pub effect: Id,
    pub kind: Kind,
    pub draws: Vec<Draw>,
    pub key: Key,
    pub fixed: bool,
}

/// What a frame draws, back to front.
#[derive(Debug, Clone)]
pub(crate) enum Draw {
    One(Box<Placed>),
    /// A particle block, its particles among themselves.
    Particles(Box<Swarm>),
    Scope(Group),
}

impl Draw {
    fn key(&self) -> Key {
        match self {
            Self::One(p) => p.key,
            Self::Particles(s) => s.key,
            Self::Scope(g) => g.key,
        }
    }

    fn fixed(&mut self) -> &mut bool {
        match self {
            Self::One(p) => &mut p.fixed,
            Self::Particles(s) => &mut s.fixed,
            Self::Scope(g) => &mut g.fixed,
        }
    }
}

/// Visits every [`Placed`] of `draws`, masks and shadows included.
pub(crate) fn each(draws: &mut [Draw], f: &mut dyn FnMut(&mut Placed)) {
    for d in draws {
        match d {
            Draw::One(p) => f(p),
            Draw::Particles(_) => {}
            Draw::Scope(g) => {
                if let Kind::Clip { mask, .. } = &mut g.kind {
                    each(mask, f);
                }
                each(&mut g.draws, f);
            }
        }
    }
}

/// Visits every particle block of `draws`, masks and shadows included.
pub(crate) fn swarms(draws: &mut [Draw], f: &mut dyn FnMut(&mut Swarm)) {
    for d in draws {
        match d {
            Draw::One(_) => {}
            Draw::Particles(s) => f(s),
            Draw::Scope(g) => {
                if let Kind::Clip { mask, .. } = &mut g.kind {
                    swarms(mask, f);
                }
                swarms(&mut g.draws, f);
            }
        }
    }
}

/// Sorts back to front (05 §2.8, SI-106, C33-R1-01): by role tier, then by world Z, where a group starts at its smallest
/// Z (the anchor) and takes every following one whose Z is less than [`DEPTH_TIE`] above the anchor; a group is drawn
/// in Timeline order. Grouping from the anchor, not between neighbours, keeps the rule transitive: a long chain of
/// near-equal depths splits where the distance from the group's anchor reaches 1e-6 field. Equal inputs give one order
/// on every platform (a total order on `(tier, z, rank)` first, then a deterministic grouping pass). A scope is one of
/// its neighbours, by its effect's place; what it holds is sorted among itself (SI-257).
pub(crate) fn back_to_front(draws: &mut [Draw]) {
    for d in &mut *draws {
        if let Draw::Scope(g) = d {
            if let Kind::Clip { mask, .. } = &mut g.kind {
                back_to_front(mask);
            }
            back_to_front(&mut g.draws);
        }
    }
    draws.sort_by(|a, b| {
        let (a, b) = (a.key(), b.key());
        a.tier.cmp(&b.tier).then(a.z.total_cmp(&b.z)).then(a.rank.cmp(&b.rank))
    });
    let mut rest = draws;
    while let Some(anchor) = rest.first().map(Draw::key) {
        let n = rest.iter().take_while(|d| d.key().tier == anchor.tier && d.key().z - anchor.z < DEPTH_TIE).count();
        let (group, after) = rest.split_at_mut(n.max(1));
        group.sort_by_key(|d| d.key().rank);
        rest = after;
    }
}

/// Leaves `draws` out of the picture.
pub(crate) fn leave_out(draws: &mut [Draw], mut each_one: impl FnMut(usize)) {
    each(draws, &mut |p| {
        if p.moved.is_none() {
            each_one(p.entry);
        }
        p.live = false;
    });
    swarms(draws, &mut |s| s.live = false);
}

/// Applies an enclosing colour transform without a flatten to each drawable (06 §3.2). A clip only cuts, so the
/// transform goes on to what it holds. A flatten's image takes it with its own, with no clamp between (06 line 301). A
/// blur's and a shadow's image is one drawable: it is transformed as one, by a flatten scope of the transform's effect.
pub(crate) fn tint(draws: &mut [Draw], effect: &Id, t: &ColourTransform) {
    if *t == ColourTransform::IDENTITY {
        return;
    }
    for d in draws {
        if *d.fixed() {
            continue;
        }
        let g = match d {
            Draw::One(p) => {
                p.colour = t.after(&p.colour);
                continue;
            }
            Draw::Particles(s) => {
                s.colour = t.after(&s.colour);
                continue;
            }
            Draw::Scope(g) => g,
        };
        match &mut g.kind {
            Kind::Clip { .. } => tint(&mut g.draws, effect, t),
            Kind::Flatten(own) => *own = t.after(own),
            Kind::Blur { .. } | Kind::Shadow { .. } => {
                let around = Group {
                    effect: effect.clone(),
                    kind: Kind::Flatten(*t),
                    draws: Vec::new(),
                    key: g.key,
                    fixed: false,
                };
                let inner = std::mem::replace(g, around);
                g.draws.push(Draw::Scope(inner));
            }
        }
    }
}

/// How many drawings `draws` holds, masks included.
pub(crate) fn count(draws: &[Draw]) -> u64 {
    draws
        .iter()
        .map(|d| match d {
            Draw::One(_) | Draw::Particles(_) => 1,
            Draw::Scope(g) => {
                let mask = if let Kind::Clip { mask, .. } = &g.kind { count(mask) } else { 0 };
                1 + mask + count(&g.draws)
            }
        })
        .fold(0, u64::saturating_add)
}

/// Drops what is not drawn, and the scopes that hold nothing. A clip keeps an empty mask: it hides everything.
pub(crate) fn prune(draws: &mut Vec<Draw>) {
    draws.retain_mut(|d| match d {
        Draw::One(p) => p.live,
        Draw::Particles(s) => s.live,
        Draw::Scope(g) => {
            if let Kind::Clip { mask, .. } = &mut g.kind {
                prune(mask);
            }
            prune(&mut g.draws);
            !g.draws.is_empty()
        }
    });
}

/// The place just in front of the foremost of what `draws` shows (SI-269).
pub(crate) fn before(draws: &[Draw]) -> Option<Key> {
    let shown = draws.iter().filter(|d| match d {
        Draw::One(p) => p.live,
        Draw::Particles(s) => s.live,
        Draw::Scope(_) => true,
    });
    let front = shown.map(Draw::key).reduce(|a, b| {
        if a.tier != b.tier {
            return if a.tier > b.tier { a } else { b };
        }
        Key { tier: a.tier, z: a.z.max(b.z), rank: a.rank.max(b.rank) }
    })?;
    Some(Key { rank: front.rank.saturating_add(1), ..front })
}

/// The place just behind the rearmost of `draws`.
fn behind(draws: &[Draw]) -> Option<Key> {
    let rear = draws.iter().map(Draw::key).reduce(|a, b| {
        let rank = a.rank.min(b.rank);
        if (b.tier, b.z) < (a.tier, a.z) { Key { rank, ..b } } else { Key { rank, ..a } }
    })?;
    Some(Key { rank: rear.rank - 1, ..rear })
}

/// Adds a Drop Shadow to what its sub-tree drew (06 §3.4): the shadow, a copy through `map` as one colour, directly
/// behind the rearmost element; the elements themselves unless they are hidden. `map` is `None` for a shadow flattened
/// to nothing.
pub(crate) fn shadow(
    mut inside: Vec<Draw>,
    effect: &Id,
    p: &DropShadowParams,
    map: Option<Mat4>,
    hide: impl FnMut(usize),
) -> Vec<Draw> {
    let mut copy = inside.clone();
    prune(&mut copy);
    if p.hide_elements {
        leave_out(&mut inside, hide);
    }
    if p.parent_colour_transform_mode == ParentColourTransformMode::ShadowOnly {
        inside.iter_mut().for_each(|d| *d.fixed() = true);
    }
    if let (Some(key), Some(map)) = (behind(&copy), map) {
        each(&mut copy, &mut |q| q.moved = Some(q.moved.map_or(map, |m| map.mul(&m))));
        swarms(&mut copy, &mut |q| q.moved = Some(q.moved.map_or(map, |m| map.mul(&m))));
        let [r, g, b, _] = p.colour.channels();
        inside.push(Draw::Scope(Group {
            effect: effect.clone(),
            kind: Kind::Shadow { colour: [r, g, b], opacity: u8::try_from(p.opacity.min(100)).unwrap_or(100) },
            draws: copy,
            key,
            fixed: p.parent_colour_transform_mode == ParentColourTransformMode::DrawingsOnly,
        }));
    }
    inside
}

/// Keeps what can be seen in the pixel box `seen`, which a blur widens by its reach; `boxes` gives a drawing's box. Where
/// particles are is known only when they are stepped, so a block of them is kept.
pub(crate) fn cull(draws: &mut Vec<Draw>, seen: Rect, scale: f64, boxes: &mut dyn FnMut(&Placed) -> Option<Rect>) {
    draws.retain_mut(|d| match d {
        Draw::Particles(_) => true,
        Draw::One(p) => boxes(p).is_some_and(|b| {
            !(b.max_x <= seen.min_x || b.min_x >= seen.max_x || b.max_y <= seen.min_y || b.min_y >= seen.max_y)
        }),
        Draw::Scope(g) => {
            let mut wide = seen;
            match &mut g.kind {
                Kind::Clip { mask, .. } => cull(mask, seen, scale, boxes),
                Kind::Blur { radius, angle } => {
                    let (x, y) = tt_render::scope::Kernel::new(*radius * scale, *angle).reach();
                    let (x, y) = (f64::from(x), f64::from(y));
                    wide = Rect {
                        min_x: seen.min_x - x,
                        min_y: seen.min_y - y,
                        max_x: seen.max_x + x,
                        max_y: seen.max_y + y,
                    };
                }
                Kind::Flatten(_) | Kind::Shadow { .. } => {}
            }
            cull(&mut g.draws, wide, scale, boxes);
            !g.draws.is_empty()
        }
    });
}
