//! Effect presets (06 §3.7; M7 C7.2a): the built-in ones, the user's library, applying one, and the preset file.
//!
//! The user's presets are a settings file of their own (`effectPresets.json`): no document data and no undo. A call's
//! change is accepted with the call or not at all ([`SettingsChange::EffectPresets`]). Every preset, stored, given or
//! read from a file, passes [`check`], the same table the effect's own commands check against.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::function::KeyView;
use tt_model::entities::channel::{CurveType, Easing};
use tt_model::entities::effect::{AxesTransform, ShakeAxis};
use tt_model::value::Colour;
use tt_registry::{CommandError, codes, command};
use tt_render::scope::{ColourTransform, Node, Scope, ScopeKind};
use tt_render::{El, Item, Paint, Rule};

use super::anim_common::{ChannelEdit, frame_of};
use super::fx::precheck_effect;
use super::fx_block_values as values;
use super::fx_params::{FxType, Param};
use super::fx_preset_block as block;
use super::fx_values::{At, Frames, Fx, Given, Reading, effect_id, given, own_parameters, write, wrong_type};
use super::timing::{Budget, err, internal};
use crate::cx::{Cx, Effect, FileWrite, SettingsChange};

/// The preset schema's version.
const VERSION: u32 = 1;
/// The most presets a user keeps.
pub(crate) const MAX_PRESETS: usize = 1_000;
/// The most keyframes one preset holds.
pub(crate) const MAX_KEYS: usize = 10_000;
/// The most keyframes the whole library holds: the settings file is written as one.
pub(crate) const MAX_LIBRARY_KEYS: usize = 100_000;
/// The most tags, and the longest one.
const MAX_TAGS: (usize, usize) = (32, 40);
/// The longest name.
const MAX_NAME: usize = 60;
/// The largest preset file read, in bytes.
pub(crate) const MAX_FILE: u64 = 16 << 20;
/// The last frame a preset's keyframe may be at.
const MAX_FRAME: u32 = 100_000;
/// The preset file's `format`.
const FORMAT: &str = "toontown-effect-presets";
/// A thumbnail's size in pixels.
const THUMB: (u32, u32) = (96, 72);

/// Where a preset comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Source {
    /// Shipped with the application; read-only.
    Builtin,
    /// The user's.
    #[default]
    User,
}

/// One keyframe of a preset.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PresetKey {
    /// From the effect's or block's start: 1 is its first frame.
    #[schemars(range(min = 1, max = 100_000))]
    pub frame: u32,
    /// The value.
    pub value: f64,
    /// The way to the next keyframe (default: the one new keyframes get; a particle preset's is always linear).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpolation: Option<Easing>,
}

/// An animatable parameter of a preset.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum Motion {
    /// The same at every frame.
    Constant {
        /// The value.
        value: f64,
    },
    /// Animated.
    Keyframes {
        /// In order.
        keyframes: Vec<PresetKey>,
    },
}

/// A preset (06 §3.7).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Preset {
    /// Its id (ignored in a body given to a command or read from a file).
    #[serde(default)]
    pub id: String,
    /// Its name, 1 to 60 characters, unique among the presets of its effect type and source.
    #[serde(default)]
    pub name: String,
    /// Where it comes from (ignored in a body given to a command or read from a file).
    #[serde(default)]
    pub source: Source,
    /// The effect type it is for.
    pub effect_type: FxType,
    /// Particle presets: the particle type it sets.
    #[serde(default)]
    pub particle_type: Option<String>,
    /// Particle presets: the variant.
    #[serde(default)]
    pub variant: Option<String>,
    /// Words to filter by.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Values of parameters that take no keyframes; the ones left out keep the effect's. A particle preset's
    /// `simulationStart` is counted from the block's first frame as 1, and what it leaves out gets its type's default.
    #[serde(default, rename = "static")]
    pub fixed: Map<String, Value>,
    /// Values or keyframes of parameters that do.
    #[serde(default)]
    pub dynamic: BTreeMap<String, Motion>,
    /// Particle presets: the sprite set.
    #[serde(default)]
    pub sprite_set_id: Option<String>,
    /// Particle presets: the background.
    #[serde(default)]
    pub background: Option<String>,
    /// Particle presets: a fixed seed, 0 to 4294967295.
    #[serde(default)]
    #[schemars(range(min = 0, max = 4_294_967_295_u32))]
    pub seed: Option<u32>,
    /// The version of this form: 1.
    #[serde(default = "version")]
    pub(super) version: u32,
    /// A PNG in base64, with `includeThumbnail` (ignored in a body given to a command or read from a file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) thumbnail: Option<String>,
}

fn version() -> u32 {
    VERSION
}

impl Preset {
    /// One of the user's without a name, a value or a keyframe.
    pub(super) fn empty(effect_type: FxType) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            source: Source::User,
            effect_type,
            particle_type: None,
            variant: None,
            tags: Vec::new(),
            fixed: Map::new(),
            dynamic: BTreeMap::new(),
            sprite_set_id: None,
            background: None,
            seed: None,
            version: VERSION,
            thumbnail: None,
        }
    }

    fn keys(&self) -> usize {
        self.dynamic.values().map(|m| if let Motion::Keyframes { keyframes } = m { keyframes.len() } else { 1 }).sum()
    }

    /// What makes it the same preset as another: everything but its id.
    fn same_as(&self, other: &Self) -> bool {
        Self { id: String::new(), ..self.clone() } == Self { id: String::new(), ..other.clone() }
    }

    /// Whether the two may not have the same name.
    fn beside(&self, other: &Self) -> bool {
        self.effect_type == other.effect_type && self.particle_type == other.particle_type
    }
}

/// The user's presets, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct Library {
    /// The number the next preset's id gets: an id is never used twice.
    next: u64,
    presets: Vec<Preset>,
}

/// The library of the settings file, and how many of its entries are not in it: one that is not a preset, or is past the
/// library's bound, is left out.
pub(crate) fn from_stored(d: &Value) -> (Library, usize) {
    let mut lib = Library { next: d.get("next").and_then(Value::as_u64).unwrap_or(0), presets: Vec::new() };
    let mut seen = BTreeSet::new();
    let stored = d.get("presets").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    for v in stored.iter().take(MAX_PRESETS) {
        let Ok(mut p) = serde_json::from_value::<Preset>(v.clone()) else { continue };
        let Some(n) = p.id.strip_prefix("user.").and_then(|n| n.parse::<u64>().ok()) else { continue };
        if check(&mut p, "").is_err() || !seen.insert(p.id.clone()) || lib.clash(&p, &p.name).is_some() {
            continue;
        }
        lib.next = lib.next.max(n.saturating_add(1));
        lib.presets.push(p);
    }
    // A file whose list is not one holds something too.
    let other = d.get("presets").is_some_and(|p| !p.is_array());
    let left_out = stored.len().saturating_sub(lib.presets.len()).saturating_add(usize::from(other));
    (lib, left_out)
}

impl Library {
    /// The preset that stands in the way of `p` under `name`.
    fn clash(&self, p: &Preset, name: &str) -> Option<&Preset> {
        self.presets.iter().find(|q| q.name == name && q.beside(p) && (p.id.is_empty() || q.id != p.id))
    }

