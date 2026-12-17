//! The Camera view's picture with effects (`docs/canvas-format.md` §24, §25; M7 C7.2b and C7.3b, design note
//! `reviews/M7-design-effects-window.md` §7.2): the scene answer's `draws`, written from the tree the final renderer
//! draws, before anything outside the camera's frame is dropped from it (the view shows the table around the frame).

use std::collections::{BTreeMap, BTreeSet};

use tt_anim::matrix::Mat4;
use tt_model::entities::effect::AxesTransform;
use tt_render::scope::ColourTransform;

use crate::camera_view::{apply, compose, invert};
use crate::commands::render_list::{Entry, RenderList, Verdict, plane_to_pixel};
use crate::commands::render_tree::{Draw, Kind, Placed};
use crate::shell::Point;

/// The most draws and scopes an answer holds; past it the view shows the scene as [`DrawsLimit`] says.
pub const MAX_DRAWS: usize = 65_536;
/// The deepest nesting of scopes, the final renderer's.
pub const MAX_NESTING: usize = tt_render::scope::MAX_NESTING;

/// One part of the picture, back to front: an entry, or a scope.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum SceneDraw {
    /// An entry drawn in place, or a shadow's copy of one.
    Entry(SceneDrawn),
    /// Where the current drawing stands while it has nothing to draw.
    Stand(SceneStand),
    /// A particle block at the frame, or a shadow's copy of it (form 1.12).
    Particles(SceneSwarm),
    /// Parts drawn as one image that an effect changes.
    Scope(SceneScope),
}

/// One drawing of an entry.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneDrawn {
    /// Which of `entries`.
    pub entry: usize,
    /// A shadow's copy: the shadows it goes through, the innermost first; absent for the entry itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub copy: Vec<SceneCopy>,
    /// The colour transforms above it that have no image of their own, as one; absent when it changes nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<SceneColour>,
}

/// The place of the current drawing at a frame where it is empty, or has no drawing yet (ruling G-46 item 2): nothing is
/// drawn there but the ink a tool holds on it, which goes through the effects above as the first stroke will.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneStand {
    /// Always true.
    pub current: bool,
    /// As [`SceneDrawn::copy`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub copy: Vec<SceneCopy>,
    /// As [`SceneDrawn::colour`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<SceneColour>,
}

/// The particles of a block (§25.1).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneSwarm {
    /// The block, and what its places and its sprites are asked for by.
    pub particles: crate::particle_view::SceneParticles,
    /// As [`SceneDrawn::copy`], each plane at the depth of the particle effect's origin. The places have gone through
    /// the shadows already.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub copy: Vec<SceneCopy>,
    /// As [`SceneDrawn::colour`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<SceneColour>,
}

/// A shadow that a copy goes through.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SceneCopy {
    /// The Drop Shadow: a `shadowPass` around the copy.
    pub effect_id: String,
    /// The effect's own space in fields, at the copied element's depth → camera output pixels. The copy is drawn through
    /// `plane × matrix × plane^-1` after the entry's own matrix, `matrix` being the pass's.
    pub plane: [f64; 6],
}

/// A colour transform: `c × mult + add` on the straight colour, 0-255; red, green, blue, alpha.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct SceneColour {
    /// 0 to 1.
    pub mult: [f64; 4],
    /// -255 to 255.
    pub add: [f64; 4],
}

impl SceneColour {
    /// `t` with its additions held to ±255, which changes no result: a channel is within 0-255 before the addition and
    /// held to it after.
    fn of(t: &ColourTransform) -> Self {
        Self { mult: t.mult.map(|m| m.clamp(0.0, 1.0)), add: t.add.map(|a| a.clamp(-255.0, 255.0)) }
    }
}

/// Parts drawn as one image that an effect changes.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "scope", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SceneScope {
    /// Keeps the image where the mask covers it, in proportion to the mask's alpha; inverted: where it does not.
    Clip {
        /// The Clipping.
        effect_id: String,
        /// Keeps what the mask leaves out.
        inverted: bool,
        /// What shapes the clip.
        mask: Vec<SceneDraw>,
        /// What is clipped.
        draws: Vec<SceneDraw>,
    },
    /// Transforms the image's colours as one picture.
    Flatten {
        /// The Colour Transform.
        effect_id: String,
        /// Its transform.
        colour: SceneColour,
        /// What it flattens.
        draws: Vec<SceneDraw>,
    },
    /// Blurs the image.
    Blur {
        /// The Blur.
        effect_id: String,
        /// In camera output pixels, 0 to 100.
        radius: f64,
        /// Along one line only: degrees, 0 = east, counter-clockwise. Absent: in all directions.
        #[serde(skip_serializing_if = "Option::is_none")]
        angle: Option<f64>,
        /// What it blurs.
        draws: Vec<SceneDraw>,
    },
    /// One colour in the image's shape.
    ShadowPass {
        /// The Drop Shadow.
        effect_id: String,
        /// The shadow's transform in the effect's own space, fields.
        matrix: [f64; 6],
        /// Its colour.
        rgb: [u8; 3],
        /// 0 to 1.
        opacity: f64,
        /// The copies: each names this shadow in its `copy`.
        draws: Vec<SceneDraw>,
    },
}

