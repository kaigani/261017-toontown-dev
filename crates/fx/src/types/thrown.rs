//! Eruption and splash (06 §3.8.5): thrown up from a small place on the floor, falling back under gravity.

use super::Constant;
use super::common::{GRAVITY_ABOUT, SPREAD_ABOUT, UP, aged, constant, ends, every, floor, thrown, within};
use super::fire::billow;
use crate::actions::{Action, Particle};
use crate::domain::{Domain, V3};
use crate::engine::{Flight, Rule, Source, Step};
use crate::rng::Rng;

const ERUPTION_GRAVITY: f64 = 1.2;
const ERUPTION_SPREAD: f64 = 16.0;
const ERUPTION_FRICTION: f64 = 0.35;
const SPLASH_GRAVITY: f64 = 1.2;
const SPLASH_SPREAD: f64 = 42.0;
/// The half angle with no direction.
const WIDE: f64 = 70.0;
/// The source's radius, in parts of the region's width.
const SOURCE: f64 = 0.03;

const SOURCE_ABOUT: &str = "the radius of the place they come from, in parts of the region's width";

pub(super) const ERUPTION_CONSTANTS: &[Constant] = &[
    constant("gravity", ERUPTION_GRAVITY, GRAVITY_ABOUT),
    constant("spread", ERUPTION_SPREAD, SPREAD_ABOUT),
    constant("friction", ERUPTION_FRICTION, "the part of its speed along the floor a bounce takes"),
    constant("sourceRadius", SOURCE, SOURCE_ABOUT),
];
pub(super) const SPLASH_CONSTANTS: &[Constant] = &[
    constant("gravity", SPLASH_GRAVITY, GRAVITY_ABOUT),
    constant("spread", SPLASH_SPREAD, SPREAD_ABOUT),
    constant("sourceRadius", SOURCE, SOURCE_ABOUT),
];

pub(super) const ERUPTION: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: eruption }, actions: eruption_actions, rest: 24, life: None }];
pub(super) const SPLASH: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: splash }, actions: splash_actions, rest: 8, life: None }];

/// A place on the floor, at the region's middle: no deeper than the region, so on its plane where it has no depth (06
/// §3.7).
fn source(s: &Step, rng: &mut Rng) -> V3 {
    let radius = s.block.area[0] * SOURCE;
    let [x, y, z] = Domain::Disc { centre: [0.0, s.block.floor, 0.0], normal: UP, radius }.point(rng);
    [x, y, z * within(s.block.area[2], radius)]
}

fn eruption(s: &Step, rng: &mut Rng) -> Particle {
    let from = source(s, rng);
    let p = thrown(s, from, UP, WIDE, ERUPTION_SPREAD, rng);
    let size = rng.range(0.6, 1.3);
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(-14.0, 14.0);
    let age = aged(s, rng);
    let variant = rng.below(s.block.variants);
    Particle { size, rotation, spin, age, variant, ..p }
}

fn splash(s: &Step, rng: &mut Rng) -> Particle {
    let from = source(s, rng);
    let p = thrown(s, from, UP, WIDE, SPLASH_SPREAD, rng);
    let size = rng.range(0.5, 1.2);
    let variant = rng.below(s.block.variants);
    Particle { size, variant, ..p }
}

fn eruption_actions(s: &Step) -> Vec<Action> {
    let mut out = if s.block.kind.flight() == Flight::Rising {
        billow(s).into()
    } else {
        vec![
            Action::Gravity([0.0, -ERUPTION_GRAVITY, 0.0]),
            floor(s, ERUPTION_FRICTION, 2.0 * ERUPTION_GRAVITY, u32::MAX),
        ]
    };
    out.extend(ends(s, ERUPTION[0].rest, s.block.kind.flight() == Flight::Along, false));
    out
}

fn splash_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![Action::Gravity([0.0, -SPLASH_GRAVITY, 0.0])];
    out.push(floor(s, 0.5, 2.0 * SPLASH_GRAVITY, 1));
    out.extend(ends(s, SPLASH[0].rest, true, false));
    out
}
