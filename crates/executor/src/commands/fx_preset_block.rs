//! The presets of particle blocks (06 §3.7, §3.8.5; design note reviews/M7-design-particles.md §7; M7 C7.3a): the
//! built-in ones (`particle_presets.json`), checking one, giving it to a block and making one of a block, its picture,
//! and the palettes the sprite sets bring into a project (03 §11.7).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tt_anim::camera::CameraView;
use tt_anim::matrix::Mat4;
use tt_fx::types::{Kind, cap};
use tt_model::document::EntryKey;
use tt_model::entities::channel::Easing;
use tt_model::entities::effect::{DynamicParam, FrameValue, ParticleType};
use tt_model::{Id, IdGenerator, ObjectType};
use tt_registry::CommandError;
use tt_render::scope::{Batch, Node, Variant};

use super::colour_model as m;
use super::fx_block::{fixed_param, kind_of, sprite_set, takes_keyframes};
use super::fx_block_values::lay;
use super::fx_blocks::{Block, Blocks};
use super::fx_params::{BLOCK_VALUES, FxType};
use super::fx_preset::{Motion, Preset, PresetKey, bad, check_motion};
use super::timing::{err, internal, op, to_json};
use crate::cx::Cx;
use crate::particles::{self, Sprites};
use crate::planar::SharedCache;
use crate::sprites::{self, SpriteSet};

// ----- the built-in presets -----------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    presets: Vec<Row>,
}

/// A preset of the file: what it says in place of its type's defaults.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: String,
    name: String,
    #[serde(rename = "type")]
    ty: ParticleType,
    #[serde(default)]
    variant: Option<String>,
    tags: Vec<String>,
    set: String,
    #[serde(default)]
    background: Option<String>,
    #[serde(default, rename = "static")]
    fixed: Map<String, Value>,
    #[serde(default)]
    dynamic: BTreeMap<String, f64>,
}

/// The built-in presets in the order their buttons stand; none when the file cannot be read (a test reads it).
pub(super) fn builtins() -> Vec<Value> {
    let file = serde_json::from_str::<File>(include_str!("../particle_presets.json")).ok().filter(|f| f.version == 1);
    let body = |r: Row| {
        let effect = [FxType::NatureParticles, FxType::ActionParticles]
            .into_iter()
            .find(|e| e.particle_types().contains(&r.ty))?;
        let dynamic: Map<String, Value> = r.dynamic.into_iter().map(|(k, v)| (k, json!({ "value": v }))).collect();
        Some(json!({
            "id": r.id, "name": r.name, "source": "builtin", "effectType": effect.as_str(), "particleType": r.ty,
            "variant": r.variant, "tags": r.tags, "spriteSetId": r.set, "background": r.background,
            "static": r.fixed, "dynamic": dynamic,
        }))
    };
    file.map(|f| f.presets.into_iter().filter_map(body).collect()).unwrap_or_default()
}

// ----- checking, giving, making -------------------------------------------------------------------------------------

/// The kind of block a preset makes.
///
/// # Errors
/// `arg.invalid` for a preset without a particle type; `fx.particleTypeInvalid`, `fx.variantInvalid`.
pub(crate) fn kind(p: &Preset, pointer: &str) -> Result<Kind, CommandError> {
    let at = format!("{pointer}/particleType");
    let name = p
        .particle_type
        .as_deref()
        .ok_or_else(|| bad(&at, "a particle effect's preset names its particle type", json!({})))?;
    kind_of(p.effect_type, name, p.variant.as_deref(), pointer).map_err(|mut e| {
        if e.code == "fx.particleTypeInvalid" {
            e.details["pointer"] = json!(at);
        }
        e
    })
}

/// The first frame a simulation may start at, counted from its block's first frame as 1 (06 §3.8.3).
const EARLIEST: i64 = -998;