/// Why an answer with effects acting has no `draws`: the final renderer refuses such a scene too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum DrawsLimit {
    /// Scopes nested deeper than [`MAX_NESTING`].
    EffectNesting,
    /// More than [`MAX_DRAWS`].
    Draws,
}

/// The tree a view draws.
#[derive(Debug, Clone)]
pub(crate) struct Shown {
    /// Back to front, what is hidden or left out still in it (`live` says so).
    pub draws: Vec<Draw>,
    /// Each Drop Shadow acting: its world matrix and its transform.
    pub shadows: BTreeMap<tt_model::Id, (Mat4, AxesTransform)>,
}

impl Shown {
    /// The tree, when the picture needs one: some scope, a colour transform or a particle block. A shake only moves
    /// elements.
    pub(crate) fn of(draws: &[Draw], shadows: BTreeMap<tt_model::Id, (Mat4, AxesTransform)>) -> Option<Self> {
        let needed = draws.iter().any(|d| match d {
            Draw::One(p) => p.colour != ColourTransform::IDENTITY,
            Draw::Particles(s) => s.live,
            Draw::Scope(_) => true,
        });
        needed.then(|| Self { draws: draws.to_vec(), shadows })
    }

    /// The list entries a mask or a shadow's copy draws, or the picture itself.
    pub(crate) fn used(&self) -> BTreeSet<usize> {
        fn walk(draws: &[Draw], out: &mut BTreeSet<usize>) {
            for d in draws {
                match d {
                    Draw::One(p) if p.live && !p.vacant => {
                        out.insert(p.entry);
                    }
                    Draw::One(_) | Draw::Particles(_) => {}
                    Draw::Scope(g) => {
                        if let Kind::Clip { mask, .. } = &g.kind {
                            walk(mask, out);
                        }
                        walk(&g.draws, out);
                    }
                }
            }
        }
        let mut out = BTreeSet::new();
        walk(&self.draws, &mut out);
        out
    }
}

/// Puts the parts of `draws` that hold a drawing `current` accepts after the others, each whole: a drawing in a clip
/// comes forward with its clip, and one with a shadow with its shadow (02 §10.5 "current drawing on top").
pub(crate) fn bring_forward(draws: &mut Vec<Draw>, current: &dyn Fn(usize) -> bool) {
    fn holds(d: &Draw, current: &dyn Fn(usize) -> bool) -> bool {
        match d {
            Draw::One(p) => current(p.entry),
            Draw::Particles(_) => false,
            Draw::Scope(g) => {
                g.draws.iter().any(|d| holds(d, current))
                    || matches!(&g.kind, Kind::Clip { mask, .. } if mask.iter().any(|d| holds(d, current)))
            }
        }
    }
    let (front, back) = std::mem::take(draws).into_iter().partition(|d| holds(d, current));
    *draws = back;
    draws.extend::<Vec<Draw>>(front);
}

/// The answer's `draws`, and which entries are drawn as themselves (the others only shape a clip or cast a shadow).
/// `entries` gives a list entry's place in the answer; `particles` writes the blocks' draws.
///
/// # Errors
/// [`DrawsLimit`].
pub(crate) fn draws(
    list: &RenderList,
    shown: &Shown,
    entries: &BTreeMap<usize, usize>,
    particles: &mut crate::particle_view::Writer<'_>,
) -> Result<(Vec<SceneDraw>, BTreeSet<usize>), DrawsLimit> {
    let mut w = Writer { list, shown, entries, particles, plain: BTreeSet::new(), count: 0 };
    let draws = w.nodes(&shown.draws, &mut Vec::new(), Place { depth: 0, mask: false })?;
    Ok((draws, w.plain))
}

#[derive(Clone, Copy)]
struct Place {
    depth: usize,
    mask: bool,
}

struct Writer<'a, 'p> {
    list: &'a RenderList,
    shown: &'a Shown,
    entries: &'a BTreeMap<usize, usize>,
    particles: &'a mut crate::particle_view::Writer<'p>,
    plain: BTreeSet<usize>,
    count: usize,
}

