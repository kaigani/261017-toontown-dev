//! What is done to the particles every step, in their type's order (06 §4.4). Emission is the engine's
//! ([`crate::engine`]); everything here is one pass over a group, in birth order.

use tt_anim::num::{atan2_deg, cos_deg, sin_deg};

use crate::domain::{Domain, V3, add, dot, length, scale, sub, unit};

/// One particle's state (06 §4.1).
#[derive(Debug, Clone, PartialEq)]
pub struct Particle {
    /// Its birth number in its group, 0-based, births over the cap counted.
    pub number: u64,
    /// Its place among all births of its block, every group's and those over the cap counted.
    pub order: u64,
    /// Place, in particle units.
    pub pos: V3,
    /// Place a step before.
    pub previous: V3,
    /// Units a frame.
    pub vel: V3,
    /// The speed it was born with, which the wind and a terminal speed go by.
    pub speed: f64,
    /// Size, 1 = the sprite's own, before the block's *scale*.
    pub size: f64,
    /// Turn in degrees, counter-clockwise; 0 = as drawn.
    pub rotation: f64,
    /// Degrees a frame.
    pub spin: f64,
    /// Opacity before the fades, 0 to 1.
    pub alpha: f64,
    /// Steps since its birth and the age it was born with (06 §4.2's starting age).
    pub age: u32,
    /// What drag is divided by.
    pub mass: f64,
    /// The sprite variant.
    pub variant: u32,
    /// Where its own sway or twinkle starts, in degrees; on a path, the part of the way it has gone, 0 to 1.
    pub phase: f64,
    /// The sine its sway ended the last step with, which the next one starts from; `None` before its first.
    pub swing: Option<f64>,
    /// How often it has struck a surface.
    pub bounces: u32,
    /// Steps since it came to rest; `None` while it moves.
    pub landed: Option<u32>,
}

impl Particle {
    /// A particle at rest in a place, as drawn.
    #[must_use]
    pub const fn at(pos: V3) -> Self {
        Self {
            number: 0,
            order: 0,
            pos,
            previous: pos,
            vel: [0.0; 3],
            speed: 0.0,
            size: 1.0,
            rotation: 0.0,
            spin: 0.0,
            alpha: 1.0,
            age: 0,
            mass: 1.0,
            variant: 0,
            phase: 0.0,
            swing: None,
            bounces: 0,
            landed: None,
        }
    }
}

/// The turn of a sprite drawn pointing down that flies along `v`; `None` without a direction across the view.
#[must_use]
pub fn heading(v: V3) -> Option<f64> {
    (v[0] != 0.0 || v[1] != 0.0).then(|| atan2_deg(v[1], v[0]) + 90.0)
}

/// One action of a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    /// Adds an acceleration.
    Gravity(V3),
    /// Holds the speed of a fall to a terminal speed, or to the speed of birth when that is more.
    Terminal(f64),
    /// Goes a part of the way to a velocity.
    TargetVelocity {
        /// The velocity; times the particle's own speed with `own`.
        to: V3,
        /// The part of the way an axis goes in a step, 0 to 1.
        blend: V3,
        /// Whether `to` is in parts of the speed of birth.
        own: bool,
    },
    /// Air: each axis times its factor while the speed is between two bounds.
    Drag {
        /// The factors for a mass of 1.
        factor: V3,
        /// Below this speed nothing happens.
        low: f64,
        /// Above this speed nothing happens.
        high: f64,
    },
    /// A sideways swing, each particle in its own time. A type has one at most: it goes on from [`Particle::swing`].
    Sway {
        /// Its greatest velocity.
        amplitude: V3,
        /// Frames of a swing.
        period: f64,
    },
    /// Turns the way of a particle that would meet a ball, box or other region around it.
    Avoid {
        /// What is avoided.
        domain: Domain,
        /// Its middle, which particles are turned away from.
        centre: V3,
        /// How many frames ahead a particle looks.
        ahead: f64,
        /// The velocity added when the way leads into it.
        strength: f64,
    },
    /// Throws back what would cross a surface.
    Bounce {
        /// The surface.
        surface: Domain,
        /// The part of the speed across it that is kept.
        restitution: f64,
        /// The part of the speed along it that is lost.
        friction: f64,
        /// Below this speed friction is not applied.
        cutoff: f64,
        /// A particle that leaves it more slowly than this rests on it.
        rest: f64,
        /// A particle rests at its next strike after this many.
        most: u32,
    },
    /// Takes a particle around a middle, on the ellipse of two directions at right angles.
    Orbit {
        /// The middle.
        centre: V3,
        /// One half axis.
        u: V3,
        /// The other.
        v: V3,
    },
    /// Takes a particle along a broken line at its own speed, turned along the line.
    Path([V3; PATH]),
    /// Makes it larger or smaller by a factor a step, up to a bound.
    Grow {
        /// The factor.
        by: f64,
        /// The size it does not pass.
        most: f64,
    },
    /// Opacity swings between a least one and 1, each particle in its own time.
    Twinkle {
        /// The least opacity.
        least: f64,
        /// Frames of a swing.
        period: f64,
    },
    /// Holds the speed between two bounds.
    SpeedLimit {
        /// The least speed, for what moves at all.
        min: f64,
        /// The greatest speed.
        max: f64,
    },
    /// The step itself: place, turn and age.
    Move {
        /// Whether the sprite points along its way.
        streak: bool,
    },
    /// Removes what is older than a number of steps; nothing when it is below 0.
    Expire(i32),
    /// Removes what has rested for more than a number of steps.
    Settle(u32),
    /// Removes what is inside a region, or what is outside it.
    Remove {
        /// The region.
        domain: Domain,
        /// Whether what is inside goes.
        inside: bool,
    },
    /// What leaves a box comes in at its other side.
    Wrap {
        /// Its least corner.
        min: V3,
        /// Its greatest corner.
        max: V3,
        /// The axes it is done for.
        axes: [bool; 3],
    },
}