    /// `name`, or the first of `name 2`, `name 3`, … not taken, at most 60 characters.
    fn free_name(&self, p: &Preset) -> String {
        let mut name = p.name.clone();
        for n in 2..=MAX_PRESETS + 2 {
            if self.clash(p, &name).is_none() {
                break;
            }
            let tail = format!(" {n}");
            let room = MAX_NAME.saturating_sub(tail.chars().count());
            name = p.name.chars().take(room).collect::<String>().trim_end().to_owned() + &tail;
        }
        name
    }

    /// Adds a preset under a new id, or puts it in the place of the one with its name.
    fn put(&mut self, mut p: Preset) -> String {
        p.source = Source::User;
        p.thumbnail = None;
        if let Some(at) = self.presets.iter().position(|q| q.name == p.name && q.beside(&p)) {
            let old = &mut self.presets[at];
            p.id.clone_from(&old.id);
            *old = p;
            return old.id.clone();
        }
        p.id = format!("user.{}", self.next);
        self.next = self.next.saturating_add(1);
        let id = p.id.clone();
        self.presets.push(p);
        id
    }

    /// Keeps the library, refused when it is past its bounds, and announces the changes.
    fn keep(self, cx: &mut Cx, changed: &[(String, Change)]) -> Result<(), CommandError> {
        let keys: usize = self.presets.iter().map(Preset::keys).sum();
        for (what, n, limit) in
            [("presets", self.presets.len(), MAX_PRESETS), ("keyframes of all presets", keys, MAX_LIBRARY_KEYS)]
        {
            if n > limit {
                return Err(err(
                    "limit.exceeded",
                    format!("the library would hold {n} {what}; it holds at most {limit}"),
                    json!({ "limit": limit, "value": n, "what": what }),
                ));
            }
        }
        cx.defer(Effect::Settings(SettingsChange::EffectPresets(Arc::new(self))));
        for (id, change) in changed {
            cx.emit("fx.preset.changed", json!({ "presetId": id, "change": change }));
        }
        Ok(())
    }
}

// ----- checking a preset --------------------------------------------------------------------------------------------

pub(super) fn bad(pointer: &str, why: impl Into<String>, more: Value) -> CommandError {
    let mut details = json!({ "pointer": pointer });
    if let (Some(d), Value::Object(m)) = (details.as_object_mut(), more) {
        d.extend(m);
    }
    err(codes::ARG_INVALID, why, details)
}

fn checked_name(name: &str, pointer: &str) -> Result<String, CommandError> {
    let n = tt_model::name::normalize(name);
    if n.is_empty() || n.chars().count() > MAX_NAME || n.chars().any(char::is_control) {
        return Err(bad(pointer, format!("a preset's name has 1 to {MAX_NAME} characters"), json!({ "name": name })));
    }
    Ok(n)
}

/// Checks a preset against its effect type's parameters and puts it into its one form: keyframes in order.
///
/// # Errors
/// The errors of `fx.params.set`; `fx.wrongType` for a skeleton; `fx.presetTypeMismatch` for a particle preset's
/// member in another one; for a particle preset those of `fx.block.set`; `arg.invalid`.
fn check(p: &mut Preset, pointer: &str) -> Result<(), CommandError> {
    let ty = p.effect_type;
    if !ty.is_particles() {
        own_parameters(ty, None).map_err(|mut e| {
            e.details["pointer"] = json!(format!("{pointer}/effectType"));
            e
        })?;
    }
    p.name = checked_name(&p.name, &format!("{pointer}/name"))?;
    if p.version != VERSION {
        return Err(bad(&format!("{pointer}/version"), "this preset has a newer form", json!({ "maximum": VERSION })));
    }
    let of_particles = [
        ("particleType", p.particle_type.is_some()),
        ("variant", p.variant.is_some()),
        ("spriteSetId", p.sprite_set_id.is_some()),
        ("background", p.background.is_some()),
        ("seed", p.seed.is_some()),
    ];
    if let Some((name, _)) = of_particles.iter().find(|(_, set)| *set && !ty.is_particles()) {
        return Err(err(
            "fx.presetTypeMismatch",
            format!("`{name}` belongs to a particle effect's preset"),
            json!({ "pointer": format!("{pointer}/{name}"), "effectType": ty.as_str() }),
        ));
    }
    p.tags = checked_tags(&p.tags, &format!("{pointer}/tags"))?;
    if p.keys() > MAX_KEYS {
        return Err(bad(
            &format!("{pointer}/dynamic"),
            format!("a preset holds at most {MAX_KEYS} keyframes"),
            json!({ "maximum": MAX_KEYS }),
        ));
    }
    if ty.is_particles() {
        return block::check(p, pointer);
    }
    for (name, v) in &mut p.fixed {
        let at = format!("{pointer}/static/{}", tt_model::pointer::escape(name));
        let q = ty.param(name, &at)?;
        if q.animatable {
            return Err(bad(&at, format!("`{name}` takes keyframes: it goes in `dynamic`"), json!({ "param": name })));
        }
        *v = q.check(v, false, &mut Vec::new(), &at)?;
    }
    for (name, m) in &mut p.dynamic {
        let at = format!("{pointer}/dynamic/{}", tt_model::pointer::escape(name));
        let q = ty.param(name, &at)?;
        if !q.animatable {
            return Err(err(
                "fx.notAnimatable",
                format!("`{name}` takes no keyframes: it goes in `static`"),
                json!({ "pointer": at, "param": name }),
            ));
        }
        check_motion(q, name, m, &at)?;
    }
    Ok(())
}

/// Checks an animatable parameter's value or keyframes, and puts those in order.
///
/// # Errors
/// The range refusals of `fx.params.set`; `arg.invalid`.
pub(super) fn check_motion(q: &Param, name: &str, m: &mut Motion, at: &str) -> Result<(), CommandError> {
    match m {
        Motion::Constant { value } => {
            *value = q.check_number(*value, false, &mut Vec::new(), at)?;
        }
        Motion::Keyframes { keyframes } => {
            keyframes.sort_by_key(|k| k.frame);
            let one_each = keyframes.windows(2).all(|w| w[0].frame < w[1].frame);
            let inside = keyframes.iter().all(|k| (1..=MAX_FRAME).contains(&k.frame));
            if keyframes.is_empty() || !one_each || !inside {
                let why = format!("`keyframes` has one or more, each at a frame of its own from 1 to {MAX_FRAME}");
                return Err(bad(at, why, json!({ "param": name, "maximum": MAX_FRAME })));
            }
            for (i, k) in keyframes.iter().enumerate() {
                q.check_number(k.value, false, &mut Vec::new(), &format!("{at}/keyframes/{i}/value"))?;
            }
        }
    }
    Ok(())
}

fn checked_tags(tags: &[String], pointer: &str) -> Result<Vec<String>, CommandError> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.trim();
        if t.is_empty() || t.chars().count() > MAX_TAGS.1 {
            return Err(bad(pointer, format!("a tag has 1 to {} characters", MAX_TAGS.1), json!({ "tag": t })));
        }
        if !out.iter().any(|o| o == t) {
            out.push(t.to_owned());
        }
    }
    if out.len() > MAX_TAGS.0 {
        return Err(bad(
            pointer,
            format!("a preset has at most {} tags", MAX_TAGS.0),
            json!({ "maximum": MAX_TAGS.0 }),
        ));
    }
    Ok(out)
}

