//! The effect types and their parameters as one table (06 §2.1, §2.2, §3, §8.4; M7 C7.2a): `fx.types.*` publishes it,
//! and every command that takes a parameter's value checks the value against it, so the schema an agent reads is the one
//! its values are held to (06 §8.1 items 2 and 3).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_anim::node::NodeData;
use tt_anim::num::tidy;
use tt_model::entities::effect::{
    AxesTransform, BlurParams, ClippingParams, ColourTransformParams, DropShadowParams, ParticleType, ShakeParams,
};
use tt_model::entities::element::{Element, ElementType, ParamSlot};
use tt_model::value::Colour;
use tt_registry::{CommandError, codes, command};

use super::anim_common::MAX_DISTANCE;
use super::timing::err;
use crate::cx::Cx;

/// An effect type as the `fx` commands name it (06 §2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FxType {
    /// Skeleton (05 §13).
    Skeleton,
    /// Colour Transform.
    ColourTransform,
    /// Clipping.
    Clipping,
    /// Drop Shadow.
    DropShadow,
    /// Blur.
    Blur,
    /// Shake.
    Shake,
    /// Natural-phenomena particles.
    NatureParticles,
    /// Action and impact particles.
    ActionParticles,
}

impl FxType {
    /// Every type, in the catalogue's order.
    pub(crate) const ALL: [Self; 8] = [
        Self::Skeleton,
        Self::ColourTransform,
        Self::Clipping,
        Self::DropShadow,
        Self::Blur,
        Self::Shake,
        Self::NatureParticles,
        Self::ActionParticles,
    ];

    /// The type of an element, `None` when it is not an effect.
    pub(crate) const fn of(t: ElementType) -> Option<Self> {
        Some(match t {
            ElementType::Skeleton => Self::Skeleton,
            ElementType::ColourTransform => Self::ColourTransform,
            ElementType::Clipping => Self::Clipping,
            ElementType::DropShadow => Self::DropShadow,
            ElementType::Blur => Self::Blur,
            ElementType::Shake => Self::Shake,
            ElementType::ParticleNature => Self::NatureParticles,
            ElementType::ParticleImpact => Self::ActionParticles,
            _ => return None,
        })
    }

    pub(crate) const fn element_type(self) -> ElementType {
        match self {
            Self::Skeleton => ElementType::Skeleton,
            Self::ColourTransform => ElementType::ColourTransform,
            Self::Clipping => ElementType::Clipping,
            Self::DropShadow => ElementType::DropShadow,
            Self::Blur => ElementType::Blur,
            Self::Shake => ElementType::Shake,
            Self::NatureParticles => ElementType::ParticleNature,
            Self::ActionParticles => ElementType::ParticleImpact,
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Skeleton => "skeleton",
            Self::ColourTransform => "colourTransform",
            Self::Clipping => "clipping",
            Self::DropShadow => "dropShadow",
            Self::Blur => "blur",
            Self::Shake => "shake",
            Self::NatureParticles => "natureParticles",
            Self::ActionParticles => "actionParticles",
        }
    }