/// The points of a [`Action::Path`].
pub const PATH: usize = 9;

/// The place a part of the way along a broken line whose points stand evenly, and the direction there. Past an end it
/// goes straight on.
#[must_use]
pub fn along(path: &[V3; PATH], t: f64) -> (V3, V3) {
    let legs = (PATH - 1) as f64;
    let leg = (t * legs).clamp(0.0, legs - 1.0) as usize;
    let (a, b) = (path[leg], path[leg + 1]);
    let way = sub(b, a);
    (add(a, scale(way, t * legs - leg as f64)), way)
}

/// The velocity that takes `p` one step around a middle: a turn by as many degrees as its speed covers of the mean
/// half axis. What stands off the plane of the two keeps its distance.
fn orbit(p: &Particle, centre: V3, u: V3, v: V3) -> V3 {
    let (uu, vv) = (dot(u, u), dot(v, v));
    let mean = f64::midpoint(uu.sqrt(), vv.sqrt()).max(1.0);
    let from = sub(p.pos, centre);
    let part = |axis: V3, square: f64| if square > 0.0 { dot(from, axis) / square } else { 0.0 };
    let (a, b) = (part(u, uu), part(v, vv));
    let turn = p.speed / mean * 180.0 / std::f64::consts::PI;
    let (sin, cos) = (sin_deg(turn), cos_deg(turn));
    add(scale(u, a * cos - b * sin - a), scale(v, a * sin + b * cos - b))
}

fn bounce(p: &mut Particle, surface: &Domain, keep: f64, friction: f64, cutoff: f64, rest: f64, most: u32) {
    let Some(c) = surface.crossing(p.pos, add(p.pos, p.vel)) else { return };
    let across = dot(p.vel, c.normal);
    let along = sub(p.vel, scale(c.normal, across));
    let slowed = if length(p.vel) < cutoff { along } else { scale(along, 1.0 - friction) };
    let back = -across * keep;
    if back < rest || p.bounces >= most {
        p.pos = add(p.pos, scale(p.vel, c.at));
        p.vel = [0.0; 3];
        p.spin = 0.0;
        p.landed = Some(0);
    } else {
        p.vel = add(slowed, scale(c.normal, back));
    }
    p.bounces = p.bounces.saturating_add(1);
}

fn wrap(v: f64, min: f64, max: f64) -> f64 {
    let size = max - min;
    if size <= 0.0 || (v >= min && v <= max) {
        return v;
    }
    let w = (v - min) % size;
    min + if w < 0.0 { w + size } else { w }
}

impl Action {
    /// Whether a particle at rest still takes part.
    const fn at_rest(&self) -> bool {
        matches!(self, Self::Move { .. } | Self::Expire(_) | Self::Settle(_) | Self::Remove { .. } | Self::Wrap { .. })
    }