// ----- the built-in presets -----------------------------------------------------------------------------------------

/// A Colour Transform's eight values, the ones of `over` in place of the neutral ones.
fn colour(over: &Value) -> Value {
    let mut all = json!({
        "multRed": { "value": 1 }, "multGreen": { "value": 1 }, "multBlue": { "value": 1 }, "multAlpha": { "value": 1 },
        "addRed": { "value": 0 }, "addGreen": { "value": 0 }, "addBlue": { "value": 0 }, "addAlpha": { "value": 0 },
    });
    if let (Some(a), Some(o)) = (all.as_object_mut(), over.as_object()) {
        a.extend(o.clone());
    }
    all
}

/// From one value to another over frames 1 to `last`.
fn ramp(from: f64, to: f64, last: u32) -> Value {
    json!({ "keyframes": [
        { "frame": 1, "value": from, "interpolation": "linear" },
        { "frame": last, "value": to, "interpolation": "linear" },
    ] })
}

/// The built-in presets (06 §3.6, §3.7), in the order their buttons stand.
fn builtins() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| {
        let make = |id: &str, name: &str, ty: &str, tags: &[&str], fixed: Value, dynamic: Value| {
            json!({ "id": format!("builtin.{id}"), "name": name, "source": "builtin", "effectType": ty, "tags": tags,
                    "static": fixed, "dynamic": dynamic })
        };
        let shake = |id: &str, name: &str, tag: &str, wave: u32, half: f64, amplitude: f64| {
            make(
                id,
                name,
                "shake",
                &[tag],
                json!({ "axis": "xy", "waveTime": wave, "decayHalfLifeFrames": half }),
                json!({ "amplitude": { "value": amplitude } }),
            )
        };
        let tint = |id: &str, name: &str, tags: &[&str], flatten: bool, over: Value| {
            make(id, name, "colourTransform", tags, json!({ "flatten": flatten }), colour(&over))
        };
        let blur = |id: &str, name: &str, tags: &[&str], radial: bool, radius: Value| {
            make(
                id,
                name,
                "blur",
                tags,
                json!({ "radial": radial }),
                json!({ "radius": radius, "angle": { "value": 0 } }),
            )
        };
        let (out, up) = (ramp(1.0, 0.0, 24), ramp(0.0, 255.0, 24));
        let flash = ramp(255.0, 0.0, 6);
        let list = [
            shake("shake.small", "Small", "light", 3, 4.0, 0.1),
            shake("shake.medium", "Medium", "medium", 4, 6.0, 0.5),
            shake("shake.large", "Large", "heavy", 6, 12.0, 1.5),
            tint("colour.fadeOut", "Fade to Transparent", &["fade"], true, json!({ "multAlpha": out.clone() })),
            tint("colour.fadeIn", "Fade from Transparent", &["fade"], true, json!({ "multAlpha": ramp(0.0, 1.0, 24) })),
            tint(
                "colour.fadeToBlack",
                "Fade to Black",
                &["fade"],
                false,
                json!({ "multRed": out.clone(), "multGreen": out.clone(), "multBlue": out.clone() }),
            ),
            tint(
                "colour.fadeToWhite",
                "Fade to White",
                &["fade"],
                false,
                json!({ "multRed": out.clone(), "multGreen": out.clone(), "multBlue": out,
                        "addRed": up.clone(), "addGreen": up.clone(), "addBlue": up }),
            ),
            tint(
                "colour.darken",
                "Darken",
                &["tint"],
                false,
                json!({ "multRed": { "value": 0.5 }, "multGreen": { "value": 0.5 }, "multBlue": { "value": 0.5 } }),
            ),
            tint(
                "colour.warm",
                "Warm Tint",
                &["tint"],
                false,
                json!({ "multGreen": { "value": 0.9 }, "multBlue": { "value": 0.7 }, "addRed": { "value": 20 } }),
            ),
            tint(
                "colour.cool",
                "Cool Tint",
                &["tint"],
                false,
                json!({ "multRed": { "value": 0.7 }, "multGreen": { "value": 0.9 }, "addBlue": { "value": 20 } }),
            ),
            tint(
                "colour.flash",
                "Flash",
                &["light"],
                false,
                json!({ "addRed": flash.clone(), "addGreen": flash.clone(), "addBlue": flash }),
            ),
            blur("blur.soft", "Soft Focus", &["light"], true, json!({ "value": 4 })),
            blur("blur.strong", "Strong Blur", &["heavy"], true, json!({ "value": 30 })),
            blur("blur.horizontal", "Horizontal Motion Blur", &["motion"], false, json!({ "value": 20 })),
            blur("blur.focusPull", "Focus Pull", &["focus"], true, ramp(20.0, 0.0, 24)),
        ];
        list.into_iter()
            .chain(block::builtins())
            .filter_map(|v| {
                let mut p: Preset = serde_json::from_value(v).ok()?;
                check(&mut p, "").ok()?;
                Some(p)
            })
            .collect()
    })
}

/// A preset by id.
///
/// # Errors
/// `fx.presetNotFound`.
fn find(cx: &Cx, id: &str, pointer: &str) -> Result<Preset, CommandError> {
    let lib = cx.user_presets();
    builtins().iter().chain(&lib.presets).find(|p| p.id == id).cloned().ok_or_else(|| {
        err("fx.presetNotFound", format!("no preset `{id}`"), json!({ "pointer": pointer, "presetId": id }))
            .hint("fx.preset.list lists the presets")
    })
}

/// A preset for an effect of type `ty`.
///
/// # Errors
/// `fx.presetNotFound`, `fx.presetTypeMismatch`.
pub(crate) fn for_type(cx: &Cx, id: &str, ty: FxType, pointer: &str) -> Result<Preset, CommandError> {
    let p = find(cx, id, pointer)?;
    if p.effect_type != ty {
        return Err(err(
            "fx.presetTypeMismatch",
            format!("the preset is for a {} effect, not a {}", p.effect_type.as_str(), ty.as_str()),
            json!({ "pointer": pointer, "presetId": id, "presetType": p.effect_type.as_str(),
                    "effectType": ty.as_str() }),
        ));
    }
    Ok(p)
}

/// A user preset's place in the library.
fn own(lib: &Library, cx: &Cx, id: &str) -> Result<usize, CommandError> {
    if let Some(i) = lib.presets.iter().position(|p| p.id == id) {
        return Ok(i);
    }
    let p = find(cx, id, "/presetId")?;
    Err(err(
        "fx.presetReadOnly",
        format!("`{}` is a built-in preset: it cannot be renamed or deleted", p.name),
        json!({ "pointer": "/presetId", "presetId": id }),
    ))
}

/// What a preset gives an effect.
///
/// # Errors
/// As [`given`].
pub(crate) fn gives(fx: &Fx, p: &Preset, budget: &mut Budget) -> Result<Vec<(&'static Param, Given)>, CommandError> {
    let mut values = p.fixed.clone();
    for (name, m) in &p.dynamic {
        values.insert(name.clone(), serde_json::to_value(m).map_err(internal)?);
    }
    let how = Reading { frames: Frames::Relative, clamp: false, pointer: "/presetId" };
    given(fx, &values, &how, &mut Vec::new(), budget)
}

