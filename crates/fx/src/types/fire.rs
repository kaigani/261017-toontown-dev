//! Fire (06 §3.8.5): flames from a base line, smoke, sparks.

use super::Constant;
use super::common::{GRAVITY_ABOUT, SPREAD_ABOUT, UP, aged, constant, every, speed, thrown, wind};
use crate::actions::{Action, Particle};
use crate::domain::{Domain, V3, add, scale};
use crate::engine::{Rule, Source, Step};
use crate::rng::Rng;

const FLAME_SHRINK: f64 = 0.965;
/// How wide the rim of a fire is whose flames are lower, at most half the base.
const FLAME_RIM: f64 = 210.0;
/// The size of a flame at the base's very side, in parts of one in the middle.
const FLAME_LOW: f64 = 0.45;
const FLAME_SWAY: f64 = 1.2;
const FLAME_PERIOD: f64 = 18.0;
const SMOKE_GROWTH: f64 = 1.018;
const SMOKE_LIFT: f64 = 0.04;
/// The rise the air leaves smoke, in parts of the speed it left with.
const SMOKE_RISE: f64 = 0.7;
const SPARK_GRAVITY: f64 = 0.35;
const SPARK_SPREAD: f64 = 24.0;

pub(super) const FLAME_CONSTANTS: &[Constant] = &[
    constant("shrink", FLAME_SHRINK, "the factor a flame shrinks by each frame"),
    constant(
        "rim",
        FLAME_RIM,
        "units from the base's sides over which the flames grow to their size, at most half the base",
    ),
    constant("rimSize", FLAME_LOW, "the part of its size and speed a flame at the side of the base has"),
    constant("swaySpeed", FLAME_SWAY, "the fastest sideways swing, units a frame"),
    constant("swayFrames", FLAME_PERIOD, "frames of one swing"),
];
pub(super) const SMOKE_CONSTANTS: &[Constant] = &[
    constant("growth", SMOKE_GROWTH, "the factor a puff grows by each frame, to four times its sprite"),
    constant("blend", SMOKE_LIFT, "the part of the way to the wind and its own rise a puff goes each frame"),
    constant("rise", SMOKE_RISE, "its own rise, in parts of the speed it left with"),
];
pub(super) const SPARK_CONSTANTS: &[Constant] =
    &[constant("gravity", SPARK_GRAVITY, GRAVITY_ABOUT), constant("spread", SPARK_SPREAD, SPREAD_ABOUT)];

pub(super) const FLAME: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: flame }, actions: flame_actions, rest: 0, life: None }];
pub(super) const SMOKE: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: smoke }, actions: smoke_actions, rest: 0, life: None }];
pub(super) const SPARKS: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: spark }, actions: spark_actions, rest: 0, life: None }];

/// The base line: on the floor across the region, as deep as it is.
fn base(s: &Step, rng: &mut Rng) -> V3 {
    let ([x, _, z], [w, _, d]) = (s.block.region().0, s.block.area);
    Domain::Rectangle { corner: [x, s.block.floor, z], u: [w, 0.0, 0.0], v: [0.0, 0.0, d] }.point(rng)
}

/// The step and what ends it: its age, the region's top, and a fall below the floor. The region's width and depth are
/// the base's, so the sides are open: the wind carries a flame past them.
fn ends(s: &Step, streak: bool) -> [Action; 3] {
    const SIDE: f64 = f64::INFINITY;
    let top = if s.block.area[1] > 0.0 { s.block.area[1] } else { SIDE };
    let domain = Domain::Box([-SIDE, s.block.floor, -SIDE], [SIDE, top, SIDE]);
    [Action::Move { streak }, Action::Expire(s.life), Action::Remove { domain, inside: false }]
}

/// Rising at a speed of its own with the block's wind.
fn rising(s: &Step, rng: &mut Rng) -> Particle {
    let from = base(s, rng);
    let speed = speed(s, rng);
    let vel = scale(add(UP, wind(s)), speed);
    Particle { vel, speed, ..Particle::at(from) }
}

/// The part of a flame's size and speed its place leaves it: 1 in the middle, [`FLAME_LOW`] at the sides.
fn tapered(s: &Step, p: &Particle) -> f64 {
    let half = s.block.area[0] / 2.0;
    let rim = half.min(FLAME_RIM);
    if rim <= 0.0 {
        return 1.0;
    }
    FLAME_LOW + (1.0 - FLAME_LOW) * ((half - p.pos[0].abs()) / rim).clamp(0.0, 1.0)
}

fn flame(s: &Step, rng: &mut Rng) -> Particle {
    let p = rising(s, rng);
    let part = tapered(s, &p);
    let size = rng.range(0.9, 1.9) * part;
    let phase = rng.range(0.0, 360.0);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { vel: scale(p.vel, part), speed: p.speed * part, size, phase, age, variant, ..p }
}

fn flame_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![
        Action::Sway { amplitude: [FLAME_SWAY, 0.0, 0.0], period: FLAME_PERIOD },
        Action::Grow { by: FLAME_SHRINK, most: 0.0 },
    ];
    out.extend(ends(s, false));
    out
}

fn smoke(s: &Step, rng: &mut Rng) -> Particle {
    let p = rising(s, rng);
    // It leaves the fire straight up and takes the wind on as it rises.
    let vel = [0.0, p.speed, 0.0];
    let size = rng.range(0.6, 1.1);
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(-1.5, 1.5);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { vel, size, rotation, spin, age, variant, ..p }
}

/// What the air does with smoke: it slows to its own rise, goes with the wind and grows.
pub(super) fn billow(s: &Step) -> [Action; 2] {
    let wind = wind(s);
    [
        Action::TargetVelocity { to: [wind[0], SMOKE_RISE, wind[2]], blend: [SMOKE_LIFT; 3], own: true },
        Action::Grow { by: SMOKE_GROWTH, most: 4.0 },
    ]
}

fn smoke_actions(s: &Step) -> Vec<Action> {
    let mut out: Vec<Action> = billow(s).into();
    out.extend(ends(s, false));
    out
}

fn spark(s: &Step, rng: &mut Rng) -> Particle {
    let from = base(s, rng);
    let p = thrown(s, from, UP, 60.0, SPARK_SPREAD, rng);
    let size = rng.range(0.9, 1.8);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { size, age, variant, ..p }
}

fn spark_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![Action::Gravity([0.0, -SPARK_GRAVITY, 0.0])];
    out.extend(ends(s, true));
    out
}
