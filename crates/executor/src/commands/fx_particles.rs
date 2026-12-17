//! The particles of a block, and the sprite sets they are drawn with (06 §3.8.5, §4, §8.2; design note
//! reviews/M7-design-particles.md §7 to §9; M7 C7.3a).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tt_anim::matrix::Mat4;
use tt_fx::engine::Place;
use tt_model::entities::effect::ParticleType;
use tt_registry::{CommandError, command};
use tt_render::Item;

use super::anim_common::{eval_error, evaluator};
use super::fx::{FRAMES, ranged};
use super::fx_block::{Open, open_at, open_block};
use super::fx_values::effect_id;
use super::timing::{element, err};
use super::{render, render_list, render_tree};
use crate::cx::Cx;
use crate::particles::{self, UNITS_PER_FIELD};
use crate::sprites::{self, SpriteSet};

/// The most particles a block holds (06 §3.8.3), and an answer.
const MOST: i64 = 3000;

// ----- fx.particles.get ---------------------------------------------------------------------------------------------

/// The space an answer's places are in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Space {
    /// The block's region, in particle units, 100 a field: from the middle of its bottom.
    #[default]
    Effect,
    /// The scene's, in fields.
    Scene,
}

/// A part of a particle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Field {
    /// Where it is.
    Pos,
    /// How far it goes a frame.
    Vel,
    /// Its size.
    Size,
    /// Its turn.
    Rotation,
    /// Its opacity.
    Alpha,
    /// Its age.
    Age,
    /// Its sprite.
    Variant,
}

fn most() -> i64 {
    MOST
}

/// `fx.particles.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ParticlesParams {
    /// The particle effect.
    effect_id: String,
    /// The frame, one the block shows; with `blockId` also one of its pre-roll.
    frame: i64,
    /// The block (default: the one that shows the frame).
    #[serde(default)]
    block_id: Option<String>,
    /// What `pos` and `vel` are measured in.
    #[serde(default)]
    space: Space,
    /// The most particles answered, 1 to 3000.
    #[serde(default = "most")]
    limit: i64,
    /// The parts of each particle answered beside its `index` (default: all of them).
    #[serde(default)]
    fields: Option<Vec<Field>>,
}

/// A point or a direction.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Place3 {
    /// East.
    x: f64,
    /// North.
    y: f64,
    /// To the front.
    z: f64,
}

impl From<[f64; 3]> for Place3 {
    fn from([x, y, z]: [f64; 3]) -> Self {
        Self { x, y, z }
    }
}

/// One particle.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Particle {
    /// Its number in the block: the same particle has the same one at every frame.
    index: u64,
    /// Where it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pos: Option<Place3>,
    /// How far it goes a frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    vel: Option<Place3>,
    /// Its size with the block's scale: 1 is the sprite's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<f64>,
    /// Degrees, counter-clockwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    rotation: Option<f64>,
    /// Opacity, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    alpha: Option<f64>,
    /// Frames since its birth.
    #[serde(skip_serializing_if = "Option::is_none")]
    age: Option<u32>,
    /// Which of the block's sprites, from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    variant: Option<u32>,
}

/// The particles of a block at a frame.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    /// The block.
    block_id: String,
    /// What its random choices come from.
    seed: u32,
    /// The frame.
    frame: i64,
    /// How many particles there are.
    count: u32,
    /// Whether `particles` holds fewer.
    truncated: bool,
    /// By `index`.
    particles: Vec<Particle>,
}

/// The block a call names, by itself or by a frame it shows.
pub(crate) fn asked(cx: &Cx, effect: &str, block: Option<&str>, frame: i64) -> Result<Open, CommandError> {
    let Some(b) = block else { return open_at(cx, effect, frame) };
    let (id, _) = effect_id(cx, effect, "/effectId")?;
    let open = open_block(cx, b, "/blockId")?;
    if open.effect != id {
        return Err(err(
            "fx.notFound",
            format!("effect `{effect}` has no block `{b}`"),
            json!({ "pointer": "/blockId", "ref": b, "effectId": id.as_str() }),
        ));
    }
    let (from, to) = (i64::from(open.block()?.fixed.simulation_start), i64::from(open.block()?.last()));
    if !(from..=to).contains(&frame) {
        return Err(err(
            "fx.frameOutsideSpan",
            format!("frame {frame} is outside the block's frames, {from} with its pre-roll to {to}"),
            json!({ "pointer": "/frame", "frame": frame, "startFrame": from, "endFrame": to }),
        ));
    }
    Ok(open)
}

#[command(
    id = "fx.particles.get",
    kind = query,
    label = "Deterministic particle snapshot of a block at a frame",
    scopes = [read],
    needs_project,
    example(title = "The first two particles of the Snow effect at frame 6", params = r#"{"effectId": "scene:\"Intro\"/element:\"Snow\"", "frame": 6, "limit": 2}"#),
    agent_only = "agents check a simulation without pixels (06 §8.1 items 7 and 9); the views draw it",
)]
pub(crate) fn fx_particles_get(cx: &mut Cx, p: ParticlesParams) -> Result<Snapshot, CommandError> {
    ranged("limit", p.limit, (1, MOST))?;
    if p.block_id.is_none() {
        ranged("frame", p.frame, FRAMES)?;
    }
    cx.read_off(move |cx| snapshot(cx, &p))
}