/// Stages a preset's values in an effect: each parameter it names is replaced whole, the others stay (06 §3.7).
///
/// # Errors
/// The staging's refusals.
pub(crate) fn put(cx: &mut Cx, fx: &Fx, p: &Preset, budget: &mut Budget) -> Result<(), CommandError> {
    let g = gives(fx, p, budget)?;
    write(cx, fx, &g, At::Whole).map(|_| ())
}

// ----- fx.preset.list / .get ----------------------------------------------------------------------------------------

/// Which presets to list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SourceFilter {
    /// The built-in ones.
    Builtin,
    /// The user's.
    User,
    /// Both.
    #[default]
    All,
}

/// `fx.preset.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListParams {
    /// Only presets for this effect type.
    #[serde(default)]
    effect_type: Option<FxType>,
    /// Only presets for this particle type.
    #[serde(default)]
    particle_type: Option<String>,
    /// Only presets from here.
    #[serde(default)]
    source: SourceFilter,
    /// Only presets with all of these tags.
    #[serde(default)]
    tags: Vec<String>,
}

/// One preset of `fx.preset.list`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Listed {
    /// The preset.
    id: String,
    /// Its name.
    name: String,
    /// Where it comes from.
    source: Source,
    /// The effect type it is for.
    effect_type: FxType,
    /// The particle type it sets.
    particle_type: Option<String>,
    /// The variant.
    variant: Option<String>,
    /// Its tags.
    tags: Vec<String>,
}

/// `{presets}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ListResult {
    /// The built-in ones first.
    presets: Vec<Listed>,
}

#[command(
    id = "fx.preset.list",
    kind = query,
    label = "List presets",
    scopes = [read],
    needs_project,
    example(title = "The presets for a Shake", params = r#"{"effectType": "shake"}"#),
    gui = "Properties: an effect's preset buttons (06 §3.7; M7 C7.2b)",
)]
pub(crate) fn fx_preset_list(cx: &mut Cx, p: ListParams) -> Result<ListResult, CommandError> {
    let lib = cx.user_presets();
    let wanted = |q: &&Preset| {
        p.effect_type.is_none_or(|t| t == q.effect_type)
            && (p.particle_type.is_none() || p.particle_type == q.particle_type)
            && match p.source {
                SourceFilter::All => true,
                SourceFilter::Builtin => q.source == Source::Builtin,
                SourceFilter::User => q.source == Source::User,
            }
            && p.tags.iter().all(|t| q.tags.contains(t))
    };
    let listed = |q: &Preset| Listed {
        id: q.id.clone(),
        name: q.name.clone(),
        source: q.source,
        effect_type: q.effect_type,
        particle_type: q.particle_type.clone(),
        variant: q.variant.clone(),
        tags: q.tags.clone(),
    };
    Ok(ListResult { presets: builtins().iter().chain(&lib.presets).filter(wanted).map(listed).collect() })
}

/// `fx.preset.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetParams {
    /// The preset.
    preset_id: String,
    /// Add a picture of what it does, 96 by 72 pixels.
    #[serde(default)]
    include_thumbnail: bool,
}

/// The commands on one preset: it exists.
pub(crate) fn precheck_preset(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    v.get("presetId").and_then(Value::as_str).map_or(Ok(()), |id| find(cx, id, "/presetId").map(|_| ()))
}

/// Renaming and deleting: it is the user's.
pub(crate) fn precheck_own(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    v.get("presetId").and_then(Value::as_str).map_or(Ok(()), |id| own(&cx.user_presets(), cx, id).map(|_| ()))
}

#[command(
    id = "fx.preset.get",
    precheck = precheck_preset,
    kind = query,
    label = "Full preset body, optionally with thumbnail PNG",
    scopes = [read],
    needs_project,
    example(title = "The values of the medium Shake", params = r#"{"presetId": "builtin.shake.medium"}"#),
    gui = "Properties: the pictures of an effect's preset buttons (06 §3.7; M7 C7.2b)",
)]
pub(crate) fn fx_preset_get(cx: &mut Cx, p: GetParams) -> Result<Preset, CommandError> {
    let mut preset = find(cx, &p.preset_id, "/presetId")?;
    if p.include_thumbnail {
        // A particle preset is stepped to the frame its picture shows.
        return cx.read_off(move |cx| {
            let (nodes, paper) = if preset.effect_type.is_particles() {
                (block::picture(cx.document()?, &cx.planar_cache(), &preset, THUMB)?, block::PAPER)
            } else {
                (sampled(&preset), PAPER)
            };
            preset.thumbnail = Some(drawn(nodes, paper)?);
            Ok(preset)
        });
    }
    Ok(preset)
}

// ----- fx.preset.apply ----------------------------------------------------------------------------------------------

/// `fx.preset.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ApplyParams {
    /// The preset.
    preset_id: String,
    /// The effect, of the preset's type.
    effect_id: String,
    /// A block of a particle effect.
    #[serde(default)]
    block_id: Option<String>,
    /// Scene frame `values` are answered for (default: the current one, or the nearest of the effect's frames).
    #[serde(default)]
    frame: Option<i64>,
}

/// `{effectId, values}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Applied {
    /// The effect.
    effect_id: String,
    /// The particle effect's block.
    #[serde(skip_serializing_if = "Option::is_none")]
    block_id: Option<String>,
    /// Every parameter's value at the frame now.
    values: Map<String, Value>,
}

/// `fx.preset.apply`: the effect and the preset exist and are of one type.
pub(crate) fn precheck_apply(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    precheck_effect(cx, v)?;
    precheck_preset(cx, v)?;
    let text = |k: &str| v.get(k).and_then(Value::as_str);
    if let (Some(e), Some(p)) = (text("effectId"), text("presetId")) {
        let (_, ty) = effect_id(cx, e, "/effectId")?;
        if ty.is_particles() {
            values::At::find(cx, e, text("blockId"), v.get("frame").and_then(Value::as_i64))?;
        } else {
            own_parameters(ty, text("blockId"))?;
        }
        for_type(cx, p, ty, "/presetId")?;
    }
    Ok(())
}

#[command(
    id = "fx.preset.apply",
    precheck = precheck_apply,
    kind = action,
    label = "Apply Preset",
    scopes = [edit],
    undo = "Apply Preset",
    needs_project,
    example(title = "Fade out with the Fade effect", params = r#"{"presetId": "builtin.colour.fadeOut", "effectId": "scene:\"Intro\"/element:\"Fade\""}"#),
    example(title = "Heavy snow in the Snow effect's block at frame 6", params = r#"{"presetId": "builtin.snow.heavy", "effectId": "scene:\"Intro\"/element:\"Snow\"", "frame": 6}"#),
    gui = "Properties: an effect's preset buttons (06 §3.7; M7 C7.2b)",
)]
pub(crate) fn fx_preset_apply(cx: &mut Cx, p: ApplyParams) -> Result<Applied, CommandError> {
    if effect_id(cx, &p.effect_id, "/effectId")?.1.is_particles() {
        return apply_to_block(cx, &p);
    }
    let mut budget = Budget::new("applying a preset");
    let fx = Fx::open(cx, &p.effect_id, &mut budget)?;
    own_parameters(fx.ty, p.block_id.as_deref())?;
    let preset = for_type(cx, &p.preset_id, fx.ty, "/presetId")?;
    let frame = super::anim_common::scene_frame(cx, p.frame.map(|f| f as f64))?;
    put(cx, &fx, &preset, &mut budget)?;
    let after = Fx::of(cx, fx.id.clone(), fx.ty, &mut budget)?;
    Ok(Applied {
        effect_id: fx.id.as_str().to_owned(),
        block_id: None,
        values: after.values(after.shown(frame) as u32),
    })
}