    pub(crate) const fn display_name(self) -> &'static str {
        match self {
            Self::Skeleton => "Skeleton",
            Self::ColourTransform => "Colour Transform",
            Self::Clipping => "Clipping",
            Self::DropShadow => "Drop Shadow",
            Self::Blur => "Blur",
            Self::Shake => "Shake",
            Self::NatureParticles => "Natural-phenomena Particles",
            Self::ActionParticles => "Action Particles",
        }
    }

    /// Whether the effect is made of blocks (06 §2.2 *sequenced*).
    pub(crate) const fn is_particles(self) -> bool {
        matches!(self, Self::NatureParticles | Self::ActionParticles)
    }

    /// Whether it can loop (06 §2.6).
    pub(crate) const fn loopable(self) -> bool {
        !self.is_particles()
    }

    /// Its parameter elements (06 §2.3).
    pub(crate) const fn slots(self) -> &'static [ParamSlot] {
        match self {
            Self::Skeleton => &[ParamSlot::Bones, ParamSlot::Skin],
            Self::Clipping => &[ParamSlot::Mask],
            Self::NatureParticles | Self::ActionParticles => &[ParamSlot::Sprites],
            _ => &[],
        }
    }

    /// Its parameters (06 §3).
    pub(crate) const fn params(self) -> &'static [Param] {
        match self {
            Self::ColourTransform => COLOUR,
            Self::Clipping => CLIPPING,
            Self::DropShadow => SHADOW,
            Self::Blur => BLUR,
            Self::Shake => SHAKE,
            // A skeleton's settings are the `anim` commands' (06 §3.1); a particle effect's belong to its blocks.
            Self::Skeleton | Self::NatureParticles | Self::ActionParticles => &[],
        }
    }

    /// The names of its animatable parameters, in the table's order.
    pub(crate) fn animatable(self) -> impl Iterator<Item = &'static Param> {
        self.params().iter().filter(|p| p.animatable)
    }

    /// Its parameter of a name.
    ///
    /// # Errors
    /// `fx.unknownParameter`.
    pub(crate) fn param(self, name: &str, pointer: &str) -> Result<&'static Param, CommandError> {
        self.params().iter().find(|p| p.name == name).ok_or_else(|| {
            err(
                "fx.unknownParameter",
                format!("{} has no parameter `{name}`", self.display_name()),
                json!({ "pointer": pointer, "param": name, "effectType": self.as_str(),
                        "known": self.params().iter().map(|p| p.name).collect::<Vec<_>>() }),
            )
            .hint("fx.types.get lists the parameters of an effect type")
        })
    }

    /// The particle types it offers, its default first (06 §3.8.1); empty for every other type.
    pub(crate) const fn particle_types(self) -> &'static [ParticleType] {
        use ParticleType as P;
        match self {
            Self::NatureParticles => &[P::Rain, P::Snow, P::Hail, P::Fog, P::Cloud, P::Eruption],
            Self::ActionParticles => &[P::Shatter, P::Magic, P::Explosion, P::Splash, P::Fire, P::Celestial],
            _ => &[],
        }
    }

    /// The default value of every parameter: what a new element of the type stores.
    pub(crate) fn defaults(self) -> Map<String, Value> {
        let of = |v: Result<Value, serde_json::Error>| v.ok().and_then(|v| v.as_object().cloned()).unwrap_or_default();
        match self {
            Self::ColourTransform => of(serde_json::to_value(ColourTransformParams::default())),
            Self::Clipping => of(serde_json::to_value(ClippingParams::default())),
            Self::DropShadow => of(serde_json::to_value(DropShadowParams::default())),
            Self::Blur => of(serde_json::to_value(BlurParams::default())),
            Self::Shake => of(serde_json::to_value(ShakeParams::default())),
            _ => Map::new(),
        }
    }
}

/// What a parameter's value may be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Domain {
    /// A number of a range.
    Number(f64, f64),
    /// A whole number of a range.
    Int(i32, i32),
    Bool,
    Choice(&'static [&'static str]),
    /// `#RRGGBB`; an alpha is accepted and ignored.
    Colour,
    /// `{xAxis, yAxis, origin}`.
    Transform,
}

/// One parameter of an effect type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Param {
    pub name: &'static str,
    pub domain: Domain,
    pub unit: Option<&'static str>,
    pub animatable: bool,
    pub(crate) about: &'static str,
}

const fn param(name: &'static str, domain: Domain, unit: Option<&'static str>, about: &'static str) -> Param {
    Param { name, domain, unit, animatable: false, about }
}

const fn animated(name: &'static str, domain: Domain, unit: Option<&'static str>, about: &'static str) -> Param {
    Param { name, domain, unit, animatable: true, about }
}

const FACTOR: Domain = Domain::Number(0.0, 1.0);
const OFFSET: Domain = Domain::Int(-255, 255);

const COLOUR: &[Param] = &[
    animated("multRed", FACTOR, None, "Factor of the red channel."),
    animated("multGreen", FACTOR, None, "Factor of the green channel."),
    animated("multBlue", FACTOR, None, "Factor of the blue channel."),
    animated("multAlpha", FACTOR, None, "Factor of the opacity."),
    animated("addRed", OFFSET, None, "Added to red after the factor."),
    animated("addGreen", OFFSET, None, "Added to green after the factor."),
    animated("addBlue", OFFSET, None, "Added to blue after the factor."),
    animated("addAlpha", OFFSET, None, "Added to the opacity after the factor."),
    param("flatten", Domain::Bool, None, "Make one picture of the elements first, then change that."),
];