fn snapshot(cx: &Cx, p: &ParticlesParams) -> Result<Snapshot, CommandError> {
    let open = asked(cx, &p.effect_id, p.block_id.as_deref(), p.frame)?;
    let doc = cx.document()?;
    let mut places = simulated(cx, &open, p.frame)?;
    places.sort_by_key(index);
    let to_scene = match p.space {
        Space::Effect => None,
        Space::Scene => {
            let mut ev = evaluator(doc, "placing particles");
            let at = p.frame as f64;
            let world = ev.world(&open.effect, at).map_err(eval_error)?;
            let shift = render_tree::shift_above(doc, &mut ev, &open.effect, at)?;
            Some(render_list::moved_by(&world, shift))
        }
    };
    let all = [Field::Pos, Field::Vel, Field::Size, Field::Rotation, Field::Alpha, Field::Age, Field::Variant];
    let fields = p.fields.as_deref().unwrap_or(&all);
    let count = places.len();
    places.truncate(usize::try_from(p.limit).unwrap_or(usize::MAX));
    Ok(Snapshot {
        block_id: open.block()?.id.as_str().to_owned(),
        seed: open.block()?.seed,
        frame: p.frame,
        count: u32::try_from(count).unwrap_or(u32::MAX),
        truncated: count > places.len(),
        particles: places.iter().map(|q| particle(q, fields, to_scene.as_ref())).collect(),
    })
}

/// The particles of an open block at a frame; none of a type this version does not know.
///
/// # Errors
/// `command.timeout` when the caller no longer waits.
fn simulated(cx: &Cx, open: &Open, frame: i64) -> Result<Vec<Place>, CommandError> {
    let doc = cx.document()?;
    let node = doc.scenes().find_map(|s| tt_anim::hierarchy::find(s.tree(), &open.effect));
    let of = particles::of_block(doc, element(doc, &open.effect)?, node, open.block()?, open.at);
    let Some((input, sprites)) = of else { return Ok(Vec::new()) };
    let frame = i32::try_from(frame).unwrap_or(i32::MAX);
    Ok(particles::stepped(doc, &cx.planar_cache(), &sprites, (&open.block()?.id, &input), frame)?.places)
}

/// How many particles an open block has at a frame (`fx.params.get`, 06 §8.3); none where it is not shown.
///
/// # Errors
/// As [`simulated`].
pub(crate) fn live_count(cx: &Cx, open: &Open, frame: i64) -> Result<usize, CommandError> {
    if open.block()?.shows(frame) { Ok(simulated(cx, open, frame)?.len()) } else { Ok(0) }
}

/// The same without a step: `None` where the state is not kept.
///
/// # Errors
/// Those of reading the block's artwork.
pub(crate) fn count_kept(cx: &Cx, open: &Open, frame: i64) -> Result<Option<usize>, CommandError> {
    let doc = cx.document()?;
    let node = doc.scenes().find_map(|s| tt_anim::hierarchy::find(s.tree(), &open.effect));
    let of = particles::of_block(doc, element(doc, &open.effect)?, node, open.block()?, open.at);
    let Some((input, sprites)) = of.filter(|_| open.block().is_ok_and(|b| b.shows(frame))) else { return Ok(Some(0)) };
    particles::count_kept(doc, &cx.planar_cache(), &sprites, &input, i32::try_from(frame).unwrap_or(i32::MAX))
}

/// A particle's number in its block: each group's births are numbered for themselves, at most eight groups a type.
fn index(p: &Place) -> u64 {
    p.number.saturating_mul(8).saturating_add(u64::from(p.group))
}

fn particle(p: &Place, fields: &[Field], to_scene: Option<&Mat4>) -> Particle {
    let has = |f: Field| fields.contains(&f);
    let (pos, vel) = match to_scene {
        None => (p.pos, p.vel),
        Some(m) => {
            let at = m.apply(particles::in_fields(p.pos));
            (at, render_tree::turned(m, p.vel.map(|v| v / UNITS_PER_FIELD)))
        }
    };
    Particle {
        index: index(p),
        pos: has(Field::Pos).then(|| pos.into()),
        vel: has(Field::Vel).then(|| vel.into()),
        size: has(Field::Size).then_some(p.size),
        rotation: has(Field::Rotation).then_some(p.rotation),
        alpha: has(Field::Alpha).then_some(p.alpha),
        age: has(Field::Age).then_some(p.age),
        variant: has(Field::Variant).then_some(p.variant),
    }
}

// ----- fx.spriteSet.* -----------------------------------------------------------------------------------------------

/// `fx.spriteSet.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SetListParams {
    /// Only the sets a particle type may use.
    #[serde(default)]
    particle_type: Option<String>,
}

