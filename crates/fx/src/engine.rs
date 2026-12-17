//! One block's simulation (06 §4; design note M7-design-particles §3, §5): a step a frame, from the start of the
//! simulation. A frame's state is a pure function of the block's inputs and the frame: it is reached from the start or
//! from a kept state ([`Simulation`] is `Clone`), never by going back.

use std::sync::Arc;

use crate::actions::{Action, Particle};
use crate::domain::V3;
use crate::due::Due;
use crate::rng::Rng;
use crate::types::Kind;

/// Frames a landed particle fades over.
pub const LANDING_FADE: u32 = 12;

/// A block's eight keyframed values at one frame (06 §3.8.4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    /// Particles born a frame.
    pub intensity: f64,
    /// Sprite size, percent.
    pub scale: f64,
    /// The part of the speed a bounce keeps, percent.
    pub bounciness: f64,
    /// The least speed at birth, units a frame.
    pub speed_min: f64,
    /// The greatest speed at birth.
    pub speed_max: f64,
    /// East, north and front, -1000 to 1000.
    pub direction: V3,
}

impl Values {
    /// The direction at length 1 and its strength, 0 to 1 (06: its length against 1000). `None` for no direction: the
    /// type's own.
    #[must_use]
    pub fn heading(&self) -> Option<(V3, f64)> {
        let d = crate::domain::unit(self.direction)?;
        Some((d, (crate::domain::length(self.direction) / 1000.0).min(1.0)))
    }
}

/// How the sprites of a set fly, where that is the sprite's own and not its type's (SI-280).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flight {
    /// As the type has it.
    #[default]
    Type,
    /// Along its way, head first: a spark, driven snow.
    Along,
    /// Turned and spinning by chance, and lying on the floor for a while: a leaf, a petal, confetti.
    Tumbling,
    /// Slowed by the air, then rising, growing and thinning, where the type would let it fall: smoke.
    Rising,
}

/// Frames a tumbling sprite lies on the floor before it fades.
pub const LYING: u32 = 60;

/// What a simulation depends on, and all of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The particle type and variant.
    pub kind: Kind,
    /// The block's seed.
    pub seed: u32,
    /// Its place in its effect, 0-based.
    pub index: u32,
    /// The first frame simulated.
    pub start: i32,
    /// The most particles alive at once.
    pub max_particles: u32,
    /// The age a particle may reach; below 0 any.
    pub lifetime: i32,
    /// Whether particles fade at the end of their life and after landing.
    pub fade: bool,
    /// The region's width, height and depth. It stands on the effect's origin, centred in width and depth.
    pub area: V3,
    /// The floor's height above the region's bottom.
    pub floor: f64,
    /// The sprite variants a birth chooses from.
    pub variants: u32,
    /// A shatter's pieces: the middle of each, in the effect's own space, the nearest to the impact point first. Empty
    /// for every other type.
    pub pieces: Arc<[V3]>,
    /// The values of the frames from `values_from` on; before them the first holds, after them the last. Never empty.
    pub values: Arc<[Values]>,
    /// The frame of the first of `values`.
    pub values_from: i32,
}

impl Block {
    /// The values at a frame.
    #[must_use]
    pub fn at(&self, frame: i32) -> Values {
        let i = usize::try_from(i64::from(frame) - i64::from(self.values_from)).unwrap_or(0);
        self.values.get(i).or_else(|| self.values.last()).copied().unwrap_or_else(|| self.kind.defaults().values)
    }

    /// Frames a landed particle lies before it fades or goes.
    #[must_use]
    pub const fn lying(&self) -> u32 {
        if matches!(self.kind.flight(), Flight::Tumbling) { LYING } else { 0 }
    }

    /// What it holds in memory, in bytes.
    #[must_use]
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            .saturating_add(size_of_val::<[Values]>(&self.values))
            .saturating_add(size_of_val::<[V3]>(&self.pieces))
    }

    /// Where a shatter is struck and a burst starts: the region's middle.
    #[must_use]
    pub fn middle(&self) -> V3 {
        [0.0, self.area[1] / 2.0, 0.0]
    }

    /// The region's least and greatest corner.
    #[must_use]
    pub fn region(&self) -> (V3, V3) {
        let [w, h, d] = self.area;
        ([-w / 2.0, 0.0, -d / 2.0], [w / 2.0, h, d / 2.0])
    }
}

/// What a type's rules see of a step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Step<'a> {
    pub block: &'a Block,
    pub values: Values,
    /// The frame of the step.
    pub frame: i32,
    /// Whether it is the simulation's first.
    pub first: bool,
    /// The age its group's particles may reach; below 0 any.
    pub life: i32,
    /// Of a birth by a rate, its number in its group; 0 elsewhere.
    pub number: u64,
}