const CLIPPING: &[Param] =
    &[param("inverted", Domain::Bool, None, "Show the elements outside the mask instead of inside it.")];

const SHADOW: &[Param] = &[
    param(
        "parentColourTransformMode",
        Domain::Choice(&["drawingsOnly", "drawingsAndShadow", "shadowOnly"]),
        None,
        "What a Colour Transform above the effect changes.",
    ),
    param("colour", Domain::Colour, None, "The shadow's colour; its alpha is ignored."),
    param("opacity", Domain::Int(0, 100), Some("percent"), "The shadow's opacity."),
    param("hideElements", Domain::Bool, None, "Draw the shadow without the elements."),
    param("transform", Domain::Transform, Some("fields"), "The shadow's place, scale and skew in the effect's space."),
];

const BLUR: &[Param] = &[
    param("radial", Domain::Bool, None, "Blur alike in all directions (off: along the angle)."),
    animated("radius", Domain::Number(0.0, 100.0), Some("pixels"), "Strength, in pixels of the full output size."),
    animated(
        "angle",
        Domain::Number(0.0, 360.0),
        Some("degrees"),
        "Direction when not radial: 0 east, counter-clockwise.",
    ),
];

const SHAKE: &[Param] = &[
    param("axis", Domain::Choice(&["x", "y", "xy", "z", "xyz"]), None, "The directions the elements move in."),
    param("waveTime", Domain::Int(1, 999), Some("frames"), "Frames of one full swing."),
    param("decayHalfLifeFrames", Domain::Number(0.1, 999.0), Some("frames"), "Frames until the swing is half as wide."),
    animated(
        "amplitude",
        Domain::Number(0.0, 100.0),
        Some("fields"),
        "Widest displacement; each keyframe is a new jolt.",
    ),
];

/// The settings of a particle block that are the same at every frame (06 §3.8.3). `maxParticles` is held to its type's
/// greatest, and the frames to what the block's neighbours leave (`fx_block`).
pub(crate) const BLOCK_FIXED: &[Param] = &[
    param(
        "background",
        Domain::Choice(&["transparent", "darkSkyGradient", "lightSkyGradient"]),
        None,
        "A sky over the whole frame behind the particles.",
    ),
    param(
        "simulationStart",
        Domain::Int(-998, 100_000),
        Some("frames"),
        "First frame simulated: up to 999 before the first one shown.",
    ),
    param("firstFrame", Domain::Int(1, 100_000), Some("frames"), "First frame shown."),
    param("duration", Domain::Int(1, 100_000), Some("frames"), "Frames shown; the blocks after it move."),
    param("maxParticles", Domain::Int(0, 3000), None, "The most particles alive at once; births beyond it are lost."),
    param("lifetimeFrames", Domain::Int(-1, 512), Some("frames"), "The age a particle may reach; -1: any."),
    param("fade", Domain::Bool, None, "Particles fade as they near that age and after landing."),
    param("areaWidth", AREA, Some("particleUnits"), "Width of the region."),
    param("areaHeight", AREA, Some("particleUnits"), "Height of the region, from the effect's origin up."),
    param("areaDepth", AREA, Some("particleUnits"), "Depth of the region."),
    param("floorLevel", AREA, Some("particleUnits"), "Height of the floor above the region's bottom."),
];

const AREA: Domain = Domain::Number(0.0, 1999.0);
const DIRECTION: Domain = Domain::Number(-1000.0, 1000.0);

/// The values of a particle block that take keyframes (06 §3.8.4), in the model's order.
pub(crate) const BLOCK_VALUES: &[Param] = &[
    animated("intensity", Domain::Number(0.0, 999.0), None, "Particles born a frame."),
    animated("scale", Domain::Number(0.0, 199.0), Some("percent"), "Sprite size."),
    animated("bounciness", Domain::Number(0.0, 99.0), Some("percent"), "The part of the speed a bounce keeps."),
    animated("speedMin", Domain::Number(0.0, 199.0), Some("particleUnitsPerFrame"), "Least speed at birth."),
    animated("speedMax", Domain::Number(0.0, 199.0), Some("particleUnitsPerFrame"), "Greatest speed at birth."),
    animated("directionEW", DIRECTION, None, "Direction of emission and wind: east."),
    animated("directionNS", DIRECTION, None, "Direction of emission and wind: up."),
    animated("directionFB", DIRECTION, None, "Direction of emission and wind: towards the camera."),
];