/// Gives a preset to the block a call names, else to the one at its frame.
fn apply_to_block(cx: &mut Cx, p: &ApplyParams) -> Result<Applied, CommandError> {
    let frame = super::anim_common::scene_frame(cx, p.frame.map(|f| f as f64))? as i64;
    let mut at = values::At::find(cx, &p.effect_id, p.block_id.as_deref(), Some(frame))?;
    let preset = for_type(cx, &p.preset_id, at.open.ty, "/presetId")?;
    block::put(at.open.block_mut()?, &preset)?;
    // Also for a block that had the preset's sprites before: its palette may have been deleted since.
    let alone = super::fx_blocks::Blocks { list: vec![at.open.block()?.clone()], ..Default::default() };
    block::install_all(cx, &alone)?;
    super::fx_block::store(cx, &at.open.effect, &at.open.blocks)?;
    let b = at.open.block()?;
    Ok(Applied {
        effect_id: at.open.effect.as_str().to_owned(),
        block_id: Some(b.id.as_str().to_owned()),
        values: values::values(b, at.frame)?,
    })
}

// ----- fx.preset.create ---------------------------------------------------------------------------------------------

/// What to do about a user preset with the same name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OnConflict {
    /// Ask first: the call answers `needs_confirmation`.
    #[default]
    Fail,
    /// Put this one in its place.
    Replace,
    /// Number the new name.
    Rename,
}

/// `fx.preset.create` parameters: an effect, or a body.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CreateParams {
    /// The preset's name, 1 to 60 characters.
    name: String,
    /// The effect whose values and keyframes to save.
    #[serde(default)]
    effect_id: Option<String>,
    /// A block of a particle effect.
    #[serde(default)]
    block_id: Option<String>,
    /// A whole preset instead of an effect; `name` and `tags` stand over its own.
    #[serde(default)]
    body: Option<Preset>,
    /// Words to filter by.
    #[serde(default)]
    tags: Option<Vec<String>>,
    /// Save a particle effect's seed too.
    #[serde(default)]
    include_seed: bool,
    /// What to do about a user preset with the same name.
    #[serde(default)]
    on_conflict: OnConflict,
}

/// `{presetId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Created {
    /// The preset.
    preset_id: String,
}

/// The preset of an effect's values and keyframes, frames from the effect's start.
fn of_effect(cx: &Cx, r: &str, budget: &mut Budget) -> Result<Preset, CommandError> {
    let fx = Fx::open(cx, r, budget)?;
    own_parameters(fx.ty, None)?;
    let edit = ChannelEdit::read(&fx.doc, &fx.id)?;
    let mut dynamic = BTreeMap::new();
    for q in fx.ty.animatable() {
        let keys = edit.keys(q.name);
        let motion = match fx.data.curves.get(q.name).filter(|_| !keys.is_empty()) {
            None => Motion::Constant { value: fx.constants.get(q.name).and_then(Value::as_f64).unwrap_or(0.0) },
            // Handles have no place in a preset: the curve is saved as its value at every frame.
            Some(c) if c.curve == CurveType::Spline && keys.len() > 1 => {
                let at = |i: usize| keys.get(i).and_then(frame_of).unwrap_or(1);
                let (a, b) = (at(0), at(keys.len() - 1));
                let frames = (b.saturating_sub(a) as usize).saturating_add(1);
                budget.spend(frames.saturating_mul(keys.len()))?;
                if frames > MAX_KEYS {
                    let why = format!("the curve of `{}` would take more than {MAX_KEYS} keyframes", q.name);
                    return Err(bad("/effectId", why, json!({ "param": q.name, "maximum": MAX_KEYS })));
                }
                let key = |f: u32| PresetKey {
                    frame: f,
                    value: q.stored(fx.value(q, f)),
                    interpolation: Some(Easing::Linear),
                };
                Motion::Keyframes { keyframes: (a..=b).map(key).collect() }
            }
            Some(_) => Motion::Keyframes {
                keyframes: keys
                    .iter()
                    .filter_map(|k| {
                        let constant = k.get("constantSegment") == Some(&Value::Bool(true));
                        let easing = k.get("easing").and_then(|e| serde_json::from_value(e.clone()).ok());
                        Some(PresetKey {
                            frame: frame_of(k)?,
                            value: q.stored(k.get("value")?.as_f64()?),
                            interpolation: Some(if constant { Easing::Constant } else { easing? }),
                        })
                    })
                    .collect(),
            },
        };
        dynamic.insert(q.name.to_owned(), motion);
    }
    let fixed = fx.constants.iter().filter(|(k, _)| !dynamic.contains_key(*k));
    let fixed = fixed.map(|(k, v)| (k.clone(), v.clone())).collect();
    Ok(Preset { fixed, dynamic, ..Preset::empty(fx.ty) })
}

/// The preset a call describes, checked.
fn described(cx: &Cx, p: &CreateParams, budget: &mut Budget) -> Result<Preset, CommandError> {
    let (mut preset, pointer) = match (&p.effect_id, &p.body) {
        (Some(r), None) if effect_id(cx, r, "/effectId")?.1.is_particles() => {
            let at = values::At::find(cx, r, p.block_id.as_deref(), None)?;
            (block::of_block(at.open.block()?, at.open.ty, p.include_seed)?, "")
        }
        (Some(r), None) => (of_effect(cx, r, budget)?, ""),
        (None, Some(b)) => (b.clone(), "/body"),
        _ => return Err(bad("/effectId", "give either `effectId` or `body`", json!({}))),
    };
    for (pointer, given) in [("/blockId", p.block_id.is_some()), ("/includeSeed", p.include_seed)] {
        if given && !preset.effect_type.is_particles() {
            return Err(wrong_type(preset.effect_type, pointer, "only particle effects have blocks and seeds"));
        }
        if given && p.body.is_some() {
            return Err(bad(pointer, "it goes with `effectId`: a `body` has its own seed", json!({})));
        }
    }
    preset.name = checked_name(&p.name, "/name")?;
    if let Some(t) = &p.tags {
        preset.tags = checked_tags(t, "/tags")?;
    }
    preset.id = String::new();
    check(&mut preset, pointer)?;
    Ok(preset)
}

/// `fx.preset.create`'s precheck: the effect is one with parameters.
pub(crate) fn precheck_create(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    super::fx::precheck_parameters(cx, v)
}

