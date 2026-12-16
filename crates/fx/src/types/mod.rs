//! The particle types (06 §3.8.5): what each is by default, and its rules over the engine, one file a family.

mod falling;

use tt_model::entities::effect::ParticleType;

use crate::engine::{Rule, Values};

/// A block's fixed parameters by default (06 §3.8.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Defaults {
    /// The most particles alive at once.
    pub max_particles: u32,
    /// The age a particle may reach; -1 = any.
    pub lifetime: i32,
    /// Whether particles fade.
    pub fade: bool,
    /// The region's width, height and depth.
    pub area: [f64; 3],
    /// The floor's height.
    pub floor: f64,
    /// The eight keyframed values.
    pub values: Values,
}

/// A number of a type's own that is no parameter (SI-270), for the type's descriptor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constant {
    /// Its name.
    pub name: &'static str,
    /// Its value.
    pub value: f64,
    /// What it is and its unit.
    pub about: &'static str,
}

/// A particle type with a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    ty: ParticleType,
    /// The variant's place in [`variants`].
    variant: usize,
}

/// The types in the specification's order.
pub const TYPES: [ParticleType; 12] = [
    ParticleType::Rain,
    ParticleType::Snow,
    ParticleType::Hail,
    ParticleType::Fog,
    ParticleType::Cloud,
    ParticleType::Eruption,
    ParticleType::Shatter,
    ParticleType::Magic,
    ParticleType::Explosion,
    ParticleType::Splash,
    ParticleType::Fire,
    ParticleType::Celestial,
];

/// A type's variants, the default first; empty for a type without.
#[must_use]
pub const fn variants(ty: ParticleType) -> &'static [&'static str] {
    match ty {
        ParticleType::Magic => &["glitter", "bubbles", "radiatingStars", "spinningStars", "circlingStars"],
        ParticleType::Explosion => &["blast", "electricSparks", "fireworks"],
        ParticleType::Fire => &["flame", "smoke", "sparks"],
        ParticleType::Celestial => &["fireBurst", "lightBurst", "meteorRain"],
        _ => &[],
    }
}

/// The most particles a block of a type may hold (06 §3.8.3).
#[must_use]
pub const fn cap(ty: ParticleType) -> u32 {
    if matches!(ty, ParticleType::Fog | ParticleType::Cloud) { 50 } else { 3000 }
}

const fn values(intensity: f64, bounciness: f64, speed: [f64; 2], direction: [f64; 3]) -> Values {
    Values { intensity, scale: 100.0, bounciness, speed_min: speed[0], speed_max: speed[1], direction }
}

const fn defaults(max: u32, lifetime: i32, fade: bool, area: [f64; 3], floor: f64, values: Values) -> Defaults {
    Defaults { max_particles: max, lifetime, fade, area, floor, values }
}

impl Kind {
    /// A type with a variant of its own by name; its default variant without one. `None` for a name it does not have.
    #[must_use]
    pub fn new(ty: ParticleType, variant: Option<&str>) -> Option<Self> {
        let variant = match variant {
            None => 0,
            Some(name) => variants(ty).iter().position(|v| *v == name)?,
        };
        Some(Self { ty, variant })
    }

    /// The type.
    #[must_use]
    pub const fn ty(&self) -> ParticleType {
        self.ty
    }

    /// The variant's name; `None` for a type without variants.
    #[must_use]
    pub fn variant(&self) -> Option<&'static str> {
        variants(self.ty).get(self.variant).copied()
    }

    /// What a new block of the type has.
    #[must_use]
    pub const fn defaults(&self) -> Defaults {
        const DOWN: [f64; 3] = [0.0, -1000.0, 0.0];
        const UP: [f64; 3] = [0.0, 1000.0, 0.0];
        const NONE: [f64; 3] = [0.0; 3];
        match self.ty {
            ParticleType::Rain => {
                defaults(1500, -1, false, [1600.0, 1200.0, 600.0], 0.0, values(30.0, 0.0, [28.0, 36.0], DOWN))
            }
            ParticleType::Snow => {
                defaults(1500, -1, true, [1600.0, 1200.0, 600.0], 0.0, values(5.0, 0.0, [3.0, 6.0], DOWN))
            }
            ParticleType::Hail => {
                defaults(800, -1, true, [1600.0, 1200.0, 600.0], 0.0, values(10.0, 35.0, [24.0, 32.0], DOWN))
            }
            ParticleType::Fog => {
                defaults(30, -1, false, [1600.0, 500.0, 600.0], 0.0, values(2.0, 0.0, [1.0, 3.0], [1000.0, 0.0, 0.0]))
            }
            ParticleType::Cloud => {
                defaults(20, -1, false, [1900.0, 400.0, 600.0], 0.0, values(1.0, 0.0, [1.0, 2.0], [1000.0, 0.0, 0.0]))
            }
            ParticleType::Eruption => {
                defaults(800, 96, true, [1200.0, 1200.0, 600.0], 0.0, values(12.0, 30.0, [26.0, 38.0], UP))
            }
            ParticleType::Shatter => {
                defaults(400, -1, true, [1600.0, 1200.0, 600.0], 0.0, values(1.0, 25.0, [6.0, 18.0], NONE))
            }
            ParticleType::Magic => {
                defaults(600, 48, true, [1000.0, 1000.0, 400.0], 0.0, values(8.0, 0.0, [2.0, 6.0], NONE))
            }
            ParticleType::Explosion => {
                defaults(800, 36, true, [1200.0, 1200.0, 600.0], 0.0, values(12.0, 20.0, [10.0, 30.0], NONE))
            }
            ParticleType::Splash => {
                defaults(600, 48, true, [1000.0, 800.0, 400.0], 0.0, values(12.0, 10.0, [12.0, 24.0], UP))
            }
            ParticleType::Fire => {
                defaults(500, 30, true, [400.0, 800.0, 200.0], 0.0, values(8.0, 0.0, [6.0, 12.0], UP))
            }
            ParticleType::Celestial => {
                defaults(600, 48, true, [1400.0, 1400.0, 600.0], 0.0, values(10.0, 0.0, [8.0, 20.0], NONE))
            }
        }
    }

    /// The type's own numbers.
    #[must_use]
    pub const fn constants(&self) -> &'static [Constant] {
        match self.ty {
            ParticleType::Rain => falling::RAIN_CONSTANTS,
            ParticleType::Snow => falling::SNOW_CONSTANTS,
            ParticleType::Hail => falling::HAIL_CONSTANTS,
            _ => &[],
        }
    }

    /// Its particle groups. The other types follow in the note's order of work (§13): until then they bear nothing.
    pub(crate) const fn rules(&self) -> &'static [Rule] {
        match self.ty {
            ParticleType::Rain => falling::RAIN,
            ParticleType::Snow => falling::SNOW,
            ParticleType::Hail => falling::HAIL,
            _ => &[],
        }
    }
}