/// Checks what a particle preset has of its own and puts it into its one form.
///
/// # Errors
/// [`kind`]'s, those of `fx.block.set` and `fx.params.set`; `arg.invalid`.
pub(super) fn check(p: &mut Preset, pointer: &str) -> Result<(), CommandError> {
    let kind = kind(p, pointer)?;
    p.variant = kind.variant().map(str::to_owned);
    if let Some(id) = &p.sprite_set_id {
        sprite_set(&json!(id), kind.ty(), &format!("{pointer}/spriteSetId"))?;
    }
    if let Some(b) = &p.background {
        let at = format!("{pointer}/background");
        fixed_param("background", &at)?.check(&json!(b), false, &mut Vec::new(), &at)?;
    }
    let most = cap(kind.ty());
    for (name, v) in &mut p.fixed {
        let at = format!("{pointer}/static/{}", tt_model::pointer::escape(name));
        let q = fixed_param(name, &at)?;
        match q.name {
            "firstFrame" | "duration" => {
                return Err(bad(&at, "a block keeps its frames under a preset", json!({ "param": name })));
            }
            "background" => {
                return Err(bad(&at, "a preset's background stands beside `static`", json!({ "param": name })));
            }
            "simulationStart" => {
                let frame = v.as_f64().filter(|f| *f == f.floor() && *f <= 1.0 && *f >= EARLIEST as f64);
                let why = "counted from the block's first frame as 1, a simulation starts at -998 to 1";
                let more = json!({ "param": name, "minimum": EARLIEST, "maximum": 1 });
                *v = json!(frame.ok_or_else(|| bad(&at, why, more))? as i64);
            }
            // A count above the type's greatest is held to it, as in fx.block.set.
            "maxParticles" if v.as_f64().is_some_and(|n| n > f64::from(most)) => {
                q.check_whole(v.as_f64().unwrap_or_default(), &at)?;
                *v = json!(most);
            }
            _ => *v = q.check(v, false, &mut Vec::new(), &at)?,
        }
    }
    for (name, m) in &mut p.dynamic {
        let at = format!("{pointer}/dynamic/{}", tt_model::pointer::escape(name));
        let Some(q) = BLOCK_VALUES.iter().find(|q| q.name == name) else {
            return Err(takes_keyframes(name).err().map_or_else(
                || internal("a block's value"),
                |mut e| {
                    e.details["pointer"] = json!(at);
                    e
                },
            ));
        };
        check_motion(q, name, m, &at)?;
        if let Motion::Keyframes { keyframes } = m
            && let Some(i) = keyframes.iter().position(|k| k.interpolation.is_some_and(|i| i != Easing::Linear))
        {
            let why = "a block's values go straight from keyframe to keyframe: `linear` only (SI-275)";
            return Err(bad(&format!("{at}/keyframes/{i}/interpolation"), why, json!({ "param": name })));
        }
    }
    Ok(())
}

/// Makes a block the preset's (06 §3.7): its type and variant; its settings and values as the preset has them, the
/// type's defaults where it has none; its seed where it has one. The block keeps its frames, and its keyframes past
/// its end are cut off with the curve kept.
///
/// # Errors
/// [`kind`]'s; `internal`.
pub(crate) fn put(b: &mut Block, p: &Preset) -> Result<(), CommandError> {
    b.load_defaults(kind(p, "/presetId")?);
    b.preset = Some(p.id.clone());
    b.sprites.clone_from(&p.sprite_set_id);
    if let Some(seed) = p.seed {
        b.seed = seed;
    }
    let first = b.first();
    let mut fixed = to_json(&b.fixed)?;
    fixed["simulationStart"] = json!(first);
    if let Some(of) = &p.background {
        fixed["background"] = json!(of);
    }
    for (name, v) in &p.fixed {
        fixed[name.as_str()] = match v.as_i64().filter(|_| name == "simulationStart") {
            Some(start) => json!(i64::from(first) - 1 + start),
            None => v.clone(),
        };
    }
    b.fixed = serde_json::from_value(fixed).map_err(internal)?;
    let values = p.dynamic.iter().map(|(name, m)| {
        let of = match m {
            Motion::Constant { value } => DynamicParam::Value { value: *value },
            Motion::Keyframes { keyframes } => DynamicParam::Keyframes {
                keyframes: keyframes
                    .iter()
                    .map(|k| FrameValue { frame: first.saturating_add(k.frame).saturating_sub(1), value: k.value })
                    .collect(),
            },
        };
        (name.as_str(), of)
    });
    lay(b, values.collect());
    b.crop();
    Ok(())
}

