//! What the types' tables share: the wind, the aim of a burst, the floor, and how a particle ends.

use super::Constant;
use crate::actions::{Action, Particle};
use crate::domain::{Domain, V3, direction, scale};
use crate::engine::{LANDING_FADE, Step};
use crate::rng::Rng;

pub(super) const GRAVITY_ABOUT: &str = "added to the fall each frame, units a frame";
pub(super) const SPREAD_ABOUT: &str = "the half angle, in degrees, a direction of full strength throws them within";

/// Frames' worth of particles a type bears at once at the start, where it fills its region or bursts (SI-272).
pub(super) const OPENING: f64 = 24.0;
pub(super) const OPENING_CONSTANT: Constant =
    constant("openingFrames", OPENING, "frames' worth of intensity born at once at the start of the simulation");

pub(super) const UP: V3 = [0.0, 1.0, 0.0];

pub(super) const fn constant(name: &'static str, value: f64, about: &'static str) -> Constant {
    Constant { name, value, about }
}

/// As many births a step as the intensity says.
pub(super) fn every(s: &Step) -> f64 {
    s.values.intensity
}

/// The births of a type that opens with a filled region or a burst, and goes on at its intensity.
pub(super) fn opening(s: &Step) -> f64 {
    if s.first { (s.values.intensity * OPENING).round() } else { s.values.intensity }
}

/// What a birth's reach to either side of the region's middle is multiplied by on an axis this long: 1 where it has the
/// room, 0 on an axis without size.
pub(super) fn within(size: f64, reach: f64) -> f64 {
    if reach > 0.0 { (size / 2.0 / reach).clamp(0.0, 1.0) } else { 1.0 }
}

/// A speed of the block's, between its least and its greatest.
pub(super) fn speed(s: &Step, rng: &mut Rng) -> f64 {
    let v = s.values;
    rng.range(v.speed_min.min(v.speed_max), v.speed_max.max(v.speed_min))
}

/// The wind, in parts of a particle's own speed: the direction across, by its strength.
pub(super) fn wind(s: &Step) -> V3 {
    s.values.heading().map_or([0.0; 3], |(d, strength)| [d[0] * strength, 0.0, d[2] * strength])
}

/// A particle thrown from a place at one of the block's speeds: around the block's direction, the closer the stronger
/// it is (`narrow` degrees at its full strength), or within `wide` degrees of `own` with no direction.
pub(super) fn thrown(s: &Step, from: V3, own: V3, wide: f64, narrow: f64, rng: &mut Rng) -> Particle {
    let (axis, spread) = s.values.heading().map_or((own, wide), |(d, strength)| (d, wide + (narrow - wide) * strength));
    let way = direction(axis, spread, rng);
    let speed = speed(s, rng);
    Particle { vel: scale(way, speed), speed, ..Particle::at(from) }
}

/// The age a particle is born with, so that those of a frame do not all end together: up to a quarter of its life.
pub(super) fn aged(s: &Step, rng: &mut Rng) -> u32 {
    rng.below(u32::try_from(s.life / 4).unwrap_or(0) + 1)
}

/// A turn and a spin by chance, for a sprite that tumbles.
pub(super) fn tumble(p: Particle, spin: f64, rng: &mut Rng) -> Particle {
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(-spin, spin);
    Particle { rotation, spin, ..p }
}

pub(super) fn floor(s: &Step, friction: f64, rest: f64, most: u32) -> Action {
    Action::Bounce {
        surface: Domain::Plane { point: [0.0, s.block.floor, 0.0], normal: [0.0, 1.0, 0.0] },
        restitution: s.values.bounciness / 100.0,
        friction,
        cutoff: 1.0,
        rest,
        most,
    }
}

/// The step and what ends a particle: its age, the sides of the region, a place below the floor, and its rest on the
/// floor. With `top` the region's top ends it too. The region is open on an axis without size, or nothing with a wind
/// along it would last a frame.
pub(super) fn ends(s: &Step, rest: u32, streak: bool, top: bool) -> [Action; 4] {
    let (mut min, mut max) = s.block.region();
    for i in [0, 2] {
        if max[i] <= min[i] {
            (min[i], max[i]) = (f64::NEG_INFINITY, f64::INFINITY);
        }
    }
    min[1] = s.block.floor;
    if !top || max[1] <= min[1] {
        max[1] = f64::INFINITY;
    }
    [
        Action::Move { streak },
        Action::Expire(s.life),
        Action::Remove { domain: Domain::Box(min, max), inside: false },
        Action::Settle(s.block.lying() + if s.block.fade { LANDING_FADE } else { rest }),
    ]
}
