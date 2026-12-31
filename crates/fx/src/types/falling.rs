//! Rain, snow and hail (06 §3.8.5): born across the top of the region, carried by the wind, ended by the floor.

use super::Constant;
use super::common::{GRAVITY_ABOUT, constant, ends, every, floor, speed, tumble, wind};
use crate::actions::{Action, Particle};
use crate::domain::V3;
use crate::engine::{Flight, Rule, Source, Step};
use crate::rng::Rng;

const RAIN_GRAVITY: f64 = 1.2;
const RAIN_TERMINAL: f64 = 42.0;
const HAIL_GRAVITY: f64 = 1.2;
const HAIL_TERMINAL: f64 = 48.0;
const HAIL_FRICTION: f64 = 0.3;
const SNOW_SWAY: f64 = 1.2;
const SNOW_PERIOD: f64 = 40.0;
/// The fastest spin of a tumbling sprite in rain, degrees a frame.
const RAIN_SPIN: f64 = 8.0;
/// The part of the way to the wind a step goes.
const WIND: f64 = 0.1;

const TERMINAL_ABOUT: &str = "the fastest fall, units a frame; one born faster keeps its speed";

pub(super) const RAIN_CONSTANTS: &[Constant] =
    &[constant("gravity", RAIN_GRAVITY, GRAVITY_ABOUT), constant("terminalSpeed", RAIN_TERMINAL, TERMINAL_ABOUT)];
pub(super) const SNOW_CONSTANTS: &[Constant] = &[
    constant("swaySpeed", SNOW_SWAY, "the fastest sideways swing, units a frame"),
    constant("swayFrames", SNOW_PERIOD, "frames of one swing"),
];
pub(super) const HAIL_CONSTANTS: &[Constant] = &[
    constant("gravity", HAIL_GRAVITY, GRAVITY_ABOUT),
    constant("terminalSpeed", HAIL_TERMINAL, TERMINAL_ABOUT),
    constant("friction", HAIL_FRICTION, "the part of its sideways speed a bounce takes"),
];

pub(super) const RAIN: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: rain }, actions: rain_actions, rest: 0, life: None }];
pub(super) const SNOW: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: snow }, actions: snow_actions, rest: 24, life: None }];
pub(super) const HAIL: &[Rule] =
    &[Rule { source: Source::Rate { rate: every, birth: hail }, actions: hail_actions, rest: 24, life: None }];

/// A falling particle with its own speed. The places are even over the region in any wind: the top is taken wider on
/// the side the wind comes from, and what starts beside the region is born where its fall enters it. The way of its
/// first frame starts a part of a frame early, so the births of a frame do not stand in a row.
pub(super) fn fall(s: &Step, wind: V3, rng: &mut Rng) -> Particle {
    let speed = speed(s, rng);
    let (min, max) = s.block.region();
    let height = (max[1] - s.block.floor).max(0.0);
    let mut pos = [0.0, max[1], 0.0];
    let mut entered = 0.0_f64;
    for i in [0, 2] {
        // An axis without size is born on its plane.
        let drift = if max[i] > min[i] { wind[i] * height } else { 0.0 };
        let x = rng.range(min[i] - drift.max(0.0), max[i] - drift.min(0.0));
        let edge = x.clamp(min[i], max[i]);
        if drift != 0.0 {
            entered = entered.max((edge - x) / drift);
        }
        pos[i] = x;
    }
    for i in [0, 2] {
        pos[i] = (pos[i] + wind[i] * height * entered).clamp(min[i], max[i]);
    }
    pos[1] -= height * entered;
    let vel = [wind[0] * speed, -speed, wind[2] * speed];
    let early = rng.unit();
    let from = [pos[0] - vel[0] * early, pos[1] - vel[1] * early, pos[2] - vel[2] * early];
    Particle { vel, speed, ..Particle::at(from) }
}

fn rain(s: &Step, rng: &mut Rng) -> Particle {
    let p = fall(s, wind(s), rng);
    let size = rng.range(0.8, 1.2);
    let variant = rng.below(s.block.variants);
    let p = Particle { size, variant, ..p };
    if s.block.kind.flight() == Flight::Tumbling { tumble(p, RAIN_SPIN, rng) } else { p }
}

fn snow(s: &Step, rng: &mut Rng) -> Particle {
    let p = fall(s, wind(s), rng);
    let size = rng.range(0.6, 1.4);
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(-2.0, 2.0);
    let phase = rng.range(0.0, 360.0);
    let variant = rng.below(s.block.variants);
    Particle { size, rotation, spin, phase, variant, ..p }
}

fn hail(s: &Step, rng: &mut Rng) -> Particle {
    let p = fall(s, wind(s), rng);
    let size = rng.range(0.7, 1.3);
    let rotation = rng.range(0.0, 360.0);
    let spin = rng.range(-18.0, 18.0);
    let variant = rng.below(s.block.variants);
    Particle { size, rotation, spin, variant, ..p }
}

fn blow(s: &Step) -> Action {
    Action::TargetVelocity { to: wind(s), blend: [WIND, 0.0, WIND], own: true }
}

fn rain_actions(s: &Step) -> Vec<Action> {
    // One short splash where the floor throws back at all.
    let mut out = vec![Action::Gravity([0.0, -RAIN_GRAVITY, 0.0]), Action::Terminal(RAIN_TERMINAL), blow(s)];
    out.push(floor(s, 0.5, 2.0 * RAIN_GRAVITY, 1));
    out.extend(ends(s, RAIN[0].rest, s.block.kind.flight() != Flight::Tumbling, false));
    out
}

fn snow_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![blow(s), Action::Sway { amplitude: [SNOW_SWAY, 0.0, SNOW_SWAY / 2.0], period: SNOW_PERIOD }];
    out.push(floor(s, 1.0, f64::INFINITY, 0));
    out.extend(ends(s, SNOW[0].rest, s.block.kind.flight() == Flight::Along, false));
    out
}

fn hail_actions(s: &Step) -> Vec<Action> {
    let mut out = vec![Action::Gravity([0.0, -HAIL_GRAVITY, 0.0]), Action::Terminal(HAIL_TERMINAL), blow(s)];
    out.push(floor(s, HAIL_FRICTION, 2.0 * HAIL_GRAVITY, u32::MAX));
    out.extend(ends(s, HAIL[0].rest, false, false));
    out
}
