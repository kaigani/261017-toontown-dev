//! What a new block of a type holds in a file, and the names of the built-in sprite sets: the loader and the commands
//! share them.

use std::collections::BTreeMap;

use tt_model::entities::effect::{BlockStatic, DYNAMIC_PARAMS, DynamicParam, ParticleBackground, ParticleType};

use super::{Kind, TYPES};

/// The built-in sprite sets. Their pictures are the executor's, whose test compares the two lists.
pub const SPRITE_SETS: &[&str] = &[
    "builtin.sprites.rain.streaks",
    "builtin.sprites.rain.drops",
    "builtin.sprites.rain.ink",
    "builtin.sprites.rain.neon",
    "builtin.sprites.snow.flakes",
    "builtin.sprites.snow.soft",
    "builtin.sprites.snow.driven",
    "builtin.sprites.snow.cartoon",
    "builtin.sprites.hail.stones",
    "builtin.sprites.hail.ice",
    "builtin.sprites.falling.stars",
    "builtin.sprites.falling.petals",
    "builtin.sprites.falling.leaves",
    "builtin.sprites.falling.sweets",
    "builtin.sprites.falling.coins",
    "builtin.sprites.falling.confetti",
    "builtin.sprites.falling.hearts",
    "builtin.sprites.falling.lights",
    "builtin.sprites.drift.fog",
    "builtin.sprites.drift.steam",
    "builtin.sprites.drift.smoke",
    "builtin.sprites.drift.glow",
    "builtin.sprites.drift.rays",
    "builtin.sprites.drift.forest",
    "builtin.sprites.drift.bushes",
    "builtin.sprites.cloud.fair",
    "builtin.sprites.cloud.storm",
    "builtin.sprites.cloud.night",
    "builtin.sprites.cloud.wisps",
    "builtin.sprites.drift.veils",
    "builtin.sprites.drift.haze",
    "builtin.sprites.eruption.lava",
    "builtin.sprites.eruption.rock",
    "builtin.sprites.eruption.geyser",
    "builtin.sprites.shatter.masonry",
    "builtin.sprites.shatter.glass",
    "builtin.sprites.shatter.ceramic",
    "builtin.sprites.magic.glitter",
    "builtin.sprites.magic.bubbles",
    "builtin.sprites.magic.stars",
    "builtin.sprites.explosion.blast",
    "builtin.sprites.explosion.electric",
    "builtin.sprites.explosion.fireworks",
    "builtin.sprites.splash.water",
    "builtin.sprites.splash.slime",
    "builtin.sprites.splash.mud",
    "builtin.sprites.fire.flames",
    "builtin.sprites.fire.smoke",
    "builtin.sprites.fire.sparks",
    "builtin.sprites.celestial.fire",
    "builtin.sprites.celestial.light",
    "builtin.sprites.celestial.meteors",
];

/// The type of a new block in an effect of nature's types or of the others, its first in the specification's order.
#[must_use]
pub fn first_type(nature: bool) -> Option<ParticleType> {
    TYPES.into_iter().find(|t| t.is_nature() == nature)
}

impl Kind {
    /// The fixed parameters of a new block at its frames.
    #[must_use]
    pub const fn fixed(&self, first: u32, duration: u32, simulation_start: i32) -> BlockStatic {
        let d = self.defaults();
        let [area_width, area_height, area_depth] = d.area;
        BlockStatic {
            background: ParticleBackground::Transparent,
            simulation_start,
            first_frame: first,
            duration,
            max_particles: d.max_particles,
            lifetime_frames: d.lifetime,
            fade: d.fade,
            area_width,
            area_height,
            area_depth,
            floor_level: d.floor,
        }
    }

    /// The keyframed parameters of a new block, each with one value.
    #[must_use]
    pub fn dynamic(&self) -> BTreeMap<String, DynamicParam> {
        let v = self.defaults().values;
        let [ew, ns, fb] = v.direction;
        let values = [v.intensity, v.scale, v.bounciness, v.speed_min, v.speed_max, ew, ns, fb];
        let named = DYNAMIC_PARAMS.iter().zip(values);
        named.map(|((name, _, _), value)| ((*name).to_owned(), DynamicParam::Value { value })).collect()
    }
}
