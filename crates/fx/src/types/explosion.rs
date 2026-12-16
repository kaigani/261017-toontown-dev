//! Explosion (06 §3.8.5): a blast of smoke and debris, electric sparks along a path, fireworks.

use super::Constant;
use super::common::{
    GRAVITY_ABOUT, OPENING_CONSTANT, SPREAD_ABOUT, UP, aged, constant, ends, every, floor, opening, speed, thrown,
};
use crate::actions::{Action, PATH, Particle, along};
use crate::domain::{V3, direction, scale};
use crate::engine::{Rule, Source, Step};
use crate::rng::{BLOCK_STREAM, Rng};

/// The part of a blast's births that is debris; the rest is smoke.
const DEBRIS: f64 = 0.5;
const DEBRIS_GRAVITY: f64 = 0.9;
const BLAST_SPREAD: f64 = 40.0;
const SMOKE_DRAG: f64 = 0.86;
const SMOKE_GROWTH: f64 = 1.04;
/// Frames a path of sparks stands before it jumps.
const JUMP: i32 = 3;
const SPARK_LIFE: i32 = 12;
/// Stars of one rocket.
const STARS: u32 = 60;
const STAR_GRAVITY: f64 = 0.16;
const STAR_DRAG: f64 = 0.93;
const ROCKET_GRAVITY: f64 = 1.5;

pub(super) const BLAST_CONSTANTS: &[Constant] = &[
    OPENING_CONSTANT,
    constant("debrisShare", DEBRIS, "the part of the births that is debris; the rest is smoke"),
    constant("gravity", DEBRIS_GRAVITY, "added to the fall of debris each frame, units a frame"),
    constant("drag", SMOKE_DRAG, "the part of its speed smoke keeps each frame"),
    constant("growth", SMOKE_GROWTH, "the factor smoke grows by each frame"),
    constant("spread", BLAST_SPREAD, SPREAD_ABOUT),
];
pub(super) const SPARK_CONSTANTS: &[Constant] = &[
    constant("jumpFrames", JUMP as f64, "frames the path stands before it jumps to another"),
    constant("life", SPARK_LIFE as f64, "the most frames a spark lives"),
];
pub(super) const FIREWORK_CONSTANTS: &[Constant] = &[
    OPENING_CONSTANT,
    constant("starsPerRocket", STARS as f64, "stars of one burst: one birth in so many is a rocket"),
    constant("rocketGravity", ROCKET_GRAVITY, "taken from a rocket's climb each frame; it bursts where it stops"),
    constant("gravity", STAR_GRAVITY, GRAVITY_ABOUT),
    constant("drag", STAR_DRAG, "the part of its speed a star keeps each frame"),
];

pub(super) const BLAST: &[Rule] = &[
    Rule { source: Source::Rate { rate: smoke_rate, birth: smoke }, actions: smoke_actions, rest: 0, life: None },
    Rule { source: Source::Rate { rate: debris_rate, birth: debris }, actions: debris_actions, rest: 12, life: None },
];
pub(super) const SPARKS: &[Rule] = &[Rule {
    source: Source::Rate { rate: every, birth: spark },
    actions: spark_actions,
    rest: 0,
    life: Some(SPARK_LIFE),
}];
pub(super) const FIREWORKS: &[Rule] = &[
    Rule {
        source: Source::Rate { rate: rocket_rate, birth: rocket },
        actions: rocket_actions,
        rest: 0,
        life: Some(-1),
    },
    Rule {
        source: Source::Of { group: 0, births: burst, ends: true, birth: burst_star },
        actions: burst_actions,
        rest: 0,
        life: None,
    },
];

fn smoke_rate(s: &Step) -> f64 {
    opening(s) * (1.0 - DEBRIS)
}

fn debris_rate(s: &Step) -> f64 {
    opening(s) * DEBRIS
}

fn smoke(s: &Step, rng: &mut Rng) -> Particle {
    let p = thrown(s, s.block.middle(), UP, 180.0, BLAST_SPREAD, rng);
    let size = rng.range(0.5, 1.2);
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(-4.0, 4.0);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { size, rotation, spin, age, variant, ..p }
}