#[command(
    id = "fx.preset.create",
    precheck = precheck_create,
    kind = action,
    label = "Save an effect's or block's current parameters",
    scopes = [prefs],
    needs_project,
    confirm = ["a user preset with the name exists: `onConflict: \"replace\"` replaces it"],
    example(title = "Save the Fade effect as a preset", params = r#"{"name": "My Fade", "effectId": "scene:\"Intro\"/element:\"Fade\"", "onConflict": "replace"}"#),
    example(title = "A preset from values", params = r#"{"name": "Night", "body": {"effectType": "colourTransform", "dynamic": {"multRed": {"value": 0.4}, "multGreen": {"value": 0.5}}}, "tags": ["tint"], "onConflict": "rename"}"#),
    gui = "Properties: Save as Preset (06 §3.7; M7 C7.2b)",
)]
pub(crate) fn fx_preset_create(cx: &mut Cx, p: CreateParams) -> Result<Created, CommandError> {
    let mut budget = Budget::new("saving a preset");
    let mut preset = described(cx, &p, &mut budget)?;
    let mut lib = (*cx.user_presets()).clone();
    if let Some(old) = lib.clash(&preset, &preset.name) {
        match p.on_conflict {
            OnConflict::Fail => {
                return Err(err(
                    "fx.needsConfirmation",
                    format!("a user preset `{}` exists", preset.name),
                    json!({
                        "x-needsConfirmation": true,
                        "consequences": { "replacedPresetId": old.id, "name": old.name },
                        "retryWith": { "onConflict": "replace" },
                    }),
                ));
            }
            OnConflict::Replace => {}
            OnConflict::Rename => preset.name = lib.free_name(&preset),
        }
    }
    let preset_id = lib.put(preset);
    lib.keep(cx, &[(preset_id.clone(), Change::Created)])?;
    Ok(Created { preset_id })
}

// ----- fx.preset.rename / .delete -----------------------------------------------------------------------------------

/// What to do when the new name is taken.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OnTaken {
    /// Refuse (`fx.presetNameExists`).
    #[default]
    Fail,
    /// Number the new name.
    Rename,
}

/// `fx.preset.rename` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RenameParams {
    /// The user preset.
    preset_id: String,
    /// The new name, 1 to 60 characters.
    name: String,
    /// What to do when another user preset has the name.
    #[serde(default)]
    on_conflict: OnTaken,
}

/// `{name}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Renamed {
    /// The name it has now.
    name: String,
}

#[command(
    id = "fx.preset.rename",
    precheck = precheck_own,
    kind = action,
    label = "Rename a user preset",
    scopes = [prefs],
    needs_project,
    example(title = "Rename a preset", params = r#"{"presetId": "user.0", "name": "Evening"}"#),
    gui = "Properties: a preset button's context menu (06 §3.7; M7 C7.2b)",
)]
pub(crate) fn fx_preset_rename(cx: &mut Cx, p: RenameParams) -> Result<Renamed, CommandError> {
    let mut lib = (*cx.user_presets()).clone();
    let at = own(&lib, cx, &p.preset_id)?;
    let mut preset = lib.presets[at].clone();
    let before = std::mem::replace(&mut preset.name, checked_name(&p.name, "/name")?);
    if let Some(other) = lib.clash(&preset, &preset.name) {
        if p.on_conflict == OnTaken::Fail {
            return Err(name_exists(other, "/name"));
        }
        preset.name = lib.free_name(&preset);
    }
    let name = preset.name.clone();
    if name != before {
        let id = preset.id.clone();
        lib.presets[at] = preset;
        lib.keep(cx, &[(id, Change::Renamed)])?;
    }
    Ok(Renamed { name })
}

fn name_exists(other: &Preset, pointer: &str) -> CommandError {
    err(
        "fx.presetNameExists",
        format!("a user preset `{}` exists for this effect type", other.name),
        json!({ "pointer": pointer, "name": other.name, "presetId": other.id }),
    )
    .hint("pass onConflict: \"rename\" to number the name")
}

/// `fx.preset.delete` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeleteParams {
    /// The user preset.
    preset_id: String,
    /// Delete it (without this the call answers `needs_confirmation`): there is no undo.
    #[serde(default)]
    confirm: bool,
}

/// `{deleted}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Deleted {
    /// Whether it was deleted.
    deleted: bool,
}

#[command(
    id = "fx.preset.delete",
    precheck = precheck_own,
    kind = action,
    label = "Delete a user preset",
    scopes = [prefs],
    needs_project,
    confirm = ["deleting a user preset has no undo: `confirm: true` deletes it"],
    example(title = "Delete a preset", params = r#"{"presetId": "user.0", "confirm": true}"#),
    gui = "Properties: a preset button's context menu (06 §3.7; M7 C7.2b)",
)]
pub(crate) fn fx_preset_delete(cx: &mut Cx, p: DeleteParams) -> Result<Deleted, CommandError> {
    let mut lib = (*cx.user_presets()).clone();
    let at = own(&lib, cx, &p.preset_id)?;
    if !p.confirm {
        return Err(err(
            "fx.needsConfirmation",
            format!("deleting the preset `{}` has no undo", lib.presets[at].name),
            json!({
                "x-needsConfirmation": true,
                "consequences": { "presetId": p.preset_id, "name": lib.presets[at].name },
                "retryWith": { "confirm": true },
            }),
        ));
    }
    lib.presets.remove(at);
    lib.keep(cx, &[(p.preset_id, Change::Deleted)])?;
    Ok(Deleted { deleted: true })
}

// ----- the preset file ----------------------------------------------------------------------------------------------

/// `fx.preset.export` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ExportParams {
    /// The presets, in the order written; built-in ones may be among them.
    #[schemars(length(min = 1, max = 1000))]
    preset_ids: Vec<String>,
    /// The file (`.json` is added when the name has no extension).
    #[schemars(length(min = 1, max = 4096))]
    path: String,
    /// Replace an existing file (without it the call answers `needs_confirmation`).
    #[serde(default)]
    overwrite: bool,
}

/// `{path}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Exported {
    /// The file written.
    path: String,
}

#[command(
    id = "fx.preset.export",
    kind = action,
    label = "Export user",
    scopes = [ui, files_write],
    needs_project,
    confirm = ["overwriting an existing file"],
    example(title = "Write two presets to a file", params = r#"{"presetIds": ["builtin.shake.small", "builtin.shake.large"], "path": "/tmp/shakes.json", "overwrite": true}"#),
    gui = "Properties: the preset menu's Export… (06 §3.7; M7 C7.2b)",
)]
pub(crate) fn fx_preset_export(cx: &mut Cx, p: ExportParams) -> Result<Exported, CommandError> {
    if p.preset_ids.is_empty() || p.preset_ids.len() > MAX_PRESETS {
        return Err(bad("/presetIds", format!("name 1 to {MAX_PRESETS} presets"), json!({ "maximum": MAX_PRESETS })));
    }
    let mut presets: Vec<Preset> = Vec::new();
    for (i, id) in p.preset_ids.iter().enumerate() {
        let one = find(cx, id, &format!("/presetIds/{i}"))?;
        if !presets.iter().any(|q| q.id == one.id) {
            presets.push(one);
        }
    }
    let mut path = crate::persistence::path_param(cx, &p.path, "/path")?;
    if path.extension().is_none() {
        path.set_extension("json");
    }
    if path.is_dir() || !path.parent().is_some_and(std::path::Path::is_dir) {
        return Err(bad("/path", "the path is not a file in an existing folder", json!({ "path": p.path })));
    }
    if path.exists() && !p.overwrite {
        return Err(err(
            "fx.needsConfirmation",
            format!("`{}` exists", path.display()),
            json!({
                "x-needsConfirmation": true,
                "consequences": { "replacedFile": path.to_string_lossy() },
                "retryWith": { "overwrite": true },
            }),
        ));
    }
    let file = json!({ "format": FORMAT, "formatVersion": "1.0", "presets": presets });
    let bytes = serde_json::to_vec_pretty(&file).map_err(internal)?;
    cx.defer(Effect::WriteFile(Box::new(FileWrite::new(path.clone(), bytes))));
    Ok(Exported { path: path.to_string_lossy().into_owned() })
}

