//! The particle types (06 §3.8.5): what each is by default, and its rules over the engine, one file a family.

mod celestial;
mod common;
mod drifting;
mod explosion;
mod falling;
mod fire;
mod magic;
mod shatter;
mod stored;
mod thrown;

use tt_model::entities::effect::ParticleType;

use crate::engine::{Flight, Rule, Values};

pub use stored::{SPRITE_SETS, first_type};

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

/// A particle type with a variant, and how its sprites fly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    ty: ParticleType,
    /// The variant's place in [`variants`].
    variant: usize,
    flight: Flight,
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
        Some(Self { ty, variant, flight: Flight::Type })
    }

    /// The same with sprites that fly their own way.
    #[must_use]
    pub const fn flying(self, flight: Flight) -> Self {
        Self { flight, ..self }
    }

    /// How its sprites fly.
    #[must_use]
    pub const fn flight(&self) -> Flight {
        self.flight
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

    /// Whether its particles come back from the floor, so that the block's bounciness decides something (06 §3.8.4).
    #[must_use]
    pub const fn bounces(&self) -> bool {
        use ParticleType as T;
        matches!(
            (self.ty, self.variant),
            (T::Rain | T::Hail | T::Eruption | T::Shatter | T::Splash, _) | (T::Explosion, 0)
        )
    }

    /// What a new block of the type and variant has.
    #[must_use]
    pub const fn defaults(&self) -> Defaults {
        const DOWN: [f64; 3] = [0.0, -1000.0, 0.0];
        const EAST: [f64; 3] = [1000.0, 0.0, 0.0];
        const UP: [f64; 3] = [0.0, 1000.0, 0.0];
        const NONE: [f64; 3] = [0.0; 3];
        const WEATHER: [f64; 3] = [1600.0, 1200.0, 600.0];
        // The floor of a 16:9 picture whose width the region has: the region's bottom is under it.
        const FLOOR: f64 = 170.0;
        use ParticleType as T;
        match (self.ty, self.variant) {
            (T::Rain, _) => defaults(1500, -1, false, WEATHER, 0.0, values(30.0, 0.0, [28.0, 36.0], DOWN)),
            (T::Snow, _) => defaults(1500, -1, true, WEATHER, FLOOR, values(5.0, 0.0, [3.0, 6.0], DOWN)),
            (T::Hail, _) => defaults(1000, -1, true, WEATHER, FLOOR, values(10.0, 35.0, [24.0, 32.0], DOWN)),
            (T::Fog, _) => defaults(30, -1, false, [1700.0, 700.0, 400.0], 100.0, values(2.0, 0.0, [1.0, 3.0], EAST)),
            (T::Cloud, _) => {
                defaults(14, -1, false, [1700.0, 1100.0, 400.0], 650.0, values(1.0, 0.0, [1.0, 2.0], EAST))
            }
            (T::Eruption, _) => {
                defaults(1200, 96, true, [1600.0, 1200.0, 1200.0], FLOOR, values(12.0, 30.0, [26.0, 38.0], UP))
            }
            (T::Shatter, _) => {
                defaults(160, -1, true, [1600.0, 1200.0, 1200.0], FLOOR, values(1.0, 25.0, [6.0, 18.0], NONE))
            }
            // Bubbles, radiating, spinning and circling stars; glitter.
            (T::Magic, 1) => {
                defaults(200, 120, true, [1200.0, 1200.0, 400.0], 100.0, values(1.0, 0.0, [5.0, 10.0], UP))
            }
            (T::Magic, 2 | 3) => {
                defaults(600, 48, true, [1200.0, 1200.0, 1200.0], 0.0, values(3.0, 0.0, [6.0, 12.0], NONE))
            }
            (T::Magic, 4) => defaults(60, 120, true, [900.0, 1200.0, 700.0], 0.0, values(0.4, 0.0, [12.0, 18.0], NONE)),
            (T::Magic, _) => defaults(600, 48, true, [1200.0, 1200.0, 400.0], 0.0, values(5.0, 0.0, [2.0, 5.0], DOWN)),
            // Electric sparks, fireworks; the blast.
            (T::Explosion, 1) => {
                defaults(300, 12, true, [1400.0, 1200.0, 200.0], 0.0, values(10.0, 0.0, [10.0, 30.0], NONE))
            }
            (T::Explosion, 2) => {
                defaults(1500, 48, true, [1600.0, 1200.0, 800.0], 100.0, values(6.0, 0.0, [8.0, 16.0], NONE))
            }
            (T::Explosion, _) => {
                defaults(800, 30, true, [1600.0, 1200.0, 1600.0], FLOOR, values(6.0, 20.0, [12.0, 36.0], NONE))
            }
            (T::Splash, _) => {
                defaults(600, 48, true, [1400.0, 1200.0, 1200.0], 260.0, values(12.0, 10.0, [12.0, 24.0], UP))
            }
            // Smoke, sparks; the flame.
            (T::Fire, 1) => defaults(250, 84, true, [120.0, 1200.0, 120.0], FLOOR, values(2.0, 0.0, [5.0, 9.0], UP)),
            (T::Fire, 2) => defaults(400, 24, true, [400.0, 1200.0, 200.0], FLOOR, values(8.0, 0.0, [12.0, 28.0], UP)),
            (T::Fire, _) => defaults(500, 30, true, [420.0, 1200.0, 120.0], 220.0, values(7.0, 0.0, [8.0, 15.0], UP)),
            // Light burst, meteor rain; the fire burst.
            (T::Celestial, 1) => {
                defaults(600, 36, true, [1400.0, 1200.0, 1400.0], 0.0, values(3.0, 0.0, [8.0, 26.0], NONE))
            }
            (T::Celestial, 2) => {
                defaults(600, -1, true, [1600.0, 1200.0, 600.0], 0.0, values(8.0, 0.0, [26.0, 38.0], NONE))
            }
            (T::Celestial, _) => {
                defaults(600, 36, true, [1400.0, 1200.0, 1400.0], 0.0, values(4.0, 0.0, [10.0, 32.0], NONE))
            }
        }
    }

    /// The type's own numbers.
    #[must_use]
    pub const fn constants(&self) -> &'static [Constant] {
        use ParticleType as T;
        match (self.ty, self.variant) {
            (T::Rain, _) => falling::RAIN_CONSTANTS,
            (T::Snow, _) => falling::SNOW_CONSTANTS,
            (T::Hail, _) => falling::HAIL_CONSTANTS,
            (T::Fog | T::Cloud, _) => drifting::CONSTANTS,
            (T::Eruption, _) => thrown::ERUPTION_CONSTANTS,
            (T::Shatter, _) => shatter::CONSTANTS,
            (T::Magic, 1) => magic::BUBBLE_CONSTANTS,
            (T::Magic, 2) => magic::RADIATING_CONSTANTS,
            (T::Magic, 3) => magic::SPINNING_CONSTANTS,
            (T::Magic, 4) => magic::CIRCLING_CONSTANTS,
            (T::Magic, _) => magic::GLITTER_CONSTANTS,
            (T::Explosion, 1) => explosion::SPARK_CONSTANTS,
            (T::Explosion, 2) => explosion::FIREWORK_CONSTANTS,
            (T::Explosion, _) => explosion::BLAST_CONSTANTS,
            (T::Splash, _) => thrown::SPLASH_CONSTANTS,
            (T::Fire, 1) => fire::SMOKE_CONSTANTS,
            (T::Fire, 2) => fire::SPARK_CONSTANTS,
            (T::Fire, _) => fire::FLAME_CONSTANTS,
            (T::Celestial, 2) => celestial::METEOR_CONSTANTS,
            (T::Celestial, _) => celestial::BURST_CONSTANTS,
        }
    }

    /// Its particle groups.
    pub(crate) const fn rules(&self) -> &'static [Rule] {
        use ParticleType as T;
        match (self.ty, self.variant) {
            (T::Rain, _) => falling::RAIN,
            (T::Snow, _) => falling::SNOW,
            (T::Hail, _) => falling::HAIL,
            (T::Fog, _) => drifting::FOG,
            (T::Cloud, _) => drifting::CLOUD,
            (T::Eruption, _) => thrown::ERUPTION,
            (T::Shatter, _) => shatter::RULES,
            (T::Magic, 1) => magic::BUBBLES,
            (T::Magic, 2) => magic::RADIATING,
            (T::Magic, 3) => magic::SPINNING,
            (T::Magic, 4) => magic::CIRCLING,
            (T::Magic, _) => magic::GLITTER,
            (T::Explosion, 1) => explosion::SPARKS,
            (T::Explosion, 2) => explosion::FIREWORKS,
            (T::Explosion, _) => explosion::BLAST,
            (T::Splash, _) => thrown::SPLASH,
            (T::Fire, 1) => fire::SMOKE,
            (T::Fire, 2) => fire::SPARKS,
            (T::Fire, _) => fire::FLAME,
            (T::Celestial, 1) => celestial::LIGHT,
            (T::Celestial, 2) => celestial::METEORS,
            (T::Celestial, _) => celestial::FIRE,
        }
    }
}