fn smoke_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![
        Action::Drag { factor: [SMOKE_DRAG; 3], low: 0.0, high: f64::INFINITY },
        Action::Grow { by: SMOKE_GROWTH, most: 4.0 },
    ];
    out.extend(ends(s, 0, false, true));
    out
}

fn debris(s: &Step, rng: &mut Rng) -> Particle {
    let p = thrown(s, s.block.middle(), UP, 180.0, BLAST_SPREAD, rng);
    let size = rng.range(0.12, 0.35);
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(-20.0, 20.0);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { size, rotation, spin, age, variant, ..p }
}

fn debris_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![Action::Gravity([0.0, -DEBRIS_GRAVITY, 0.0]), floor(s, 0.4, 2.0 * DEBRIS_GRAVITY, u32::MAX)];
    out.extend(ends(s, BLAST[1].rest, false, true));
    out
}

/// The path the sparks jump along at a step: across the region's middle height, from side to side, drawn anew every few
/// frames from the block's own stream.
fn arc(s: &Step) -> [V3; PATH] {
    let window = i64::from(s.frame) - i64::from(s.block.start);
    let window = u64::try_from(window.div_euclid(i64::from(JUMP))).unwrap_or(0);
    let mut rng = Rng::birth(s.block.seed, s.block.index, BLOCK_STREAM, window);
    let [w, h, d] = s.block.area;
    let mut path = [[0.0; 3]; PATH];
    for (i, at) in path.iter_mut().enumerate() {
        // The ends stand; between them every point strays.
        let free = if i == 0 || i == PATH - 1 { 0.0 } else { 1.0 };
        let (x, y, z) = (rng.range(-0.3, 0.3), rng.range(-0.14, 0.14), rng.range(-0.4, 0.4));
        let part = (i as f64 + x * free) / (PATH - 1) as f64;
        *at = [(part - 0.5) * w, h * (0.5 + y * free), d * z * free];
    }
    path
}

fn spark(s: &Step, rng: &mut Rng) -> Particle {
    let phase = rng.unit();
    let speed = speed(s, rng);
    let size = rng.range(0.5, 1.3);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { speed, phase, size, age, variant, ..Particle::at(along(&arc(s), phase).0) }
}

fn spark_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![Action::Path(arc(s))];
    out.extend(ends(s, 0, false, true));
    out
}

fn rocket_rate(s: &Step) -> f64 {
    opening(s) / f64::from(STARS)
}

/// From the floor up, within a narrow cone, to burst where it stops. Its climb is worked out from the region's height,
/// so that a burst stands in the picture; the block's speeds are the stars'.
fn rocket(s: &Step, rng: &mut Rng) -> Particle {
    let (min, max) = s.block.region();
    let x = rng.range(min[0], max[0]) * 0.6;
    let z = rng.range(min[2], max[2]) * 0.6;
    let way = direction(UP, 8.0, rng);
    let height = (max[1] - s.block.floor).max(0.0) * rng.range(0.45, 0.72);
    let climb = (2.0 * ROCKET_GRAVITY * height).sqrt();
    let vel = scale(way, climb);
    let variant = rng.below(s.block.variants);
    Particle { vel, speed: climb, size: 1.2, variant, ..Particle::at([x, s.block.floor, z]) }
}

fn rocket_actions(s: &Step) -> Vec<Action> {
    // It ends by its burst and not by its age.
    let mut out = vec![Action::Gravity([0.0, -ROCKET_GRAVITY, 0.0])];
    out.extend(ends(s, 0, true, false));
    out
}

fn burst(_: &Step, p: &Particle) -> u32 {
    if p.vel[1] <= ROCKET_GRAVITY { STARS } else { 0 }
}

/// One star of a burst: the rocket's colour, thrown every way.
fn burst_star(s: &Step, rocket: &Particle, rng: &mut Rng) -> Particle {
    let p = thrown(s, rocket.pos, UP, 180.0, 180.0, rng);
    let size = rng.range(1.0, 1.7);
    let age = aged(s, rng);
    Particle { size, age, variant: rocket.variant, ..p }
}

fn burst_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![
        Action::Gravity([0.0, -STAR_GRAVITY, 0.0]),
        Action::Drag { factor: [STAR_DRAG; 3], low: 0.0, high: f64::INFINITY },
    ];
    out.extend(ends(s, 0, true, false));
    out
}