/// The range of an animatable effect parameter by channel name: the names differ between the types, so the function
/// editor's commands find it without the element (one range for both ways to one value).
pub(crate) fn channel_range(channel: &str) -> Option<(f64, f64)> {
    FxType::ALL.iter().flat_map(|t| t.animatable()).find(|p| p.name == channel).and_then(Param::range)
}

/// The animatable parameter `channel` of an element of type `t`.
pub(crate) fn animated_param(t: ElementType, channel: &str) -> Option<&'static Param> {
    FxType::of(t)?.animatable().find(|p| p.name == channel)
}

/// The constant of an effect's animatable parameter, `None` for every other channel.
pub(crate) fn constant_of(e: &Element, channel: &str) -> Option<f64> {
    let p = animated_param(*e.element_type(), channel)?;
    constants(e, FxType::of(*e.element_type())?).get(p.name)?.as_f64()
}

impl Param {
    /// The range of a number.
    pub(crate) fn range(&self) -> Option<(f64, f64)> {
        match self.domain {
            Domain::Number(a, b) => Some((a, b)),
            Domain::Int(a, b) => Some((f64::from(a), f64::from(b))),
            _ => None,
        }
    }

    /// A number of this parameter as JSON: a whole one without a fraction part where the parameter is whole.
    pub(crate) fn number(&self, v: f64) -> Value {
        let v = tidy(v);
        if matches!(self.domain, Domain::Int(..)) && v == v.round() { json!(v as i64) } else { json!(v) }
    }

    /// A value the parameter can be constant at: a whole parameter's fraction between two keyframes is rounded.
    pub(crate) fn constant(&self, v: f64) -> Value {
        if matches!(self.domain, Domain::Int(..)) { json!(v.round() as i64) } else { json!(tidy(v)) }
    }

    /// The value a keyframe made from a curve's takes: a whole one where the parameter is whole.
    pub(crate) fn stored(&self, v: f64) -> f64 {
        if matches!(self.domain, Domain::Int(..)) { v.round() } else { tidy(v) }
    }

    /// The parameter as a JSON Schema property.
    fn schema(&self, default: Option<&Value>) -> Value {
        let mut m = Map::new();
        match self.domain {
            Domain::Number(a, b) => {
                m.insert("type".into(), json!("number"));
                m.insert("minimum".into(), json!(a));
                m.insert("maximum".into(), json!(b));
            }
            Domain::Int(a, b) => {
                m.insert("type".into(), json!("integer"));
                m.insert("minimum".into(), json!(a));
                m.insert("maximum".into(), json!(b));
            }
            Domain::Bool => {
                m.insert("type".into(), json!("boolean"));
            }
            Domain::Choice(list) => {
                m.insert("enum".into(), json!(list));
            }
            Domain::Colour => {
                m.insert("type".into(), json!("string"));
                m.insert("pattern".into(), json!(tt_model::value::COLOUR_PATTERN));
            }
            Domain::Transform => {
                let point = json!({ "type": "object", "required": ["x", "y"], "additionalProperties": false,
                    "properties": { "x": { "type": "number", "minimum": -MAX_DISTANCE, "maximum": MAX_DISTANCE },
                                    "y": { "type": "number", "minimum": -MAX_DISTANCE, "maximum": MAX_DISTANCE } } });
                m.insert("type".into(), json!("object"));
                m.insert("required".into(), json!(["xAxis", "yAxis", "origin"]));
                m.insert("additionalProperties".into(), json!(false));
                m.insert("properties".into(), json!({ "xAxis": point, "yAxis": point, "origin": point }));
            }
        }
        if let Some(u) = self.unit {
            m.insert("unit".into(), json!(u));
        }
        if let Some(d) = default {
            m.insert("default".into(), d.clone());
        }
        m.insert("animatable".into(), json!(self.animatable));
        m.insert("description".into(), json!(self.about));
        Value::Object(m)
    }

