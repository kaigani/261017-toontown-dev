//! Celestial (06 §3.8.5): bursts of fire or light from a centre, and meteors with trails.

use super::Constant;
use super::common::{OPENING_CONSTANT, SPREAD_ABOUT, UP, aged, constant, ends, opening, thrown, wind, within};
use super::falling::fall;
use crate::actions::{Action, Particle};
use crate::domain::{V3, scale};
use crate::engine::{Rule, Source, Step};
use crate::rng::Rng;

const SPREAD: f64 = 30.0;
const DRAG: f64 = 0.95;
/// The way across, in parts of the fall, of meteors without a direction.
const SLANT: f64 = 0.65;
/// One birth in so many is a meteor; the others are its trail.
const SHARE: f64 = 20.0;
const TRAIL_LIFE: i32 = 14;
const TRAIL_SHRINK: f64 = 0.9;

pub(super) const BURST_CONSTANTS: &[Constant] = &[
    OPENING_CONSTANT,
    constant("drag", DRAG, "the part of its speed a particle keeps each frame"),
    constant("spread", SPREAD, SPREAD_ABOUT),
];
pub(super) const METEOR_CONSTANTS: &[Constant] = &[
    constant("birthsPerMeteor", SHARE, "one birth in so many is a meteor; the others are its trail, one a frame"),
    constant("slant", SLANT, "with no direction, the way to the east in parts of the fall"),
    constant("trailLife", TRAIL_LIFE as f64, "the most frames a part of the trail lives"),
];

pub(super) const FIRE: &[Rule] =
    &[Rule { source: Source::Rate { rate: opening, birth: ray }, actions: fire_actions, rest: 0, life: None }];
pub(super) const LIGHT: &[Rule] =
    &[Rule { source: Source::Rate { rate: opening, birth: light }, actions: light_actions, rest: 0, life: None }];
pub(super) const METEORS: &[Rule] = &[
    Rule { source: Source::Rate { rate: meteor_rate, birth: meteor }, actions: meteor_actions, rest: 0, life: None },
    Rule {
        source: Source::Of { group: 0, births: |_, _| 1, ends: false, birth: trail },
        actions: trail_actions,
        rest: 0,
        life: Some(TRAIL_LIFE),
    },
];

fn ray(s: &Step, rng: &mut Rng) -> Particle {
    let p = thrown(s, s.block.middle(), UP, 180.0, SPREAD, rng);
    let size = rng.range(0.5, 1.2);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { size, age, variant, ..p }
}

fn light(s: &Step, rng: &mut Rng) -> Particle {
    let p = ray(s, rng);
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(-6.0, 6.0);
    Particle { rotation, spin, ..p }
}

fn outward(s: &Step, streak: bool) -> Vec<Action> {
    let mut out = vec![Action::Drag { factor: [DRAG; 3], low: 0.0, high: f64::INFINITY }];
    out.extend(ends(s, 0, streak, true));
    out
}

fn fire_actions(s: &Step) -> Vec<Action> {
    outward(s, true)
}

fn light_actions(s: &Step) -> Vec<Action> {
    outward(s, false)
}

fn meteor_rate(s: &Step) -> f64 {
    s.values.intensity / SHARE
}

/// The wind of the meteors: the block's, or a slant to the east.
fn slant(s: &Step) -> V3 {
    if s.values.heading().is_some() { wind(s) } else { [SLANT, 0.0, 0.0] }
}

fn meteor(s: &Step, rng: &mut Rng) -> Particle {
    let p = fall(s, slant(s), rng);
    let size = rng.range(0.5, 1.2);
    let variant = rng.below(s.block.variants);
    Particle { size, variant, ..p }
}

fn meteor_actions(s: &Step) -> Vec<Action> {
    ends(s, 0, true, false).into()
}

/// What a meteor leaves where it was, or a little beside it across the region's width: small, slow, its way the
/// meteor's.
fn trail(s: &Step, head: &Particle, rng: &mut Rng) -> Particle {
    let most = 6.0 * head.size;
    let stray = rng.range(-6.0, 6.0) * head.size * within(s.block.area[0], most);
    let size = head.size * rng.range(0.25, 0.5);
    let variant = rng.below(s.block.variants);
    let [x, y, z] = head.previous;
    let vel = scale(head.vel, 0.08);
    Particle { vel, speed: head.speed, size, alpha: 0.7, variant, ..Particle::at([x + stray, y, z]) }
}

fn trail_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![Action::Grow { by: TRAIL_SHRINK, most: 0.0 }];
    out.extend(ends(s, 0, true, false));
    out
}