/// The preset of a block: everything it has but its frames, with its seed if `seed`.
///
/// # Errors
/// `internal`.
pub(super) fn of_block(b: &Block, ty: FxType, seed: bool) -> Result<Preset, CommandError> {
    b.type_here()?;
    let first = b.first();
    let Value::Object(mut fixed) = to_json(&b.fixed)? else { return Err(internal("a block's settings")) };
    let background = fixed.remove("background").and_then(|v| v.as_str().map(str::to_owned));
    fixed.remove("firstFrame");
    fixed.remove("duration");
    let start = i64::from(b.fixed.simulation_start) - i64::from(first) + 1;
    fixed.insert("simulationStart".to_owned(), json!(start.clamp(EARLIEST, 1)));
    let dynamic = b.dynamic.iter().map(|(name, v)| {
        let of = match v {
            DynamicParam::Value { value } => Motion::Constant { value: *value },
            DynamicParam::Keyframes { keyframes } => Motion::Keyframes {
                keyframes: keyframes
                    .iter()
                    .map(|k| PresetKey {
                        frame: k.frame.saturating_sub(first).saturating_add(1),
                        value: k.value,
                        interpolation: Some(Easing::Linear),
                    })
                    .collect(),
            },
        };
        (name.clone(), of)
    });
    Ok(Preset {
        particle_type: to_json(&b.ty)?.as_str().map(str::to_owned),
        variant: b.variant.clone(),
        fixed,
        dynamic: dynamic.collect(),
        sprite_set_id: b.sprites.clone(),
        background,
        seed: seed.then_some(b.seed),
        ..Preset::empty(ty)
    })
}

/// A preset that a call names for a block of an effect; a type or a variant given beside it must be its own.
///
/// # Errors
/// `fx.presetNotFound`, `fx.presetTypeMismatch`.
pub(super) fn named(
    cx: &Cx,
    id: &str,
    ty: FxType,
    (of, variant): (Option<&str>, Option<&str>),
    at: &str,
) -> Result<(Preset, Kind), CommandError> {
    let pointer = format!("{at}/presetId");
    let p = super::fx_preset::for_type(cx, id, ty, &pointer)?;
    let kind = kind(&p, &pointer)?;
    let other = of.is_some_and(|t| p.particle_type.as_deref() != Some(t))
        || variant.is_some_and(|v| p.variant.as_deref() != Some(v));
    if other {
        return Err(err(
            "fx.presetTypeMismatch",
            "the preset is of another particle type or variant than the call names",
            json!({ "pointer": pointer, "presetId": id, "presetType": p.particle_type, "presetVariant": p.variant,
                    "particleType": of, "variant": variant }),
        )
        .hint("leave the type and the variant out: the preset sets them"));
    }
    Ok((p, kind))
}

// ----- palettes -----------------------------------------------------------------------------------------------------

/// The sprite set a block is drawn with when nothing is attached to its effect.
fn set_of(b: &Block) -> Option<&'static SpriteSet> {
    b.sprites.as_deref().and_then(sprites::set).or_else(|| sprites::set(sprites::default_set(b.kind()?)))
}

fn sets_of(blocks: &[Block]) -> BTreeSet<&'static str> {
    blocks.iter().filter_map(set_of).map(|s| s.id.as_str()).collect()
}