    /// Checks a number: in range, or held to it when `clamp` (its name then goes into `clamped`).
    ///
    /// # Errors
    /// `fx.valueBelowMinimum`, `fx.valueAboveMaximum`; `arg.invalid` for a fraction of a whole parameter.
    pub(crate) fn check_number(
        &self,
        v: f64,
        clamp: bool,
        clamped: &mut Vec<String>,
        pointer: &str,
    ) -> Result<f64, CommandError> {
        let Some((min, max)) = self.range() else { return Err(self.wrong(pointer, "a number")) };
        self.check_whole(v, pointer)?;
        if (min..=max).contains(&v) {
            return Ok(v);
        }
        if clamp {
            if !clamped.iter().any(|c| c == self.name) {
                clamped.push(self.name.to_owned());
            }
            return Ok(v.clamp(min, max));
        }
        let code = if v < min { "fx.valueBelowMinimum" } else { "fx.valueAboveMaximum" };
        let side = if v < min { format!("below its minimum {min}") } else { format!("above its maximum {max}") };
        Err(err(
            code,
            format!("`{}` {v} is {side}", self.name),
            json!({ "pointer": pointer, "param": self.name, "value": v, "min": min, "max": max }),
        )
        .hint("clamp: true holds values to their range"))
    }

    /// Whether it takes whole numbers only.
    pub(crate) fn whole(&self) -> bool {
        matches!(self.domain, Domain::Int(..))
    }

    /// `arg.invalid` for a fraction of a whole parameter.
    pub(crate) fn check_whole(&self, v: f64, pointer: &str) -> Result<(), CommandError> {
        if self.whole() && v != v.round() { Err(self.wrong(pointer, "a whole number")) } else { Ok(()) }
    }

    fn wrong(&self, pointer: &str, what: &str) -> CommandError {
        err(
            codes::ARG_INVALID,
            format!("`{}` takes {what}", self.name),
            json!({ "pointer": pointer, "param": self.name }),
        )
    }

    /// Checks one value and gives the form it is stored in.
    ///
    /// # Errors
    /// [`Param::check_number`]'s; `arg.invalid` for a value of another kind.
    pub(crate) fn check(
        &self,
        v: &Value,
        clamp: bool,
        clamped: &mut Vec<String>,
        pointer: &str,
    ) -> Result<Value, CommandError> {
        match self.domain {
            Domain::Number(..) | Domain::Int(..) => {
                let n = v.as_f64().ok_or_else(|| self.wrong(pointer, "a number"))?;
                let n = self.check_number(n, clamp, clamped, pointer)?;
                Ok(match self.domain {
                    Domain::Int(..) => json!(n as i64),
                    _ => json!(n),
                })
            }
            Domain::Bool => v.as_bool().map(Value::Bool).ok_or_else(|| self.wrong(pointer, "true or false")),
            Domain::Choice(list) => match v.as_str() {
                Some(s) if list.contains(&s) => Ok(v.clone()),
                _ => Err(self.wrong(pointer, &format!("one of {}", list.join(", ")))),
            },
            Domain::Colour => {
                let c = v
                    .as_str()
                    .and_then(|s| Colour::parse(s).ok())
                    .ok_or_else(|| self.wrong(pointer, "a colour #RRGGBB"))?;
                let [r, g, b, _] = c.channels();
                Ok(json!(Colour::rgba(r, g, b, 255)))
            }
            Domain::Transform => {
                let t: AxesTransform = serde_json::from_value(v.clone())
                    .map_err(|_| self.wrong(pointer, "{xAxis: {x, y}, yAxis: {x, y}, origin: {x, y}}"))?;
                let held = check_axes(t, clamp, pointer)?;
                if held != t && !clamped.iter().any(|c| c == self.name) {
                    clamped.push(self.name.to_owned());
                }
                Ok(json!(held))
            }
        }
    }
}

/// A shadow transform with every number within 10^6 fields either way (SI-101's distance), held to it when `clamp`.
///
/// # Errors
/// `fx.valueBelowMinimum`, `fx.valueAboveMaximum`.
pub(crate) fn check_axes(mut t: AxesTransform, clamp: bool, pointer: &str) -> Result<AxesTransform, CommandError> {
    for (p, name) in [(&mut t.x_axis, "xAxis"), (&mut t.y_axis, "yAxis"), (&mut t.origin, "origin")] {
        for (v, axis) in [(&mut p.x, "x"), (&mut p.y, "y")] {
            if v.abs() <= MAX_DISTANCE {
                continue;
            }
            if !clamp {
                let code = if *v < 0.0 { "fx.valueBelowMinimum" } else { "fx.valueAboveMaximum" };
                return Err(err(
                    code,
                    format!("`transform` {name}.{axis} {v} is outside ±{MAX_DISTANCE}"),
                    json!({ "pointer": format!("{pointer}/{name}/{axis}"), "param": "transform", "value": *v,
                            "min": -MAX_DISTANCE, "max": MAX_DISTANCE }),
                ));
            }
            *v = v.clamp(-MAX_DISTANCE, MAX_DISTANCE);
        }
    }
    Ok(t)
}