/// `fx.preset.import`'s way with a name that is taken.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OnImport {
    /// Refuse the whole file (`fx.presetNameExists`).
    Fail,
    /// Put the file's preset in its place.
    Replace,
    /// Number the new name.
    #[default]
    Rename,
}

/// `fx.preset.import` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ImportParams {
    /// The preset file, or a file with one preset.
    #[schemars(length(min = 1, max = 4096))]
    path: String,
    /// What to do when a user preset has the name of one in the file.
    #[serde(default)]
    on_conflict: OnImport,
}

/// `{presetIds, skipped}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Imported {
    /// The presets added or replaced, in the file's order.
    preset_ids: Vec<String>,
    /// The names of the file's presets the library already has, values and all.
    skipped: Vec<String>,
}

fn invalid_file(path: &str, why: impl std::fmt::Display, more: Value) -> CommandError {
    let mut details = json!({ "pointer": "/path", "path": path });
    if let (Some(d), Value::Object(m)) = (details.as_object_mut(), more) {
        d.extend(m);
    }
    err("fx.presetFileInvalid", format!("`{path}` is not a readable preset file: {why}"), details)
}

/// The presets of a file, each checked: a file with a fault in it adds nothing.
fn read_file(cx: &Cx, given: &str) -> Result<Vec<Preset>, CommandError> {
    use std::io::Read as _;
    let path = crate::persistence::path_param(cx, given, "/path")?;
    let fault = |why: String| invalid_file(given, why, json!({}));
    let file = std::fs::File::open(&path).map_err(|e| fault(e.to_string()))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes).map_err(|e| fault(e.to_string()))?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(invalid_file(given, "the file is too large", json!({ "maximumBytes": MAX_FILE })));
    }
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| fault(e.to_string()))?;
    let list = match v.get("format") {
        Some(f) if f == FORMAT => {
            if v.get("formatVersion").and_then(Value::as_str).is_none_or(|n| n.split('.').next() != Some("1")) {
                return Err(fault("its form is newer than this version reads".to_owned()));
            }
            v.get("presets").and_then(Value::as_array).cloned().ok_or_else(|| fault("no `presets` list".to_owned()))?
        }
        Some(_) => return Err(fault("another kind of file".to_owned())),
        None => vec![v],
    };
    if list.is_empty() || list.len() > MAX_PRESETS {
        return Err(invalid_file(
            given,
            format!("it holds 1 to {MAX_PRESETS} presets"),
            json!({ "count": list.len() }),
        ));
    }
    list.into_iter()
        .enumerate()
        .map(|(i, v)| {
            let mut p: Preset = serde_json::from_value(v)
                .map_err(|e| invalid_file(given, format!("preset {i}: {e}"), json!({ "index": i })))?;
            p.id = String::new();
            p.source = Source::User;
            p.thumbnail = None;
            check(&mut p, "").map_err(|e| {
                let more = json!({ "index": i, "cause": e.code, "causePointer": e.details.get("pointer") });
                invalid_file(given, format!("preset {i}: {}", e.message), more)
            })?;
            Ok(p)
        })
        .collect()
}

#[command(
    id = "fx.preset.import",
    kind = action,
    label = "Import user presets from a preset file",
    scopes = [files_read, prefs],
    needs_project,
    example(title = "Add the presets of a file", params = r#"{"path": "/tmp/shakes.json"}"#),
    gui = "Properties: the preset menu's Import… (06 §3.7; M7 C7.2b)",
)]
pub(crate) fn fx_preset_import(cx: &mut Cx, p: ImportParams) -> Result<Imported, CommandError> {
    let mut lib = (*cx.user_presets()).clone();
    let (mut preset_ids, mut skipped, mut changed) = (Vec::new(), Vec::new(), Vec::new());
    for mut one in read_file(cx, &p.path)? {
        if let Some(other) = lib.clash(&one, &one.name) {
            if other.same_as(&one) {
                skipped.push(one.name);
                continue;
            }
            match p.on_conflict {
                OnImport::Fail => return Err(name_exists(other, "/onConflict")),
                OnImport::Replace => {}
                OnImport::Rename => one.name = lib.free_name(&one),
            }
        }
        let id = lib.put(one);
        changed.push((id.clone(), Change::Imported));
        preset_ids.push(id);
    }
    if !preset_ids.is_empty() {
        lib.keep(cx, &changed)?;
    }
    Ok(Imported { preset_ids, skipped })
}

// ----- fx.preset.changed --------------------------------------------------------------------------------------------

/// What happened to a preset.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Change {
    /// Saved, also over an older one.
    Created,
    /// Renamed.
    Renamed,
    /// Deleted.
    Deleted,
    /// Read from a file.
    Imported,
}

/// `fx.preset.changed` payload.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PresetChanged {
    /// The preset.
    preset_id: String,
    /// What happened.
    change: Change,
}

#[command(
    id = "fx.preset.changed",
    kind = event,
    label = "User preset library changed",
    scopes = [read],
    example(title = "Subscribe (events take no parameters)", params = "{}"),
    agent_only = "an event delivered to subscribers",
)]
pub(crate) fn fx_preset_changed(_cx: &mut Cx, _p: super::common::NoParams) -> Result<PresetChanged, CommandError> {
    Err(super::common::event_not_invocable("fx.preset.changed"))
}

// ----- thumbnails ---------------------------------------------------------------------------------------------------

/// The sample every thumbnail shows, moved by `(dx, dy)` pixels: a disc before a bar.
fn sample((dx, dy): (f64, f64), alpha: u8) -> Vec<Item> {
    let quad = |x0: f64, y0: f64, x1: f64, y1: f64| {
        let p = |x: f64, y: f64| (x + dx, y + dy);
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1));
        vec![El::MoveTo(a.0, a.1), El::LineTo(b.0, b.1), El::LineTo(c.0, c.1), El::LineTo(d.0, d.1), El::Close]
    };
    // A circle in four cubics.
    let (cx, cy, r) = (40.0 + dx, 34.0 + dy, 18.0);
    let k = r * 0.552_284_75;
    let disc = vec![
        El::MoveTo(cx + r, cy),
        El::CubicTo(cx + r, cy + k, cx + k, cy + r, cx, cy + r),
        El::CubicTo(cx - k, cy + r, cx - r, cy + k, cx - r, cy),
        El::CubicTo(cx - r, cy - k, cx - k, cy - r, cx, cy - r),
        El::CubicTo(cx + k, cy - r, cx + r, cy - k, cx + r, cy),
        El::Close,
    ];
    let fill =
        |path, [r, g, b]: [u8; 3]| Item::Fill { path, rule: Rule::NonZero, paint: Paint::Solid([r, g, b, alpha]) };
    vec![fill(quad(46.0, 22.0, 78.0, 56.0), [0x2F, 0x6F, 0xB5]), fill(disc, [0xE8, 0x8A, 0x2E])]
}

