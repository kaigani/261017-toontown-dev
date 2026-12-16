//! One block's simulation (06 §4; design note M7-design-particles §3, §5): a step a frame, from the start of the
//! simulation. A frame's state is a pure function of the block's inputs and the frame: it is reached from the start or
//! from a kept state ([`Simulation`] is `Clone`), never by going back.

use std::sync::Arc;

use crate::actions::{Action, Particle};
use crate::domain::V3;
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
    /// The first step of the simulation.
    pub first: bool,
}

/// One particle group of a type (06 line 636): how many are born a step, how, and what is done to them.
pub(crate) struct Rule {
    /// Births of this step; a part of one is kept for the next.
    pub rate: fn(&Step) -> f64,
    /// A new particle, from its own stream.
    pub birth: fn(&Step, &mut Rng) -> Particle,
    /// The actions after the emission, in order.
    pub actions: fn(&Step) -> Vec<Action>,
    /// Frames a landed particle stays when particles do not fade.
    pub rest: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Group {
    /// The part of a birth left over.
    carry: f64,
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
    /// Factors of red, green and blue.
    pub tint: V3,
    /// Steps since its birth.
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
    groups: Vec<Group>,
}

impl Simulation {
    /// Before the first step.
    #[must_use]
    pub fn new(block: Arc<Block>) -> Self {
        let groups = block.kind.rules().iter().map(|_| Group::default()).collect();
        Self { frame: i64::from(block.start) - 1, block, groups }
    }

    /// The frame of the last step.
    #[must_use]
    pub const fn frame(&self) -> i64 {
        self.frame
    }

    /// Particles alive.
    #[must_use]
    pub fn count(&self) -> usize {
        self.groups.iter().map(|g| g.alive.len()).sum()
    }

    /// One step.
    pub fn step(&mut self) {
        let first = self.frame < i64::from(self.block.start);
        self.frame += 1;
        let block = Arc::clone(&self.block);
        let at = i32::try_from(self.frame).unwrap_or(i32::MAX);
        let step = Step { block: &block, values: block.at(at), first };
        let cap = usize::try_from(block.max_particles).unwrap_or(usize::MAX);
        let rules = block.kind.rules();
        let mut alive = self.count();
        for (g, (rule, group)) in (0_u32..).zip(rules.iter().zip(&mut self.groups)) {
            group.carry += (rule.rate)(&step).max(0.0);
            while group.carry >= 1.0 {
                group.carry -= 1.0;
                let number = group.born;
                group.born += 1;
                if alive < cap {
                    let mut rng = Rng::birth(block.seed, block.index, g, number);
                    let born = (rule.birth)(&step, &mut rng);
                    group.alive.push(Particle { number, ..born });
                    alive += 1;
                }
            }
        }
        for (rule, group) in rules.iter().zip(&mut self.groups) {
            for action in (rule.actions)(&step) {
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
        for (g, group) in (0_u32..).zip(&self.groups) {
            out.extend(group.alive.iter().map(|p| Place {
                group: g,
                number: p.number,
                pos: p.pos,
                vel: p.vel,
                size: p.size * scale,
                rotation: p.rotation,
                alpha: if self.block.fade { p.alpha * faded(p, self.block.lifetime) } else { p.alpha },
                tint: p.tint,
                age: p.age,
                variant: p.variant,
            }));
        }
        out
    }
}

/// The part of a particle's opacity its age and its landing leave: the last quarter of a life, and [`LANDING_FADE`]
/// frames on the floor.
fn faded(p: &Particle, lifetime: i32) -> f64 {
    let ageing = if lifetime < 0 {
        1.0
    } else {
        let (age, life) = (f64::from(p.age), f64::from(lifetime));
        let quarter = (life / 4.0).max(1.0);
        ((life - age + 1.0) / (quarter + 1.0)).clamp(0.0, 1.0)
    };
    let landed = p.landed.map_or(1.0, |n| {
        ((f64::from(LANDING_FADE) + 1.0 - f64::from(n)) / (f64::from(LANDING_FADE) + 1.0)).clamp(0.0, 1.0)
    });
    ageing * landed
}
