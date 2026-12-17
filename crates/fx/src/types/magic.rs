//! Magic (06 §3.8.5): glitter, bubbles, and stars that radiate, spin or circle.

use super::Constant;
use super::common::{GRAVITY_ABOUT, SPREAD_ABOUT, UP, aged, constant, ends, every, speed, thrown, wind, within};
use crate::actions::{Action, Particle};
use crate::domain::{Domain, V3, add, scale};
use crate::engine::{Rule, Source, Step};
use crate::rng::Rng;
use tt_anim::num::{cos_deg, sin_deg};

const GLITTER_GRAVITY: f64 = 0.08;
const TWINKLE: f64 = 14.0;
const BUBBLE_SWAY: f64 = 1.2;
const BUBBLE_PERIOD: f64 = 44.0;
const STAR_SPREAD: f64 = 30.0;
const STAR_SPIN: f64 = 12.0;
/// How far an orbit leans towards the viewer: its height in parts of its depth.
const LEAN: f64 = 0.5;

pub(super) const GLITTER_CONSTANTS: &[Constant] =
    &[constant("gravity", GLITTER_GRAVITY, GRAVITY_ABOUT), constant("twinkleFrames", TWINKLE, "frames of one twinkle")];
pub(super) const BUBBLE_CONSTANTS: &[Constant] = &[
    constant("swaySpeed", BUBBLE_SWAY, "the fastest sideways swing, units a frame"),
    constant("swayFrames", BUBBLE_PERIOD, "frames of one swing"),
];
pub(super) const RADIATING_CONSTANTS: &[Constant] = &[constant("spread", STAR_SPREAD, SPREAD_ABOUT)];
pub(super) const SPINNING_CONSTANTS: &[Constant] =
    &[constant("spread", STAR_SPREAD, SPREAD_ABOUT), constant("spin", STAR_SPIN, "the fastest turn, degrees a frame")];
pub(super) const CIRCLING_CONSTANTS: &[Constant] =
    &[constant("lean", LEAN, "the orbit's height, in parts of its depth")];

pub(super) const GLITTER: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: glitter }, actions: glitter_actions, rest: 12, life: None }];
pub(super) const BUBBLES: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: bubble }, actions: bubble_actions, rest: 0, life: None }];
pub(super) const RADIATING: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: star }, actions: star_actions, rest: 0, life: None }];
pub(super) const SPINNING: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: spinning }, actions: star_actions, rest: 0, life: None }];
pub(super) const CIRCLING: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: circling }, actions: circling_actions, rest: 0, life: None }];

/// Anywhere in the region, falling slowly.
fn glitter(s: &Step, rng: &mut Rng) -> Particle {
    let (mut min, max) = s.block.region();
    min[1] = s.block.floor.min(max[1]);
    let from = Domain::Box(min, max).point(rng);
    let p = thrown(s, from, scale(UP, -1.0), STAR_SPREAD, STAR_SPREAD, rng);
    let size = rng.range(0.4, 1.3);
    let rotation = rng.range(0.0, 90.0);
    let spin = rng.range(-3.0, 3.0);
    let phase = rng.range(0.0, 360.0);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { size, rotation, spin, phase, age, variant, ..p }
}

fn glitter_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![Action::Gravity([0.0, -GLITTER_GRAVITY, 0.0]), Action::Twinkle { least: 0.25, period: TWINKLE }];
    out.extend(ends(s, GLITTER[0].rest, false, true));
    out
}

/// On the floor, rising to its own speed.
fn bubble(s: &Step, rng: &mut Rng) -> Particle {
    let (min, max) = s.block.region();
    let [x, z] = [0, 2].map(|i| rng.range(min[i], max[i]));
    let speed = speed(s, rng);
    let size = rng.range(0.4, 1.3);
    let phase = rng.range(0.0, 360.0);
    let variant = rng.below(s.block.variants);
    let vel = [0.0, speed * 0.3, 0.0];
    Particle { vel, speed, size, phase, variant, ..Particle::at([x, s.block.floor, z]) }
}

fn bubble_actions(s: &Step) -> Vec<Action> {
    let wind = wind(s);
    let mut out = vec![
        Action::TargetVelocity { to: [wind[0], 1.0, wind[2]], blend: [0.1; 3], own: true },
        Action::Sway { amplitude: [BUBBLE_SWAY, 0.0, BUBBLE_SWAY / 2.0], period: BUBBLE_PERIOD },
    ];
    out.extend(ends(s, 0, false, true));
    out
}

/// At the middle, thrown outward.
fn star(s: &Step, rng: &mut Rng) -> Particle {
    let p = thrown(s, s.block.middle(), UP, 180.0, STAR_SPREAD, rng);
    let size = rng.range(0.6, 1.4);
    let variant = rng.below(s.block.variants);
    Particle { size, variant, ..p }
}

fn spinning(s: &Step, rng: &mut Rng) -> Particle {
    let p = star(s, rng);
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(STAR_SPIN / 3.0, STAR_SPIN) * if rng.unit() < 0.5 { -1.0 } else { 1.0 };
    Particle { rotation, spin, ..p }
}

fn star_actions(s: &Step) -> Vec<Action> {
    ends(s, 0, false, true).into()
}

/// The orbit's two half axes: across the region, and into its depth leaning up, no higher than the region.
fn axes(s: &Step) -> (V3, V3) {
    let [w, h, d] = s.block.area;
    let up = d * 0.45 * LEAN;
    ([w * 0.45, 0.0, 0.0], [0.0, up * within(h, up), d * 0.45])
}

/// On the ellipse around the middle, a little inside or above it.
fn circling(s: &Step, rng: &mut Rng) -> Particle {
    let (u, v) = axes(s);
    let turn = rng.range(0.0, 360.0);
    let near = rng.range(0.7, 1.0);
    let above = s.block.area[1] * rng.range(-0.04, 0.04);
    let round = add(scale(u, near * cos_deg(turn)), scale(v, near * sin_deg(turn)));
    let speed = speed(s, rng);
    let size = rng.range(0.6, 1.3);
    let spin = rng.range(-STAR_SPIN / 2.0, STAR_SPIN / 2.0);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    let from = add(add(s.block.middle(), round), [0.0, above, 0.0]);
    Particle { speed, size, spin, age, variant, ..Particle::at(from) }
}

fn circling_actions(s: &Step) -> Vec<Action> {
    let (u, v) = axes(s);
    let mut out = vec![Action::Orbit { centre: s.block.middle(), u, v }];
    out.extend(ends(s, 0, false, true));
    out
}