    /// Does it to one particle; `false` removes the particle.
    fn one(&self, p: &mut Particle) -> bool {
        match *self {
            Self::Gravity(g) => p.vel = add(p.vel, g),
            Self::Terminal(speed) => p.vel[1] = p.vel[1].max(-speed.max(p.speed)),
            Self::TargetVelocity { to, blend, own } => {
                let k = if own { p.speed } else { 1.0 };
                for i in 0..3 {
                    p.vel[i] += (to[i] * k - p.vel[i]) * blend[i];
                }
            }
            Self::Drag { factor, low, high } => {
                let speed = length(p.vel);
                if speed >= low && speed <= high {
                    for (v, f) in p.vel.iter_mut().zip(factor) {
                        *v *= 1.0 - (1.0 - f) / p.mass.max(1e-6);
                    }
                }
            }
            Self::Sway { amplitude, period } => {
                let at = |age: f64| sin_deg(p.phase + 360.0 * age / period);
                // Half the work of the step: the age is one more at each, so the sine is the same one.
                let from = p.swing.unwrap_or_else(|| at(f64::from(p.age)));
                let to = at(f64::from(p.age) + 1.0);
                p.swing = Some(to);
                p.vel = add(p.vel, scale(amplitude, to - from));
            }
            Self::Avoid { domain, centre, ahead, strength } => {
                let met = (1..=4).any(|k| domain.contains(add(p.pos, scale(p.vel, ahead * f64::from(k) / 4.0))));
                if met {
                    // Away from the middle, at right angles to the way where there is such a direction.
                    let out = sub(p.pos, centre);
                    let side = match unit(p.vel) {
                        Some(d) => sub(out, scale(d, dot(out, d))),
                        None => out,
                    };
                    if let Some(d) = unit(side).or_else(|| unit(out)) {
                        p.vel = add(p.vel, scale(d, strength));
                    }
                }
            }
            Self::Orbit { centre, u, v } => p.vel = orbit(p, centre, u, v),
            Self::Path(path) => {
                let span = length(sub(path[PATH - 1], path[0])).max(1.0);
                p.phase += p.speed / span;
                let (to, way) = along(&path, p.phase);
                p.vel = sub(to, p.pos);
                p.rotation = heading(way).unwrap_or(p.rotation);
            }
            Self::Grow { by, most } => {
                p.size =
                    if by > 1.0 { (p.size * by).min(most.max(p.size)) } else { (p.size * by).max(most.min(p.size)) };
            }
            Self::Twinkle { least, period } => {
                let swing = f64::midpoint(1.0, sin_deg(p.phase + 360.0 * f64::from(p.age) / period));
                p.alpha = least + (1.0 - least) * swing;
            }
            Self::Bounce { surface, restitution, friction, cutoff, rest, most } => {
                bounce(p, &surface, restitution, friction, cutoff, rest, most);
            }
            Self::SpeedLimit { min, max } => {
                let speed = length(p.vel);
                if speed > max {
                    p.vel = scale(p.vel, max / speed);
                } else if speed < min && speed > 0.0 {
                    p.vel = scale(p.vel, min / speed);
                }
            }
            Self::Move { streak } => {
                p.previous = p.pos;
                p.age = p.age.saturating_add(1);
                if let Some(n) = &mut p.landed {
                    *n = n.saturating_add(1);
                } else {
                    p.pos = add(p.pos, p.vel);
                    p.rotation += p.spin;
                    if streak && let Some(r) = heading(p.vel) {
                        p.rotation = r;
                    }
                }
            }
            Self::Expire(limit) => return limit < 0 || i64::from(p.age) <= i64::from(limit),
            Self::Settle(frames) => return p.landed.is_none_or(|n| n <= frames),
            Self::Remove { domain, inside } => return domain.contains(p.pos) != inside,
            Self::Wrap { min, max, axes } => {
                for i in 0..3 {
                    if axes[i] {
                        let to = wrap(p.pos[i], min[i], max[i]);
                        // The step before goes with it, so nothing seems to have flown across the region.
                        p.previous[i] += to - p.pos[i];
                        p.pos[i] = to;
                    }
                }
            }
        }
        true
    }

    /// Does it to a group; a removal keeps the birth order.
    pub fn apply(&self, group: &mut Vec<Particle>) {
        let rest = self.at_rest();
        group.retain_mut(|p| (p.landed.is_some() && !rest) || self.one(p));
    }
}