/// Where a group's births come from.
pub(crate) enum Source {
    /// So many a step; what parts of one make is born when it is whole ([`Due`]).
    Rate {
        /// Births of this step.
        rate: fn(&Step) -> f64,
        /// A new particle, from its own stream.
        birth: fn(&Step, &mut Rng) -> Particle,
    },
    /// Every piece at the simulation's first step, in the block's order.
    Pieces(fn(&Step, V3, &mut Rng) -> Particle),
    /// From the particles of an earlier group as the step before left them: a rocket's stars, a meteor's trail.
    Of {
        /// The group they come from; one before this one.
        group: usize,
        /// How many one of them bears in this step.
        births: fn(&Step, &Particle) -> u32,
        /// Whether one that bears any is gone with it.
        ends: bool,
        /// A new particle, from its parent and its own stream.
        birth: fn(&Step, &Particle, &mut Rng) -> Particle,
    },
}

/// One particle group of a type (06 line 636): how many are born a step, how, and what is done to them.
pub(crate) struct Rule {
    /// Who is born.
    pub source: Source,
    /// The actions after the emission, in order.
    pub actions: fn(&Step) -> Vec<Action>,
    /// Frames a landed particle stays when particles do not fade.
    pub rest: u32,
    /// The most frames the group's particles live, whatever the block's lifetime; `None` for the block's alone, and
    /// below 0 for no end by age at all.
    pub life: Option<i32>,
}

impl Rule {
    /// The age its particles may reach in a block; below 0 any.
    fn life(&self, block: &Block) -> i32 {
        match self.life {
            Some(most) if most < 0 || block.lifetime < 0 || block.lifetime > most => most,
            _ => block.lifetime,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Group {
    /// The births its rate makes.
    due: Due,
    /// Births so far, those over the cap included.
    born: u64,
    alive: Vec<Particle>,
}

/// A particle as it is drawn at a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// Its group.
    pub group: u32,
    /// Its birth number in the group.
    pub number: u64,
    /// Its place among all births of the block: equal depths are drawn in this order.
    pub order: u64,
    /// Where, in particle units of the effect's own space.
    pub pos: V3,
    /// Units a frame.
    pub vel: V3,
    /// Size with the block's scale: 1 = the sprite's own.
    pub size: f64,
    /// Degrees, counter-clockwise.
    pub rotation: f64,
    /// Opacity with the fades.
    pub alpha: f64,
    /// Steps since its birth and the age it was born with (06 §4.2's starting age).
    pub age: u32,
    /// The sprite variant.
    pub variant: u32,
}

/// Why a simulation stopped before its frame: whoever asked for it no longer wants it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

/// A block's state after the step of a frame. A clone is a checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Simulation {
    block: Arc<Block>,
    /// The frame of the last step; one before the start at first.
    frame: i64,
    /// Births so far over all groups, those over the cap included.
    born: u64,
    groups: Vec<Group>,
}

impl Simulation {
    /// Before the first step.
    #[must_use]
    pub fn new(block: Arc<Block>) -> Self {
        let groups = block.kind.rules().iter().map(|_| Group::default()).collect();
        Self { frame: i64::from(block.start) - 1, block, born: 0, groups }
    }

    /// The frame of the last step.
    #[must_use]
    pub const fn frame(&self) -> i64 {
        self.frame
    }

    /// What it simulates.
    #[must_use]
    pub const fn block(&self) -> &Arc<Block> {
        &self.block
    }

    /// What the state holds in memory, in bytes, without the block.
    #[must_use]
    pub fn bytes(&self) -> usize {
        let of =
            |g: &Group| g.alive.capacity().saturating_mul(size_of::<Particle>()).saturating_add(size_of::<Group>());
        self.groups.iter().map(of).fold(size_of::<Self>(), usize::saturating_add)
    }

    /// The state with `block` for its own where the two are equal, so that equal states share one.
    #[must_use]
    pub fn sharing(mut self, block: &Arc<Block>) -> Self {
        if !Arc::ptr_eq(&self.block, block) && self.block == *block {
            self.block = Arc::clone(block);
        }
        self
    }

    /// Births so far, those over the cap included.
    #[must_use]
    pub const fn born(&self) -> u64 {
        self.born
    }

    /// Particles alive.
    #[must_use]
    pub fn count(&self) -> usize {
        self.groups.iter().map(|g| g.alive.len()).sum()
    }