/// Adds the palettes of the sprite sets that blocks use now and did not before (03 §11.7).
///
/// # Errors
/// The staging's refusals.
pub(super) fn install_new(cx: &mut Cx, before: &Blocks, after: &Blocks) -> Result<(), CommandError> {
    let was = sets_of(&before.list);
    for id in sets_of(&after.list).difference(&was) {
        if let Some(set) = sprites::set(id) {
            install(cx, set)?;
        }
    }
    Ok(())
}

/// Adds the palettes of the sprite sets that blocks use.
///
/// # Errors
/// The staging's refusals.
pub(super) fn install_all(cx: &mut Cx, blocks: &Blocks) -> Result<(), CommandError> {
    install_new(cx, &Blocks::default(), blocks)
}

/// Adds a sprite set's palette to the project, with the ids it has in every project. A palette the project has is kept as
/// it is (ruling G-31 item 11); of one that was taken apart only the colours that are nowhere else come back, for an id
/// is one colour. The sprites are drawn in the set's own colours where the project has none, so a project that can hold
/// no more palettes keeps the ones it has and says so.
fn install(cx: &mut Cx, set: &SpriteSet) -> Result<(), CommandError> {
    let own = &set.palette;
    let doc = cx.document()?.clone();
    let id = Id::parse(&own.id).map_err(internal)?;
    let taken: BTreeSet<&str> =
        doc.palettes().flat_map(|p| p.swatches().iter().map(|s| s.colour_id().as_str())).collect();
    let free: Vec<_> = own.swatches.iter().filter(|s| !taken.contains(s.id.as_str())).collect();
    if doc.palette(&id).is_some() || free.is_empty() {
        return Ok(());
    }
    if doc.palettes().count() >= tt_colour::value::MAX_PALETTES {
        cx.warn(
            "fx.paletteNotAdded",
            format!("the project holds as many palettes as it may: the colours of {} are not added", set.name),
            Vec::new(),
        );
        return Ok(());
    }
    let style = m::new_id(cx, ObjectType::PaletteStyle)?;
    let mut swatches = Vec::with_capacity(free.len());
    for s in free {
        let colour = Id::parse(&s.id).map_err(internal)?;
        let values = std::iter::once((style.clone(), s.value.clone())).collect();
        swatches.push(super::colour_swatch::new_swatch_json(&colour, &s.name, s.kind, false, &values));
    }
    let names = m::palette_names(&doc);
    let palette = json!({
        "id": id.as_str(), "type": "palette", "rev": 0, "hidden": false,
        "name": m::unique(names.iter().map(String::as_str), &own.name),
        "styles": [{ "id": style.as_str(), "type": "paletteStyle", "rev": 0, "name": "Style 1" }],
        "swatches": swatches,
    });
    let mut changes = vec![
        (EntryKey::Project, vec![op("add", "/palettes/-", Some(json!({ "id": id.as_str(), "type": "palette" })))]),
        (EntryKey::Palette(id.clone()), vec![op("add", "", Some(palette))]),
    ];
    changes.extend(m::scene_maps(&doc, |_| vec![op("add", &m::map_pointer(&id), Some(json!(style.as_str())))]));
    cx.patch_entries(changes)?;
    m::palette_changed(cx, &id, "imported");
    Ok(())
}

// ----- thumbnails ---------------------------------------------------------------------------------------------------

/// The seed of every thumbnail without one of its own.
const SEED: u32 = 7;
/// The width a thumbnail shows, in fields: a region of a type's own size, and a splash, which fills little of it, closer.
const fn across(ty: ParticleType) -> f64 {
    if matches!(ty, ParticleType::Splash) { 11.0 } else { 16.0 }
}
/// How far back it is seen from, in fields, with an angle to match: little of the region's depth shows.
const AWAY: f64 = 60.0;