/// A preset's value of an animatable parameter three quarters through its animation: a fade in and a fade out, alike half
/// way, differ there.
fn late(p: &Preset, name: &str, neutral: f64) -> f64 {
    match p.dynamic.get(name) {
        None => neutral,
        Some(Motion::Constant { value }) => *value,
        Some(Motion::Keyframes { keyframes }) => {
            let keys: Vec<KeyView> = keyframes
                .iter()
                .map(|k| KeyView {
                    easing: k.interpolation,
                    constant: k.interpolation == Some(Easing::Constant),
                    ..KeyView::plain(f64::from(k.frame), k.value)
                })
                .collect();
            let ends = keys.first().zip(keys.last()).map(|(a, b)| a.frame + (b.frame - a.frame) * 0.75);
            let at = |f| tt_anim::function::evaluate(CurveType::Interpolation, &keys, f, None);
            ends.and_then(at).unwrap_or(neutral)
        }
    }
}

/// A fixed sample under the effect of a preset that is no particle effect's.
fn sampled(p: &Preset) -> Vec<Node> {
    let still = |name: &str, neutral: f64| late(p, name, neutral);
    let plain = || vec![Node::Items(sample((0.0, 0.0), 255))];
    let scope = |kind: ScopeKind, nodes: Vec<Node>| Node::Scope(Scope { kind, bounds: [0; 4], nodes, tag: 0 });
    match p.effect_type {
        FxType::ColourTransform => {
            let mult = ["multRed", "multGreen", "multBlue", "multAlpha"].map(|n| still(n, 1.0));
            let add = ["addRed", "addGreen", "addBlue", "addAlpha"].map(|n| still(n, 0.0));
            vec![scope(ScopeKind::Flatten(ColourTransform { mult, add }), plain())]
        }
        FxType::Blur => {
            // A radius is in pixels of the full output; the thumbnail is a quarter of that size.
            let radius = still("radius", 0.0) / 4.0;
            let radial = p.fixed.get("radial").and_then(Value::as_bool).unwrap_or(true);
            let angle = (!radial).then(|| still("angle", 0.0));
            vec![scope(ScopeKind::Blur { radius, angle }, plain())]
        }
        FxType::Shake => {
            let reach = 4.0 + still("amplitude", 0.0).min(4.0) * 6.0;
            let axis = p.fixed.get("axis").and_then(|a| serde_json::from_value(a.clone()).ok());
            let (x, y) = match axis.unwrap_or(ShakeAxis::Xy) {
                ShakeAxis::X => (1.0, 0.0),
                ShakeAxis::Y => (0.0, 1.0),
                ShakeAxis::Z => (0.5, 0.5),
                ShakeAxis::Xy | ShakeAxis::Xyz => (1.0, 1.0),
            };
            let at = |d: f64, a: u8| Node::Items(sample((x * reach * d, y * reach * d * 0.6), a));
            vec![at(-1.0, 70), at(0.7, 110), at(0.0, 255)]
        }
        FxType::DropShadow => {
            let get = |n: &str| p.fixed.get(n).cloned().unwrap_or(Value::Null);
            let colour = serde_json::from_value::<Colour>(get("colour")).map_or([0, 0, 0, 255], |c| c.channels());
            let opacity = get("opacity").as_f64().unwrap_or(50.0) as u8;
            let d = serde_json::from_value::<AxesTransform>(get("transform"))
                .map_or((1.0, -1.0), |t| (t.origin.x.clamp(-2.0, 2.0), t.origin.y.clamp(-2.0, 2.0)));
            let kind = ScopeKind::Silhouette { colour: [colour[0], colour[1], colour[2]], opacity: opacity.min(100) };
            let shadow = scope(kind, vec![Node::Items(sample((d.0 * 8.0, -d.1 * 8.0), 255))]);
            let hidden = get("hideElements") == Value::Bool(true);
            if hidden { vec![shadow] } else { std::iter::once(shadow).chain(plain()).collect() }
        }
        FxType::Clipping => {
            let inverted = p.fixed.get("inverted") == Some(&Value::Bool(true));
            let mask = vec![Node::Items(sample((0.0, 0.0), 255).split_off(1))];
            vec![scope(ScopeKind::Clip { mask, inverted }, plain())]
        }
        FxType::Skeleton | FxType::NatureParticles | FxType::ActionParticles => plain(),
    }
}

/// What is behind a thumbnail's sample.
const PAPER: [u8; 4] = [0xF4, 0xF4, 0xF4, 0xFF];

/// A thumbnail's nodes drawn by the final renderer as a base64 PNG.
///
/// # Errors
/// `render.failed`; `command.timeout` when the caller no longer waits.
fn drawn(mut nodes: Vec<Node>, paper: [u8; 4]) -> Result<String, CommandError> {
    super::render::observe_cancel()?;
    let failed = |e: String| err("render.failed", e, json!({}));
    tt_render::scope::fit(&mut nodes, [0, 0, THUMB.0 as i32, THUMB.1 as i32]);
    let options = tt_render::Options::default();
    let pixels =
        tt_render::render_nodes(THUMB, paper, &nodes, options, &mut |_| Ok(())).map_err(|e| failed(e.to_string()))?;
    let png = tt_render::encode_png(&pixels, THUMB.0, THUMB.1).map_err(|e| failed(e.to_string()))?;
    Ok(tt_persist::b64::encode(&png))
}

#[cfg(test)]
mod tests {
    use super::super::fx_params::Domain;
    use super::*;

    /// Every built-in preset of the table passes its own check, is drawn, and stands apart from the others.
    #[test]
    fn every_built_in_preset_is_valid_and_has_its_own_picture() {
        let all: Vec<&Preset> = builtins().iter().filter(|p| !p.effect_type.is_particles()).collect();
        assert_eq!(all.len(), 15, "a preset of the table was dropped by its check");
        let pictures: BTreeSet<String> = all.iter().map(|p| drawn(sampled(p), PAPER).unwrap()).collect();
        assert_eq!(pictures.len(), all.len(), "two presets have the same picture");
        for p in all {
            assert_eq!(p.source, Source::Builtin);
            let takes = p.effect_type.params().iter().map(|q| (q.name, q.animatable, q.domain));
            for (name, animatable, domain) in takes {
                let named = if animatable { p.dynamic.contains_key(name) } else { p.fixed.contains_key(name) };
                assert!(named || matches!(domain, Domain::Transform), "{} leaves {name} as it is", p.id);
            }
        }
    }

    /// A stored library keeps its order and its next number; what is not a preset is left out.
    #[test]
    fn a_stored_library_is_read_back_and_its_faults_are_left_out() {
        let mut lib = Library::default();
        for name in ["One", "Two"] {
            let body = json!({ "name": name, "effectType": "blur", "dynamic": { "radius": { "value": 3 } } });
            let mut p: Preset = serde_json::from_value(body).unwrap();
            check(&mut p, "").unwrap();
            lib.put(p);
        }
        lib.presets.remove(0);
        let mut v = serde_json::to_value(&lib).unwrap();
        assert_eq!(from_stored(&v).0, lib);
        v["presets"].as_array_mut().unwrap().extend([
            json!({ "id": "user.9", "name": "Bad", "effectType": "blur", "dynamic": { "radius": { "value": 101 } } }),
            json!({ "id": "other", "name": "Bad", "effectType": "blur" }),
            json!(7),
        ]);
        assert_eq!(from_stored(&v).0, lib);
    }
}