/// The stored constant of every parameter of effect `e` (a missing one at its default).
pub(crate) fn constants(e: &Element, ty: FxType) -> Map<String, Value> {
    let mut out = ty.defaults();
    for (k, v) in e.params().iter().flatten() {
        if out.contains_key(k) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// An animatable parameter's value at cycle frame `t`: its curve held to the range, else its constant.
pub(crate) fn value_at(data: &NodeData, constants: &Map<String, Value>, p: &Param, t: f64) -> f64 {
    let constant = constants.get(p.name).and_then(Value::as_f64).unwrap_or(0.0);
    super::render_tree::value(data, p.name, constant, t, p.range().unwrap_or((f64::MIN, f64::MAX)))
}

/// Every parameter's value at cycle frame `t`.
pub(crate) fn values_at(data: &NodeData, constants: &Map<String, Value>, ty: FxType, t: f64) -> Map<String, Value> {
    ty.params()
        .iter()
        .filter_map(|p| {
            let v = if p.animatable {
                p.number(value_at(data, constants, p, t))
            } else {
                constants.get(p.name).cloned()?
            };
            Some((p.name.to_owned(), v))
        })
        .collect()
}

// ----- fx.types.list / fx.types.get ---------------------------------------------------------------------------------

/// The flags of an effect type (06 §2.2).
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Flags {
    /// The elements under it are always made one picture first. A Colour Transform does so only while its `flatten` is
    /// on, which `fx.get` reports per effect.
    compositing: bool,
    /// It moves the elements under it.
    transform: bool,
    /// It can repeat its animation.
    loopable: bool,
    /// It is made of blocks.
    sequenced: bool,
    /// It has parameters that take keyframes.
    animatable: bool,
}

/// One effect type (06 §8.4).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TypeDescriptor {
    /// The type.
    #[serde(rename = "type")]
    ty: FxType,
    /// Its name in the application.
    display_name: &'static str,
    /// What it does.
    flags: Flags,
    /// Its parameter elements.
    slots: Vec<ParamSlot>,
    /// A JSON Schema of its parameters; `animatable` and `unit` beside the usual members.
    params_schema: Value,
    /// Particle effects: the particle types it offers. `null` for every other type.
    particle_types: Option<Vec<ParticleTypeInfo>>,
}

/// One particle type of a particle effect.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ParticleTypeInfo {
    /// The type.
    #[serde(rename = "type")]
    ty: ParticleType,
    /// The most particles one block may hold.
    max_particles: u32,
    /// Its variants, the default first; empty for a type without.
    variants: Vec<&'static str>,
    /// A JSON Schema of a block's settings and keyframed values, each with the type's default; `animatable` and `unit`
    /// beside the usual members. The frames have no default.
    params_schema: Value,
    /// The sprite sets a block of it may use, its own first (`fx.spriteSet.list`).
    sprite_sets: Vec<&'static str>,
    /// The numbers of its behaviour that no command changes.
    constants: Vec<TypeConstant>,
}

/// A number of a particle type's own.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct TypeConstant {
    /// Its name.
    name: &'static str,
    /// Its value.
    value: f64,
    /// What it is.
    about: &'static str,
}