impl Writer<'_, '_> {
    /// `around` are the shadows around these parts, the outermost first.
    fn nodes<'d>(
        &mut self,
        draws: &'d [Draw],
        around: &mut Vec<&'d tt_model::Id>,
        place: Place,
    ) -> Result<Vec<SceneDraw>, DrawsLimit> {
        let mut out = Vec::new();
        for d in draws {
            let made = match d {
                Draw::One(p) => self.one(p, around, place),
                Draw::Particles(s) => self.swarm(s, around, place),
                Draw::Scope(g) => {
                    let place = Place { depth: place.depth + 1, ..place };
                    let shadow = matches!(g.kind, Kind::Shadow { .. });
                    if shadow {
                        around.push(&g.effect);
                    }
                    let inside = self.nodes(&g.draws, around, place);
                    if shadow {
                        around.pop();
                    }
                    let inside = inside?;
                    // As the renderer's list: a scope that holds nothing is not in the picture.
                    if inside.is_empty() {
                        continue;
                    }
                    if place.depth > MAX_NESTING {
                        return Err(DrawsLimit::EffectNesting);
                    }
                    self.scope(g, inside, around, place)?.map(SceneDraw::Scope)
                }
            };
            let Some(made) = made else { continue };
            self.count += 1;
            if self.count > MAX_DRAWS {
                return Err(DrawsLimit::Draws);
            }
            out.push(made);
        }
        Ok(out)
    }

    fn scope<'d>(
        &mut self,
        g: &'d crate::commands::render_tree::Group,
        draws: Vec<SceneDraw>,
        around: &mut Vec<&'d tt_model::Id>,
        place: Place,
    ) -> Result<Option<SceneScope>, DrawsLimit> {
        let effect_id = g.effect.as_str().to_owned();
        Ok(Some(match &g.kind {
            Kind::Clip { mask, inverted } => {
                let mask = self.nodes(mask, around, Place { mask: true, ..place })?;
                SceneScope::Clip { effect_id, inverted: *inverted, mask, draws }
            }
            Kind::Flatten(t) => SceneScope::Flatten { effect_id, colour: SceneColour::of(t), draws },
            Kind::Blur { radius, angle } => {
                SceneScope::Blur { effect_id, radius: radius * self.list.scale, angle: *angle, draws }
            }
            Kind::Shadow { colour, opacity } => {
                let Some((_, t)) = self.shown.shadows.get(&g.effect) else { return Ok(None) };
                SceneScope::ShadowPass {
                    effect_id,
                    matrix: six(t),
                    rgb: *colour,
                    opacity: f64::from((*opacity).min(100)) / 100.0,
                    draws,
                }
            }
        }))
    }

    fn one(&mut self, p: &Placed, around: &[&tt_model::Id], place: Place) -> Option<SceneDraw> {
        let en = self.list.entries.get(p.entry)?;
        let itself = around.is_empty() && !place.mask;
        // A hidden element the view keeps visible (02 §10.7) shows as content; it shapes no clip and casts no shadow.
        if !(p.live || itself && en.verdict == Verdict::Hidden) {
            return None;
        }
        let copy = self.copies(around, stands(en))?;
        let colour = (p.colour != ColourTransform::IDENTITY).then(|| SceneColour::of(&p.colour));
        if p.vacant {
            return Some(SceneDraw::Stand(SceneStand { current: true, copy, colour }));
        }
        let entry = *self.entries.get(&p.entry)?;
        if itself {
            self.plain.insert(entry);
        }
        Some(SceneDraw::Entry(SceneDrawn { entry, copy, colour }))
    }

    /// A block that shows: in place, or as a copy of it.
    fn swarm(&mut self, s: &crate::particles::Swarm, around: &[&tt_model::Id], place: Place) -> Option<SceneDraw> {
        if !s.live {
            return None;
        }
        let copy = self.copies(around, s.world.translation())?;
        let colour = (s.colour != ColourTransform::IDENTITY).then(|| SceneColour::of(&s.colour));
        Some(SceneDraw::Particles(SceneSwarm { particles: self.particles.draw(s, place.mask), copy, colour }))
    }

    /// The shadows around a draw, the innermost first, each with its plane at the depth where what it copies `stands`.
    fn copies(&self, around: &[&tt_model::Id], stands: [f64; 3]) -> Option<Vec<SceneCopy>> {
        let copy = |id: &&tt_model::Id| {
            let plane = copy_plane(self.list, &self.shown.shadows.get(*id)?.0, stands)?;
            Some(SceneCopy { effect_id: id.as_str().to_owned(), plane })
        };
        around.iter().rev().map(copy).collect()
    }
}

/// The space of an effect with world matrix `world`, in fields, at `depth` → camera output pixels.
fn plane_at(list: &RenderList, world: &Mat4, depth: f64) -> Option<[f64; 6]> {
    let plane = plane_to_pixel(&list.view, &world.mul(&Mat4::translate(0.0, 0.0, depth)))?;
    // Fields, not drawing units.
    let du = crate::commands::render_list::DU_PER_FIELD;
    let [a, b, c, d, e, f] = plane.0;
    let plane = [a * du, b * du, c * du, d * du, e, f];
    (plane.iter().all(|v| v.is_finite()) && plane[0] * plane[3] - plane[1] * plane[2] != 0.0).then_some(plane)
}