/// A sprite set of `fx.spriteSet.list`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetSummary {
    /// The set, for a block's `spriteSetId`.
    id: &'static str,
    /// Its name.
    name: &'static str,
    /// The particle types that may use it.
    particle_types: Vec<ParticleType>,
    /// How many pictures it has.
    variant_count: u32,
}

/// `{spriteSets}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetList {
    /// In the order they are offered in.
    sprite_sets: Vec<SetSummary>,
}

#[command(
    id = "fx.spriteSet.list",
    kind = query,
    label = "List built-in sprite sets",
    scopes = [read],
    example(title = "The sprite sets for snow", params = r#"{"particleType": "snow"}"#),
    gui = "Properties: a particle effect's sprite set (06 §3.8.3; M7 C7.3b)",
)]
pub(crate) fn fx_sprite_set_list(_cx: &mut Cx, p: SetListParams) -> Result<SetList, CommandError> {
    let ty =
        p.particle_type.as_deref().map(|t| super::fx_block::particle_type_named(t, "/particleType")).transpose()?;
    let sets = sprites::sets().iter().filter(|s| ty.is_none_or(|t| s.fits(t)));
    Ok(SetList {
        sprite_sets: sets
            .map(|s| SetSummary {
                id: &s.id,
                name: &s.name,
                particle_types: s.types.clone(),
                variant_count: u32::try_from(s.variants.len()).unwrap_or(u32::MAX),
            })
            .collect(),
    })
}

/// `fx.spriteSet.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SetGetParams {
    /// The set (`fx.spriteSet.list`).
    sprite_set_id: String,
    /// Draw each variant, 96 x 96 pixels.
    #[serde(default)]
    include_thumbnails: bool,
}

/// A picture of a set.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Variant {
    /// Its number, from 0: a particle's `variant`.
    index: u32,
    /// A PNG in base64, in the set's own colours.
    #[serde(skip_serializing_if = "Option::is_none")]
    thumbnail: Option<String>,
}

/// A sprite set.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SetOut {
    /// The set.
    id: &'static str,
    /// Its name.
    name: &'static str,
    /// Its pictures.
    variants: Vec<Variant>,
}

#[command(
    id = "fx.spriteSet.get",
    kind = query,
    label = "Sprite-set details and variant thumbnails",
    scopes = [read],
    example(title = "The pictures of the snowflakes set", params = r#"{"spriteSetId": "builtin.sprites.snow.flakes"}"#),
    agent_only = "agents look at a set before they choose it (06 §8.1 item 3); the window offers the sets by name",
)]
pub(crate) fn fx_sprite_set_get(cx: &mut Cx, p: SetGetParams) -> Result<SetOut, CommandError> {
    let set = sprites::set(&p.sprite_set_id).ok_or_else(|| {
        err(
            "fx.notFound",
            format!("no sprite set `{}`", p.sprite_set_id),
            json!({ "pointer": "/spriteSetId", "ref": p.sprite_set_id }),
        )
        .hint("fx.spriteSet.list names them")
    })?;
    if p.include_thumbnails { cx.read_off(move |_| details(set, true)) } else { details(set, false) }
}

fn details(set: &'static SpriteSet, thumbnails: bool) -> Result<SetOut, CommandError> {
    let variants = (0_u32..)
        .zip(0..set.variants.len())
        .map(|(index, i)| {
            let thumbnail = if thumbnails { Some(thumbnail(set, i)?) } else { None };
            Ok(Variant { index, thumbnail })
        })
        .collect::<Result<_, CommandError>>()?;
    Ok(SetOut { id: &set.id, name: &set.name, variants })
}

/// A thumbnail's side in pixels, and the empty edge around the picture.
const SIDE: u32 = 96;
const EDGE: f64 = 4.0;

/// A variant in the set's own colours, as large as it fits, as a base64 PNG.
///
/// # Errors
/// `render.failed`; `command.timeout` when the caller no longer waits.
fn thumbnail(set: &SpriteSet, variant: usize) -> Result<String, CommandError> {
    render::observe_cancel()?;
    let (items, bounds) = set.items(variant);
    let side = f64::from(SIDE);
    let (w, h) = (bounds.max_x - bounds.min_x, bounds.max_y - bounds.min_y);
    let s = (side - 2.0 * EDGE) / w.max(h).max(1e-6);
    let (x, y) = ((bounds.min_x + bounds.max_x) / 2.0, (bounds.min_y + bounds.max_y) / 2.0);
    let transform = [s, 0.0, 0.0, -s, side / 2.0 - s * x, side / 2.0 + s * y];
    let scene = tt_render::Scene {
        width: SIDE,
        height: SIDE,
        background: [0; 4],
        items: vec![Item::Layer { transform, items }],
    };
    let failed = |e: String| err("render.failed", e, json!({}));
    let pixels = tt_render::render(&scene, &mut |_| Ok(())).map_err(|e| failed(e.to_string()))?;
    let png = tt_render::encode_png(&pixels, SIDE, SIDE).map_err(|e| failed(e.to_string()))?;
    Ok(tt_persist::b64::encode(&png))
}