/// What a new block of a type has, by parameter name; the frames depend on where it goes.
fn block_defaults(ty: ParticleType) -> Map<String, Value> {
    let Some(kind) = tt_fx::types::Kind::new(ty, None) else { return Map::new() };
    let d = kind.defaults();
    let ([width, height, depth], [ew, ns, fb]) = (d.area, d.values.direction);
    [
        ("background", json!("transparent")),
        ("maxParticles", json!(d.max_particles)),
        ("lifetimeFrames", json!(d.lifetime)),
        ("fade", json!(d.fade)),
        ("areaWidth", json!(width)),
        ("areaHeight", json!(height)),
        ("areaDepth", json!(depth)),
        ("floorLevel", json!(d.floor)),
        ("intensity", json!(d.values.intensity)),
        ("scale", json!(d.values.scale)),
        ("bounciness", json!(d.values.bounciness)),
        ("speedMin", json!(d.values.speed_min)),
        ("speedMax", json!(d.values.speed_max)),
        ("directionEW", json!(ew)),
        ("directionNS", json!(ns)),
        ("directionFB", json!(fb)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

fn particle_type(ty: ParticleType, defaults: bool) -> ParticleTypeInfo {
    use tt_fx::types::{Kind, cap, variants};
    let values = if defaults { block_defaults(ty) } else { Map::new() };
    let of = |p: &Param| {
        let most = Param { domain: Domain::Int(0, i32::try_from(cap(ty)).unwrap_or(i32::MAX)), ..*p };
        let p = if p.name == "maxParticles" { &most } else { p };
        (p.name.to_owned(), p.schema(values.get(p.name)))
    };
    let properties: Map<String, Value> = BLOCK_FIXED.iter().chain(BLOCK_VALUES).map(of).collect();
    let constants = Kind::new(ty, None).map_or(&[][..], |k| k.constants());
    ParticleTypeInfo {
        ty,
        max_particles: cap(ty),
        variants: variants(ty).to_vec(),
        params_schema: json!({ "type": "object", "additionalProperties": false, "properties": properties }),
        sprite_sets: sprite_sets(ty),
        constants: constants.iter().map(|c| TypeConstant { name: c.name, value: c.value, about: c.about }).collect(),
    }
}

/// The sets for a particle type, the one a new block has first.
fn sprite_sets(ty: ParticleType) -> Vec<&'static str> {
    use crate::sprites;
    let own = tt_fx::types::Kind::new(ty, None).map_or("", sprites::default_set);
    let fit = sprites::sets().iter().filter(|s| s.fits(ty)).map(|s| s.id.as_str());
    std::iter::once(own).chain(fit.filter(|id| *id != own)).collect()
}

fn particle_types(ty: FxType, defaults: bool) -> Option<Vec<ParticleTypeInfo>> {
    let list = ty.particle_types();
    (!list.is_empty()).then(|| list.iter().map(|t| particle_type(*t, defaults)).collect())
}

fn descriptor(ty: FxType, defaults: bool) -> TypeDescriptor {
    let values = ty.defaults();
    let properties: Map<String, Value> =
        ty.params().iter().map(|p| (p.name.to_owned(), p.schema(values.get(p.name).filter(|_| defaults)))).collect();
    TypeDescriptor {
        ty,
        display_name: ty.display_name(),
        flags: Flags {
            compositing: matches!(ty, FxType::Clipping | FxType::Blur),
            transform: matches!(ty, FxType::Shake | FxType::Skeleton),
            loopable: ty.loopable(),
            sequenced: ty.is_particles(),
            animatable: ty.is_particles() || ty.animatable().next().is_some(),
        },
        slots: ty.slots().to_vec(),
        params_schema: json!({ "type": "object", "additionalProperties": false, "properties": properties }),
        particle_types: particle_types(ty, defaults),
    }
}

fn yes() -> bool {
    true
}

/// `fx.types.list` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TypesListParams {
    /// Only this type.
    #[serde(default)]
    effect_type: Option<FxType>,
    /// Include each parameter's default.
    #[serde(default = "yes")]
    include_defaults: bool,
}

/// `{types}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct TypesResult {
    /// The types, in the catalogue's order.
    types: Vec<TypeDescriptor>,
}

#[command(
    id = "fx.types.list",
    kind = query,
    label = "List effect types",
    scopes = [read],
    example(title = "Every effect type with its parameters", params = "{}"),
    example(title = "Only Blur", params = r#"{"effectType": "blur"}"#),
    gui = "the Effect tools palette and the effects' properties (06 §2.5, §2.11; M7 C7.2b)",
)]
pub(crate) fn fx_types_list(_cx: &mut Cx, p: TypesListParams) -> Result<TypesResult, CommandError> {
    let wanted = |t: &FxType| p.effect_type.is_none_or(|w| w == *t);
    Ok(TypesResult {
        types: FxType::ALL.into_iter().filter(wanted).map(|t| descriptor(t, p.include_defaults)).collect(),
    })
}