    /// One step.
    pub fn step(&mut self) {
        self.frame += 1;
        let block = Arc::clone(&self.block);
        let at = i32::try_from(self.frame).unwrap_or(i32::MAX);
        let first = self.frame == i64::from(block.start);
        let values = block.at(at);
        let step = |rule: &Rule| Step { block: &block, values, frame: at, first, life: rule.life(&block), number: 0 };
        let cap = usize::try_from(block.max_particles).unwrap_or(usize::MAX);
        let rules = block.kind.rules();
        let mut alive = self.count();
        let mut births = self.born;
        for (g, (n, rule)) in (0_u32..).zip(rules.iter().enumerate()) {
            let step = step(rule);
            let (before, rest) = self.groups.split_at_mut(n);
            let Some(group) = rest.first_mut() else { break };
            // A birth over the cap is discarded and keeps its number, so a higher cap does not change who the first are.
            let mut bear = |group: &mut Group, alive: &mut usize, birth: &dyn Fn(&mut Rng) -> Particle| {
                let (number, order) = (group.born, births);
                group.born += 1;
                births += 1;
                if *alive < cap {
                    let born = birth(&mut Rng::birth(block.seed, block.index, g, number));
                    group.alive.push(Particle { number, order, ..born });
                    *alive += 1;
                }
            };
            match rule.source {
                Source::Rate { rate, birth } => {
                    let due = group.due.after(rate(&step).max(0.0));
                    while group.born < due {
                        let step = Step { number: group.born, ..step };
                        bear(group, &mut alive, &|rng| birth(&step, rng));
                    }
                }
                Source::Pieces(birth) => {
                    if first && values.intensity > 0.0 {
                        // A piece is drawn as itself: its variant is its place in the block's order.
                        for (variant, at) in (0_u32..).zip(block.pieces.iter()) {
                            bear(group, &mut alive, &|rng| Particle { variant, ..birth(&step, *at, rng) });
                        }
                    }
                }
                Source::Of { group: of, births, ends, birth } => {
                    let Some(parents) = before.get_mut(of) else { continue };
                    let bearing: Vec<(Particle, u32)> = parents
                        .alive
                        .iter()
                        .filter_map(|p| Some((p.clone(), births(&step, p))).filter(|(_, n)| *n > 0))
                        .collect();
                    if ends {
                        parents.alive.retain(|p| births(&step, p) == 0);
                        alive -= bearing.len();
                    }
                    for (parent, count) in &bearing {
                        for _ in 0..*count {
                            bear(group, &mut alive, &|rng| birth(&step, parent, rng));
                        }
                    }
                }
            }
        }
        self.born = births;
        for (rule, group) in rules.iter().zip(&mut self.groups) {
            for action in (rule.actions)(&step(rule)) {
                action.apply(&mut group.alive);
            }
        }
    }

    /// Steps up to a frame; `stop` is asked before each step. A frame already passed is left as it is.
    ///
    /// # Errors
    /// [`Stopped`] when `stop` says so; the state is that of the last step done.
    pub fn run_to(&mut self, frame: i32, stop: &mut dyn FnMut() -> bool) -> Result<(), Stopped> {
        while self.frame < i64::from(frame) {
            if stop() {
                return Err(Stopped);
            }
            self.step();
        }
        Ok(())
    }

    /// The particles of the last step's frame, in the order of their groups and births.
    #[must_use]
    pub fn places(&self) -> Vec<Place> {
        let at = i32::try_from(self.frame).unwrap_or(i32::MAX);
        let scale = self.block.at(at).scale / 100.0;
        let mut out = Vec::with_capacity(self.count());
        for (g, (rule, group)) in (0_u32..).zip(self.block.kind.rules().iter().zip(&self.groups)) {
            let life = rule.life(&self.block);
            out.extend(group.alive.iter().map(|p| Place {
                group: g,
                number: p.number,
                order: p.order,
                pos: p.pos,
                vel: p.vel,
                size: p.size * scale,
                rotation: p.rotation,
                alpha: if self.block.fade { p.alpha * faded(p, life, self.block.lying()) } else { p.alpha },
                age: p.age,
                variant: p.variant,
            }));
        }
        out
    }
}

/// The part of a particle's opacity its age and its landing leave: the last quarter of a life, and [`LANDING_FADE`]
/// frames on the floor after those it lies there.
fn faded(p: &Particle, lifetime: i32, lying: u32) -> f64 {
    let ageing = if lifetime < 0 {
        1.0
    } else {
        let (age, life) = (f64::from(p.age), f64::from(lifetime));
        let quarter = (life / 4.0).max(1.0);
        ((life - age + 1.0) / (quarter + 1.0)).clamp(0.0, 1.0)
    };
    let landed = p.landed.map_or(1.0, |n| {
        let n = f64::from(n.saturating_sub(lying));
        ((f64::from(LANDING_FADE) + 1.0 - n) / (f64::from(LANDING_FADE) + 1.0)).clamp(0.0, 1.0)
    });
    ageing * landed
}