/// The frame a preset's picture shows, from the block's first frame as 1: where a fall has filled the region and a burst
/// is open.
fn shown(kind: Kind) -> u32 {
    match kind.ty() {
        // After the first rockets have burst; after the first meteors have come into the picture.
        ParticleType::Explosion if kind.variant() == Some("fireworks") => 40,
        ParticleType::Celestial if kind.variant() == Some("meteorRain") => 30,
        ParticleType::Fog | ParticleType::Cloud => 1,
        ParticleType::Shatter => 9,
        ParticleType::Explosion | ParticleType::Celestial => 12,
        ParticleType::Splash => 20,
        ParticleType::Rain | ParticleType::Snow | ParticleType::Hail => 30,
        _ => 40,
    }
}

/// What is behind the particles of a thumbnail without a background: white snow, pale mist and dark smoke all show on it.
pub(super) const PAPER: [u8; 4] = [0x9A, 0xA8, 0xB8, 0xFF];

/// How much larger its sprites are in a thumbnail, so that a drop is seen at all.
const fn enlarged(ty: ParticleType) -> f64 {
    match ty {
        ParticleType::Fog | ParticleType::Cloud | ParticleType::Shatter => 1.0,
        ParticleType::Rain | ParticleType::Snow | ParticleType::Hail | ParticleType::Magic | ParticleType::Splash => {
            3.0
        }
        _ => 2.0,
    }
}

/// What a particle preset's thumbnail shows, `size` pixels: the region at [`shown`]'s frame from the front, in its
/// sprites' own colours.
///
/// # Errors
/// [`put`]'s; `command.timeout` when the caller no longer waits.
pub(super) fn picture(
    doc: &tt_model::document::Document,
    cache: &SharedCache,
    p: &Preset,
    (width, height): (u32, u32),
) -> Result<Vec<Node>, CommandError> {
    static ID: OnceLock<Option<Id>> = OnceLock::new();
    let id = ID.get_or_init(|| IdGenerator::seeded(1, 1).next(ObjectType::ParticleBlock).ok());
    let id = id.clone().ok_or_else(|| internal("an id"))?;
    let kind = kind(p, "/presetId")?;
    let frame = shown(kind);
    let mut b = Block::new(id, kind, SEED, 1, frame);
    put(&mut b, p)?;
    let Some(set) = set_of(&b) else { return Ok(Vec::new()) };
    let by = enlarged(kind.ty());
    match b.dynamic.get_mut("scale") {
        Some(DynamicParam::Value { value }) => *value *= by,
        Some(DynamicParam::Keyframes { keyframes }) => keyframes.iter_mut().for_each(|k| k.value *= by),
        None => {}
    }
    let of = Sprites::Set(set);
    let input = std::sync::Arc::new(particles::input(&b, kind.flying(of.flight()), 0, of.count()));
    let frame = i32::try_from(frame).map_err(internal)?;
    let stepped = particles::stepped(doc, cache, &of, (&b.id, &input), frame)?;
    let fov = 2.0 * tt_anim::num::atan_deg(across(kind.ty()) / 2.0 / AWAY);
    let view = CameraView::new(&Mat4::translate(0.0, 0.0, AWAY), fov, f64::from(width), f64::from(height));
    let places = particles::stamps(&stepped, &Mat4::IDENTITY, &view);
    let variants: Vec<Variant> = match &stepped.broken {
        None => (0..set.variants.len()).map(|i| Variant::from(set.items(i).0)).collect(),
        Some(b) => {
            let picture = set.items(usize::try_from(b.picture).map_err(internal)?).0;
            b.pieces.iter().map(|p| Variant::piece(&picture, p.outline())).collect()
        }
    };
    let sky = particles::background(b.fixed.background, (width, height));
    let mut nodes: Vec<Node> = sky.map(|sky| Node::Items(vec![sky])).into_iter().collect();
    nodes.push(Node::Batch(Batch { variants, places }));
    Ok(nodes)
}