/// `fx.types.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TypesGetParams {
    /// The type.
    effect_type: FxType,
    /// Only this particle type of a particle effect.
    #[serde(default)]
    particle_type: Option<String>,
}

#[command(
    id = "fx.types.get",
    kind = query,
    label = "Describe an effect type",
    scopes = [read],
    example(title = "The parameters of Shake", params = r#"{"effectType": "shake"}"#),
    gui = "Properties: an effect's page, its fields' ranges and which can be animated (M7 C7.2b); the Effect tools palette reads fx.types.list",
)]
pub(crate) fn fx_types_get(_cx: &mut Cx, p: TypesGetParams) -> Result<TypeDescriptor, CommandError> {
    let mut d = descriptor(p.effect_type, true);
    if let Some(name) = &p.particle_type {
        let list = d.particle_types.take().unwrap_or_default();
        let known: Vec<Value> = list.iter().map(|i| json!(i.ty)).collect();
        let one: Vec<ParticleTypeInfo> = list.into_iter().filter(|i| json!(i.ty) == json!(name)).collect();
        if one.is_empty() {
            return Err(err(
                "fx.particleTypeInvalid",
                format!("{} has no particle type `{name}`", p.effect_type.display_name()),
                json!({ "pointer": "/particleType", "particleType": name, "known": known }),
            ));
        }
        d.particle_types = Some(one);
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tt_model::entities::effect::DYNAMIC_PARAMS;

    /// The table names exactly the stored members, marks exactly the model's channels as animatable, and every default
    /// passes its own check unchanged.
    #[test]
    fn the_table_is_the_models() {
        for ty in FxType::ALL {
            let defaults = ty.defaults();
            let names: Vec<&str> = ty.params().iter().map(|p| p.name).collect();
            let mut stored: Vec<&str> = defaults.keys().map(String::as_str).collect();
            let mut sorted = names.clone();
            sorted.sort_unstable();
            stored.sort_unstable();
            assert_eq!(sorted, stored, "{ty:?}");
            if ty != FxType::Skeleton {
                let channels = ty.element_type().allowed_channels();
                assert_eq!(ty.animatable().map(|p| p.name).collect::<Vec<_>>(), channels, "{ty:?}");
            }
            for p in ty.params() {
                let mut clamped = Vec::new();
                let v = p.check(&defaults[p.name], false, &mut clamped, "/x").unwrap();
                assert_eq!((&v, clamped.len()), (&defaults[p.name], 0), "{ty:?} {}", p.name);
            }
        }
    }

    /// A block's table is the model's: the fixed settings are its stored members, the keyframed values its names and
    /// ranges, and the defaults of every type pass their own check.
    #[test]
    fn the_block_table_is_the_models() {
        let stored: Vec<(&str, f64, f64)> = DYNAMIC_PARAMS.to_vec();
        let own: Vec<(&str, f64, f64)> =
            BLOCK_VALUES.iter().map(|p| p.range().map(|(a, b)| (p.name, a, b)).unwrap()).collect();
        assert_eq!(own, stored);
        for ty in FxType::ALL.into_iter().flat_map(|t| t.particle_types()) {
            let defaults = block_defaults(*ty);
            for p in BLOCK_FIXED.iter().chain(BLOCK_VALUES) {
                let Some(v) = defaults.get(p.name) else {
                    assert!(["simulationStart", "firstFrame", "duration"].contains(&p.name), "{}", p.name);
                    continue;
                };
                assert_eq!(p.check(v, false, &mut Vec::new(), "/x").unwrap(), *v, "{ty:?} {}", p.name);
            }
            assert!(defaults["maxParticles"].as_u64().unwrap() <= u64::from(tt_fx::types::cap(*ty)));
        }
    }

    /// Channel names are unique across the types, so a range is found by name alone.
    #[test]
    fn channel_names_are_unique() {
        let mut all: Vec<&str> = FxType::ALL.iter().flat_map(|t| t.animatable().map(|p| p.name)).collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
        assert_eq!(channel_range("radius"), Some((0.0, 100.0)));
        assert_eq!(channel_range("rotation"), None);
    }
}
