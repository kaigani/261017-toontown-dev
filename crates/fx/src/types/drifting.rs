//! Fog and cloud (06 §3.8.5): a few large sprites that fill the region from the start, drift and wrap at its faces.

use super::Constant;
use super::common::{OPENING_CONSTANT, constant, opening, speed};
use crate::actions::{Action, Particle};
use crate::domain::{V3, scale};
use crate::engine::{Rule, Source, Step};
use crate::rng::Rng;
use crate::spread::spread;

/// How far past the region's sides a sprite goes before it enters on the other: half of a wide one, or it would be seen
/// to leap. Never more than half the region's width, so that a narrow region stays one (SI-279).
const OVERHANG: f64 = 320.0;

pub(super) const CONSTANTS: &[Constant] = &[
    OPENING_CONSTANT,
    constant(
        "overhang",
        OVERHANG,
        "units past the region's sides at which a sprite enters again on the other side, at most half the region's width",
    ),
];

pub(super) const FOG: &[Rule] =
    &[Rule { source: Source::Rate { rate: opening, birth: fog }, actions: fog_actions, rest: 0, life: None }];
pub(super) const CLOUD: &[Rule] =
    &[Rule { source: Source::Rate { rate: opening, birth: cloud }, actions: cloud_actions, rest: 0, life: None }];

/// The region over its floor, with its overhang.
fn room(s: &Step) -> (V3, V3) {
    let (mut min, mut max) = s.block.region();
    min[1] = s.block.floor.min(max[1]);
    let over = OVERHANG.min((max[0] - min[0]) / 2.0);
    min[0] -= over;
    max[0] += over;
    (min, max)
}

/// Where a sprite starts: even over the room, however many there are ([`crate::spread`]).
fn start(s: &Step, rng: &mut Rng) -> V3 {
    let (min, max) = room(s);
    let at = spread(s.block.seed, s.block.index, s.number, rng);
    [0, 1, 2].map(|i| min[i] + (max[i] - min[i]) * at[i])
}

/// Somewhere in the region, drifting the block's way; with no direction it stands.
fn fog(s: &Step, rng: &mut Rng) -> Particle {
    let pos = start(s, rng);
    let speed = speed(s, rng);
    let vel = s.values.heading().map_or([0.0; 3], |(d, strength)| scale(d, speed * strength));
    let size = rng.range(0.8, 1.25);
    let variant = rng.below(s.block.variants);
    Particle { vel, speed, size, variant, ..Particle::at(pos) }
}

/// Like fog, but level: a cloud keeps its height.
fn cloud(s: &Step, rng: &mut Rng) -> Particle {
    let p = fog(s, rng);
    Particle { vel: [p.vel[0], 0.0, p.vel[2]], ..p }
}

fn drift(s: &Step, axes: [bool; 3]) -> Vec<Action> {
    let (min, max) = room(s);
    vec![Action::Move { streak: false }, Action::Expire(s.life), Action::Wrap { min, max, axes }]
}

fn fog_actions(s: &Step) -> Vec<Action> {
    drift(s, [true; 3])
}

fn cloud_actions(s: &Step) -> Vec<Action> {
    drift(s, [true, false, true])
}
