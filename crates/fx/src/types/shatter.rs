//! Shatter (06 §3.8.5, §3.8.6): the pieces of a picture fly from where it was struck.

use super::Constant;
use super::common::{GRAVITY_ABOUT, constant, ends, floor, speed};
use crate::actions::{Action, Particle};
use crate::domain::{V3, add, length, scale, sub, unit};
use crate::engine::{Rule, Source, Step};
use crate::rng::Rng;

const GRAVITY: f64 = 1.0;
const FRICTION: f64 = 0.4;
/// Of its speed, what a piece at the region's edge flies at; one at the impact point has all of it.
const FAR: f64 = 0.45;

pub(super) const CONSTANTS: &[Constant] = &[
    constant("gravity", GRAVITY, GRAVITY_ABOUT),
    constant("friction", FRICTION, "the part of its speed along the floor a bounce takes"),
    constant("farShare", FAR, "the part of its speed a piece at the region's edge flies at"),
];

pub(super) const RULES: &[Rule] =
    &[Rule { source: Source::Pieces(piece), actions: piece_actions, rest: 48, life: None }];

/// A piece starts in its place and flies away from the impact point and the block's way. Its variant is its number: a
/// piece is drawn as itself.
fn piece(s: &Step, at: V3, rng: &mut Rng) -> Particle {
    let away = sub(at, s.block.middle());
    let [w, h, _] = s.block.area;
    let part = (length(away) / (f64::midpoint(w, h) / 2.0).max(1.0)).min(1.0);
    let depth = rng.range(-0.6, 0.6);
    let blow = s.values.heading().map_or([0.0; 3], |(d, strength)| scale(d, 2.0 * strength));
    let out = add(add(unit(away).unwrap_or([0.0; 3]), blow), [0.0, 0.0, depth]);
    let speed = speed(s, rng) * (1.0 - (1.0 - FAR) * part);
    let spin = rng.range(-9.0, 9.0);
    Particle { vel: scale(unit(out).unwrap_or([0.0, 0.0, 1.0]), speed), speed, spin, ..Particle::at(at) }
}

fn piece_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![Action::Gravity([0.0, -GRAVITY, 0.0])];
    out.push(floor(s, FRICTION, 2.0 * GRAVITY, u32::MAX));
    out.extend(ends(s, RULES[0].rest, false, false));
    out
}