/// Where an element stands in the scene: a deformed skin is drawn in its skeleton's plane.
fn stands(en: &Entry) -> [f64; 3] {
    en.skin.as_ref().map_or_else(|| en.world.translation(), |s| s.origin())
}

/// [`plane_at`] the depth of what a shadow copies, from where that stands in the scene.
fn copy_plane(list: &RenderList, world: &Mat4, stands: [f64; 3]) -> Option<[f64; 6]> {
    // Every turn is about Z, so the copied element's plane is one depth of the effect's space.
    plane_at(list, world, world.inverse()?.apply(stands)[2])
}

fn six(t: &AxesTransform) -> [f64; 6] {
    [t.x_axis.x, t.x_axis.y, t.y_axis.x, t.y_axis.y, t.origin.x, t.origin.y]
}

/// What a Drop Shadow's handles stand on (design note `reviews/M7-design-effects-window.md` §6).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Silhouette {
    /// The shadow's transform in the effect's own space, in fields.
    pub matrix: [f64; 6],
    /// That space at the depth of the effect's origin → camera output pixels.
    pub plane: [f64; 6],
    /// The box of what casts it, in that space, before the transform: left, bottom, right, top.
    pub bounds: [f64; 4],
}

/// The silhouette of `effect` as a view shows it, each element measured in the effect's space at its own depth; `None`
/// when it does not act or nothing casts it. Particles have no box: a shadow of nothing else has the frame's.
pub(crate) fn silhouette(list: &RenderList, shown: &Shown, effect: &tt_model::Id) -> Option<Silhouette> {
    let (world, t) = shown.shadows.get(effect)?;
    let mut bounds: Option<[f64; 4]> = None;
    let mut add = |p: &Placed, around: &[&tt_model::Id]| -> Option<()> {
        let en = list.entries.get(p.entry).filter(|_| p.live)?;
        let (to_pixel, r) = (en.to_pixel?, en.bounds?);
        let mut map = to_pixel.0;
        // Through the shadows inside this one first, as its own copies go.
        for id in around.iter().rev() {
            let (world, t) = shown.shadows.get(*id)?;
            let plane = copy_plane(list, world, stands(en))?;
            map = compose(&compose(&plane, &compose(&six(t), &invert(&plane)?)), &map);
        }
        let map = compose(&invert(&copy_plane(list, world, stands(en))?)?, &map);
        for (x, y) in [(r.min_x, r.min_y), (r.max_x, r.min_y), (r.max_x, r.max_y), (r.min_x, r.max_y)] {
            let q = apply(&map, Point { x, y });
            let b = bounds.get_or_insert([q.x, q.y, q.x, q.y]);
            *b = [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)];
        }
        Some(())
    };
    fn walk<'d>(
        draws: &'d [Draw],
        effect: &tt_model::Id,
        around: &mut Vec<&'d tt_model::Id>,
        inside: bool,
        swarm: &mut bool,
        add: &mut dyn FnMut(&Placed, &[&tt_model::Id]) -> Option<()>,
    ) {
        for d in draws {
            match d {
                Draw::One(p) if inside => {
                    add(p, around);
                }
                Draw::Particles(_) => *swarm |= inside,
                Draw::One(_) => {}
                Draw::Scope(g) if !inside && g.effect == *effect && matches!(g.kind, Kind::Shadow { .. }) => {
                    walk(&g.draws, effect, &mut Vec::new(), true, swarm, add);
                }
                Draw::Scope(g) => {
                    let shadow = inside && matches!(g.kind, Kind::Shadow { .. });
                    if shadow {
                        around.push(&g.effect);
                    }
                    walk(&g.draws, effect, around, inside, swarm, add);
                    if shadow {
                        around.pop();
                    }
                }
            }
        }
    }
    let mut swarm = false;
    walk(&shown.draws, effect, &mut Vec::new(), false, &mut swarm, &mut add);
    let plane = plane_at(list, world, 0.0)?;
    if bounds.is_none() && swarm {
        let back = invert(&plane)?;
        let (w, h) = (f64::from(list.width), f64::from(list.height));
        let c = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| apply(&back, Point { x, y }));
        bounds = Some(c.iter().fold([c[0].x, c[0].y, c[0].x, c[0].y], |b, q| {
            [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]
        }));
    }
    let bounds = bounds.filter(|b| b.iter().all(|v| v.is_finite()))?;
    Some(Silhouette { matrix: six(t), plane, bounds })
}
