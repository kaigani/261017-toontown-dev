//! The engine's unit tests (design note M7-design-particles §3, §11): the generator against numbers worked out apart
//! from this code, the domains and actions against numbers worked out by hand, and the falling types' own rules.

use std::sync::Arc;

use tt_model::entities::effect::ParticleType;

use crate::actions::{Action, Particle, heading};
use crate::domain::{Domain, V3, length, sub};
use crate::engine::{Block, Flight, LANDING_FADE, LYING, Place, Simulation, Stopped, Values};
use crate::rng::{BLOCK_STREAM, Rng};
use crate::shatter::{MOST_CELLS, cells, centre};
use crate::types::{Kind, TYPES, cap, variants};

fn near(a: V3, b: V3) -> bool {
    length(sub(a, b)) < 1e-9
}

// ----- the generator ----------------------------------------------------------------------------------------------------

/// The states a birth's stream starts from, worked out from the note's formula by another program: all inputs 0, each
/// input one further in turn, and the largest of each.
#[test]
fn a_births_stream_starts_at_the_stated_state() {
    for (seed, block, group, birth, state) in [
        (0, 0, 0, 0, [0x78AE_5A9A_6B5F_D45E, 0xB989_5A2B_6859_2DF1, 0x4D93_6ECE_81FE_4F66, 0x4F26_A0BB_6E39_6FF7]),
        (1, 0, 0, 0, [0x348C_3D1A_F8BE_C8E5, 0xE848_B573_3000_8CFB, 0xE975_2A8F_F382_EB96, 0x479C_99A2_9667_BC18]),
        (0, 1, 0, 0, [0xF192_64EC_81B7_7BD5, 0xA9D7_508C_3805_069E, 0xC6A1_B6A6_0DA6_36CC, 0xADD3_97E4_4508_E7BE]),
        (0, 0, 1, 0, [0xF7FB_34D9_ECCD_0982, 0xDDDB_A4ED_9430_46CC, 0xE5A2_CF49_9E8A_1260, 0x5A35_4763_03B7_6995]),
        (0, 0, 0, 1, [0x2B06_1942_0FA9_7989, 0x2D3A_682A_6758_7FC5, 0xFF6E_0D97_C059_DBFD, 0x26F4_EA26_1F68_19D8]),
        (
            u32::MAX,
            u32::MAX,
            BLOCK_STREAM,
            u64::MAX,
            [0x1781_D71C_2D81_1CB9, 0x3293_199B_6661_37AB, 0x5D95_3638_230A_2D4D, 0x7F4D_34A3_AEC0_16D0],
        ),
    ] {
        assert_eq!(Rng::birth(seed, block, group, birth).state(), state, "({seed}, {block}, {group}, {birth})");
    }
}

/// The generator's published sequence from the state 1, 2, 3, 4, and the first 1,000 values of three seeds.
#[test]
fn the_generators_numbers_are_the_stated_ones() {
    let mut r = Rng::from_state([1, 2, 3, 4]);
    let got: Vec<u64> = (0..6).map(|_| r.next_u64()).collect();
    let published =
        [11520, 0, 1_509_978_240, 1_215_971_899_390_074_240, 1_216_172_134_540_287_360, 607_988_272_756_665_600];
    assert_eq!(got, published);

    for (seed, first, all) in [
        (0, [0x926C_D0AB_D689_B147, 0xDBB6_3502_DC10_ADD7, 0x06BD_F3CE_AA7E_5D11], 0xE8DB_4834_A997_D1F3),
        (1, [0x63F2_9FB8_0C64_11E4, 0x1CD1_3C34_D56D_7436, 0x304A_4CF9_ABC8_3EC0], 0x3E94_B51F_F387_E790),
        (u32::MAX, [0x08A8_6880_4320_FACF, 0x8227_D625_3483_847D, 0x489E_3DB8_0244_6E6E], 0xEEAB_0FE5_554A_3D12_u64),
    ] {
        let mut r = Rng::birth(seed, 0, 0, 0);
        let values: Vec<u64> = (0..1000).map(|_| r.next_u64()).collect();
        assert_eq!(values[..3], first, "seed {seed}");
        assert_eq!(hash(&values), all, "seed {seed}");
    }
}

/// FNV-1a over whole words.
fn hash(words: &[u64]) -> u64 {
    words.iter().fold(0xCBF2_9CE4_8422_2325, |h, w| (h ^ w).wrapping_mul(0x100_0000_01B3))
}

#[test]
fn a_state_of_zeros_is_replaced() {
    assert_ne!(Rng::from_state([0; 4]).next_u64() | Rng::from_state([0; 4]).state()[0], 0);
    let mut r = Rng::from_state([0; 4]);
    assert!((0..100).any(|_| r.next_u64() != 0));
}

/// The chi-square of the pairs (a birth's first number, the next birth's) on a grid of 16 by 16; the mean; the
/// correlation of neighbours.
fn neighbours(firsts: &[f64]) -> (f64, f64, f64) {
    let n = (firsts.len() - 1) as f64;
    let cell = |x: f64| ((x * 16.0) as usize).min(15);
    let mut grid = [0.0_f64; 256];
    for w in firsts.windows(2) {
        grid[cell(w[0]) * 16 + cell(w[1])] += 1.0;
    }
    let chi = grid.iter().map(|c| (c - n / 256.0) * (c - n / 256.0) / (n / 256.0)).sum();
    let mean = firsts[..firsts.len() - 1].iter().sum::<f64>() / n;
    let (mut xy, mut xx) = (0.0, 0.0);
    for w in firsts.windows(2) {
        xy += (w[0] - mean) * (w[1] - mean);
        xx += (w[0] - mean) * (w[0] - mean);
    }
    (chi, mean, if xx > 0.0 { xy / xx } else { 1.0 })
}

/// Births that follow each other share nothing: the mean within five standard errors, no correlation, and the pairs even
/// over a grid (255 degrees). The control puts the birth number into the generator unmixed and must fail.
#[test]
fn births_that_follow_each_other_share_nothing() {
    let mixed: Vec<f64> = (0..=10_000).map(|n| Rng::birth(7, 0, 0, n).unit()).collect();
    let (chi, mean, r) = neighbours(&mixed);
    assert!((mean - 0.5).abs() < 0.015 && r.abs() < 0.05 && chi < 360.0, "mean {mean}, r {r}, chi-square {chi}");

    let raw: Vec<f64> = (0..=10_000).map(|n| Rng::from_state([7 + n, 0, 0, 0]).unit()).collect();
    assert!(neighbours(&raw).0 > 360.0, "the control must fail the pairs' test");
}

#[test]
fn a_whole_number_stays_below_its_bound() {
    let mut r = Rng::birth(3, 0, 0, 0);
    let mut seen = [0; 5];
    for _ in 0..5000 {
        seen[r.below(5) as usize] += 1;
    }
    assert!(seen.iter().all(|n| (900..1100).contains(n)), "{seen:?}");
    assert_eq!(r.below(0), 0);
    assert_eq!(r.below(1), 0);
    assert!((r.range(4.0, 4.0) - 4.0).abs() < f64::EPSILON);
}

// ----- the domains ------------------------------------------------------------------------------------------------------

const UP: V3 = [0.0, 1.0, 0.0];

fn domains() -> [(&'static str, Domain, V3); 10] {
    // Each with the middle its points lie evenly around.
    [
        ("point", Domain::Point([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]),
        ("line", Domain::Line([0.0; 3], [4.0, 2.0, 0.0]), [2.0, 1.0, 0.0]),
        ("triangle", Domain::Triangle([0.0; 3], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0]), [1.0, 1.0, 0.0]),
        ("rectangle", Domain::Rectangle { corner: [0.0; 3], u: [4.0, 0.0, 0.0], v: [0.0, 0.0, 2.0] }, [2.0, 0.0, 1.0]),
        ("disc", Domain::Disc { centre: [0.0, 5.0, 0.0], normal: UP, radius: 2.0 }, [0.0, 5.0, 0.0]),
        ("plane", Domain::Plane { point: [1.0, 0.0, 0.0], normal: UP }, [1.0, 0.0, 0.0]),
        ("box", Domain::Box([-1.0, 0.0, 2.0], [1.0, 4.0, 4.0]), [0.0, 2.0, 3.0]),
        ("cylinder", Domain::Cylinder { from: [0.0; 3], to: [0.0, 4.0, 0.0], radius: 1.0 }, [0.0, 2.0, 0.0]),
        // A cone's middle is three quarters of the way from its tip.
        ("cone", Domain::Cone { tip: [0.0; 3], base: [0.0, 4.0, 0.0], radius: 1.0 }, [0.0, 3.0, 0.0]),
        ("sphere", Domain::Sphere { centre: [1.0, 1.0, 1.0], radius: 2.0 }, [1.0, 1.0, 1.0]),
    ]
}

/// A random point of each of the ten is in it, and 20,000 of them lie around its middle.
#[test]
fn a_random_point_of_a_domain_is_in_it_and_every_part_alike() {
    for (name, d, middle) in domains() {
        let mut rng = Rng::birth(11, 0, 0, 0);
        let mut sum = [0.0; 3];
        for _ in 0..20_000 {
            let p = d.point(&mut rng);
            if let Domain::Plane { point, .. } = d {
                // "In" a plane is on it or behind it; the sum of rounding can put a point a hair before it.
                assert!(p[1].abs() < 1e-12 && length(sub(p, point)) <= 1.0 + 1e-12, "{name}: {p:?}");
            } else {
                assert!(d.contains(p) || inside_but_for_rounding(&d, p), "{name}: {p:?}");
            }
            for i in 0..3 {
                sum[i] += p[i] / 20_000.0;
            }
        }
        assert!(length(sub(sum, middle)) < 0.05, "{name}: the middle of its points is {sum:?}, not {middle:?}");
    }
}

/// A point made on a round domain's very edge may be outside it by rounding.
fn inside_but_for_rounding(d: &Domain, p: V3) -> bool {
    match *d {
        Domain::Cylinder { from, to, radius } => Domain::Cylinder { from, to, radius: radius + 1e-9 }.contains(p),
        Domain::Cone { tip, base, radius } => Domain::Cone { tip, base, radius: radius + 1e-9 }.contains(p),
        Domain::Sphere { centre, radius } => Domain::Sphere { centre, radius: radius + 1e-9 }.contains(p),
        _ => false,
    }
}

#[test]
fn a_domain_tells_inside_from_outside() {
    for (d, inside, outside) in [
        (Domain::Point([1.0; 3]), [1.0; 3], [1.0, 1.0, 1.1]),
        (Domain::Line([0.0; 3], [4.0, 0.0, 0.0]), [4.0, 0.0, 0.0], [4.1, 0.0, 0.0]),
        (Domain::Triangle([0.0; 3], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0]), [1.4, 1.4, 0.0], [1.6, 1.6, 0.0]),
        (
            Domain::Rectangle { corner: [0.0; 3], u: [4.0, 0.0, 0.0], v: [0.0, 0.0, 2.0] },
            [4.0, 0.0, 2.0],
            [4.0, 0.0, 2.1],
        ),
        (Domain::Disc { centre: [0.0; 3], normal: UP, radius: 2.0 }, [1.4, 0.0, 1.4], [1.5, 0.0, 1.5]),
        (Domain::Plane { point: [0.0; 3], normal: UP }, [9.0, -1.0, 9.0], [0.0, 0.1, 0.0]),
        (Domain::Box([0.0; 3], [1.0; 3]), [1.0; 3], [1.0, 1.1, 1.0]),
        (Domain::Cylinder { from: [0.0; 3], to: [0.0, 4.0, 0.0], radius: 1.0 }, [0.7, 4.0, 0.7], [0.8, 2.0, 0.8]),
        (Domain::Cone { tip: [0.0; 3], base: [0.0, 4.0, 0.0], radius: 1.0 }, [0.5, 2.0, 0.0], [0.6, 2.0, 0.0]),
        (Domain::Sphere { centre: [0.0; 3], radius: 2.0 }, [0.0, -2.0, 0.0], [1.2, 1.2, 1.2]),
    ] {
        assert!(d.contains(inside) && !d.contains(outside), "{d:?}");
    }
}

/// Crossings worked out by hand: where on the way, and the normal on the side it came from.
#[test]
fn a_way_crosses_a_surface_where_it_meets_it() {
    let floor = Domain::Plane { point: [0.0, 1.0, 0.0], normal: UP };
    let c = floor.crossing([0.0, 4.0, 0.0], [8.0, 0.0, 0.0]).unwrap();
    assert!((c.at - 0.75).abs() < 1e-12 && near(c.normal, UP));
    assert_eq!(floor.crossing([0.0, 0.0, 0.0], [0.0, 4.0, 0.0]), None, "a plane is struck from its normal's side");
    assert_eq!(floor.crossing([0.0, 4.0, 0.0], [0.0, 2.0, 0.0]), None, "it ends before the floor");
    assert!(floor.crossing([0.0, 1.0, 0.0], [0.0, 0.0, 0.0]).is_some_and(|c| c.at == 0.0), "from the floor down");
    assert_eq!(floor.crossing([0.0, 1.0, 0.0], [5.0, 1.0, 0.0]), None, "along the floor");

    let wall = Domain::Rectangle { corner: [2.0, 0.0, 0.0], u: [0.0, 2.0, 0.0], v: [0.0, 0.0, 2.0] };
    let there = wall.crossing([0.0, 1.0, 1.0], [4.0, 1.0, 1.0]).unwrap();
    let back = wall.crossing([4.0, 1.0, 1.0], [0.0, 1.0, 1.0]).unwrap();
    assert!((there.at - 0.5).abs() < 1e-12 && near(there.normal, [-1.0, 0.0, 0.0]));
    assert!((back.at - 0.5).abs() < 1e-12 && near(back.normal, [1.0, 0.0, 0.0]));
    assert_eq!(wall.crossing([0.0, 3.0, 1.0], [4.0, 3.0, 1.0]), None, "beside the wall");

    let disc = Domain::Disc { centre: [0.0; 3], normal: UP, radius: 1.0 };
    assert!(disc.crossing([0.9, 1.0, 0.0], [0.9, -1.0, 0.0]).is_some());
    assert_eq!(disc.crossing([1.1, 1.0, 0.0], [1.1, -1.0, 0.0]), None);
    assert_eq!(Domain::Sphere { centre: [0.0; 3], radius: 1.0 }.crossing([0.0, 2.0, 0.0], [0.0, -2.0, 0.0]), None);
}

// ----- the actions ------------------------------------------------------------------------------------------------------

fn moving(pos: V3, vel: V3) -> Particle {
    Particle { vel, speed: length(vel), ..Particle::at(pos) }
}

/// What one action makes of one particle; `None` when it removes it.
fn after(a: Action, p: Particle) -> Option<Particle> {
    let mut group = vec![p];
    a.apply(&mut group);
    group.pop()
}

#[test]
fn the_forces_change_the_velocity_as_worked_out() {
    let p = moving([0.0; 3], [2.0, -3.0, 0.0]);
    assert!(near(after(Action::Gravity([0.0, -1.5, 0.0]), p.clone()).unwrap().vel, [2.0, -4.5, 0.0]));
    // A fall of 50 is held to 42; one born with 60 keeps it.
    let fast = moving([0.0; 3], [0.0, -50.0, 0.0]);
    let held = after(Action::Terminal(42.0), Particle { speed: 30.0, ..fast.clone() }).unwrap();
    assert!(near(held.vel, [0.0, -42.0, 0.0]));
    assert!(near(after(Action::Terminal(42.0), Particle { speed: 60.0, ..fast }).unwrap().vel, [0.0, -50.0, 0.0]));
    // A tenth of the way from 2 to 12 across, nothing down.
    let blown = Action::TargetVelocity { to: [12.0, 0.0, 0.0], blend: [0.1, 0.0, 0.1], own: false };
    assert!(near(after(blown, p.clone()).unwrap().vel, [3.0, -3.0, 0.0]));
    let own = Action::TargetVelocity { to: [2.0, 0.0, 0.0], blend: [0.5, 0.0, 0.0], own: true };
    assert!(near(after(own, Particle { speed: 4.0, ..p.clone() }).unwrap().vel, [5.0, -3.0, 0.0]));
    // Drag of 0.5 takes half from a mass of 1, a quarter from a mass of 2, and nothing outside its speeds.
    let drag = Action::Drag { factor: [0.5; 3], low: 1.0, high: 10.0 };
    assert!(near(after(drag, p.clone()).unwrap().vel, [1.0, -1.5, 0.0]));
    assert!(near(after(drag, Particle { mass: 2.0, ..p.clone() }).unwrap().vel, [1.5, -2.25, 0.0]));
    let slow = moving([0.0; 3], [0.5, 0.0, 0.0]);
    assert!(near(after(drag, slow).unwrap().vel, [0.5, 0.0, 0.0]));
    // The speed 5 of (3, 4) held to 2.5, and raised to 10.
    let q = moving([0.0; 3], [3.0, 4.0, 0.0]);
    let limit = |min, max| Action::SpeedLimit { min, max };
    assert!(near(after(limit(0.0, 2.5), q.clone()).unwrap().vel, [1.5, 2.0, 0.0]));
    assert!(near(after(limit(10.0, 20.0), q).unwrap().vel, [6.0, 8.0, 0.0]));
    assert!(near(after(limit(10.0, 20.0), Particle::at([0.0; 3])).unwrap().vel, [0.0; 3]), "what is still stays so");
}

/// A swing gives back over its period what it took, and a quarter of the period in it has its full velocity.
#[test]
fn a_sway_swings_around_the_way() {
    let sway = Action::Sway { amplitude: [2.0, 0.0, 0.0], period: 40.0 };
    let mut p = moving([0.0; 3], [0.0, -3.0, 0.0]);
    for age in 0..40 {
        p.age = age;
        p = after(sway, p).unwrap();
        if age == 9 {
            assert!(near(p.vel, [2.0, -3.0, 0.0]), "{:?}", p.vel);
        }
    }
    assert!(near(p.vel, [0.0, -3.0, 0.0]), "{:?}", p.vel);
}

/// The sine a particle keeps from one step to the next is the one it would work out: to the bit, at any age and phase.
#[test]
fn a_sway_goes_on_from_the_sine_it_kept() {
    let sway = Action::Sway { amplitude: [1.2, 0.0, 0.6], period: 40.0 };
    for i in 0..50_u32 {
        let start = Particle { phase: f64::from(i) * 7.31, age: i * 13, ..moving([0.0; 3], [0.3, -3.0, 0.1]) };
        let (mut kept, mut afresh) = (start.clone(), start);
        for _ in 0..300 {
            (kept, afresh) = (after(sway, kept).unwrap(), after(sway, afresh).unwrap());
            assert_eq!(kept.vel.map(f64::to_bits), afresh.vel.map(f64::to_bits));
            (kept.age, afresh.age) = (kept.age + 1, afresh.age + 1);
            afresh.swing = None;
        }
        assert!(kept.swing.is_some());
    }
}

#[test]
fn a_particle_turns_from_what_it_would_meet() {
    let ball = Domain::Sphere { centre: [10.0, 0.0, 0.0], radius: 2.0 };
    let avoid = Action::Avoid { domain: ball, centre: [10.0, 0.0, 0.0], ahead: 4.0, strength: 1.0 };
    // One frame of 4 along: 10 is met at a quarter of 4 frames. It passes above the middle and is pushed up.
    let p = after(avoid, moving([6.0, 1.0, 0.0], [4.0, 0.0, 0.0])).unwrap();
    assert!(near(p.vel, [4.0, 1.0, 0.0]), "{:?}", p.vel);
    let away = after(avoid, moving([6.0, 1.0, 0.0], [-4.0, 0.0, 0.0])).unwrap();
    assert!(near(away.vel, [-4.0, 0.0, 0.0]));
}

#[test]
fn a_bounce_gives_back_its_part_of_the_speed() {
    let on = |restitution, friction, rest, most| Action::Bounce {
        surface: Domain::Plane { point: [0.0; 3], normal: UP },
        restitution,
        friction,
        cutoff: 0.0,
        rest,
        most,
    };
    let p = moving([0.0, 1.0, 0.0], [4.0, -4.0, 0.0]);
    let thrown = after(on(0.5, 0.25, 1.0, 9), p.clone()).unwrap();
    assert!(near(thrown.vel, [3.0, 2.0, 0.0]) && thrown.bounces == 1 && thrown.landed.is_none());
    // Thrown back at 0.4, which is under 1: it rests where it struck, a quarter of its way on.
    let rests = after(on(0.1, 0.25, 1.0, 9), p.clone()).unwrap();
    assert!(near(rests.pos, [1.0, 0.0, 0.0]) && near(rests.vel, [0.0; 3]) && rests.landed == Some(0));
    // And at the strike after the most it may make.
    let most = after(on(0.5, 0.25, 1.0, 2), Particle { bounces: 2, ..p.clone() }).unwrap();
    assert!(most.landed == Some(0));
    // A particle at rest takes no more part in it.
    let again = after(on(0.5, 0.25, 1.0, 9), Particle { landed: Some(3), ..p }).unwrap();
    assert!(near(again.vel, [4.0, -4.0, 0.0]));
}

#[test]
fn a_step_moves_turns_and_ages() {
    let p = Particle { spin: 10.0, ..moving([1.0, 1.0, 0.0], [3.0, 0.0, 0.0]) };
    let m = after(Action::Move { streak: false }, p.clone()).unwrap();
    assert!(near(m.pos, [4.0, 1.0, 0.0]) && near(m.previous, [1.0, 1.0, 0.0]) && m.age == 1);
    assert!((m.rotation - 10.0).abs() < 1e-12);
    // A sprite drawn pointing down that flies to the right is turned a quarter counter-clockwise.
    let s = after(Action::Move { streak: true }, p.clone()).unwrap();
    assert!((s.rotation - 90.0).abs() < 1e-9, "{}", s.rotation);
    assert!((heading([0.0, -1.0, 0.0]).unwrap()).abs() < 1e-9);
    assert_eq!(heading([0.0, 0.0, 5.0]), None);
    let rested = after(Action::Move { streak: false }, Particle { landed: Some(2), ..p }).unwrap();
    assert!(near(rested.pos, [1.0, 1.0, 0.0]) && rested.landed == Some(3) && rested.age == 1);
}

#[test]
fn what_is_old_or_rested_or_outside_is_removed_at_its_bound() {
    let aged = |age| Particle { age, ..Particle::at([0.0; 3]) };
    assert!(after(Action::Expire(5), aged(5)).is_some() && after(Action::Expire(5), aged(6)).is_none());
    assert!(after(Action::Expire(-1), aged(u32::MAX)).is_some(), "below 0 is any age");
    assert!(after(Action::Expire(0), aged(0)).is_some() && after(Action::Expire(0), aged(1)).is_none());
    let rested = |n| Particle { landed: Some(n), ..Particle::at([0.0; 3]) };
    assert!(after(Action::Settle(12), rested(12)).is_some() && after(Action::Settle(12), rested(13)).is_none());
    assert!(after(Action::Settle(0), Particle::at([0.0; 3])).is_some(), "what moves has not rested");
    let cube = Domain::Box([-1.0; 3], [1.0; 3]);
    let remove = |inside| Action::Remove { domain: cube, inside };
    let (inn, out) = (Particle::at([1.0, 0.0, 0.0]), Particle::at([1.5, 0.0, 0.0]));
    assert!(after(remove(false), inn.clone()).is_some() && after(remove(false), out.clone()).is_none());
    assert!(after(remove(true), inn).is_none() && after(remove(true), out).is_some());
}

#[test]
fn what_leaves_a_box_comes_in_at_its_other_side() {
    let w = Action::Wrap { min: [-1.0; 3], max: [1.0; 3], axes: [true, false, true] };
    let p = Particle { previous: [0.9, 0.0, 0.0], ..Particle::at([1.25, 5.0, -1.5]) };
    let q = after(w, p).unwrap();
    assert!(near(q.pos, [-0.75, 5.0, 0.5]), "{:?}", q.pos);
    assert!(near(q.previous, [-1.1, 0.0, 2.0]), "{:?}", q.previous);
    // An axis without size holds everything.
    let flat = Action::Wrap { min: [0.0; 3], max: [0.0; 3], axes: [true; 3] };
    assert!(near(after(flat, Particle::at([3.0; 3])).unwrap().pos, [3.0; 3]));
}

#[test]
fn a_removal_keeps_the_birth_order() {
    let mut group: Vec<Particle> =
        (0..6).map(|n| Particle { number: n, age: u32::from(n % 2 == 0) * 9, ..Particle::at([0.0; 3]) }).collect();
    Action::Expire(5).apply(&mut group);
    assert_eq!(group.iter().map(|p| p.number).collect::<Vec<_>>(), [1, 3, 5]);
}

// ----- the step, and rain, snow and hail ---------------------------------------------------------------------------------

const FALLING: [ParticleType; 3] = [ParticleType::Rain, ParticleType::Snow, ParticleType::Hail];

/// Every type with every variant.
fn kinds() -> Vec<Kind> {
    TYPES
        .iter()
        .flat_map(|ty| match variants(*ty) {
            [] => vec![Kind::new(*ty, None).unwrap()],
            names => names.iter().map(|v| Kind::new(*ty, Some(v)).unwrap()).collect(),
        })
        .collect()
}

/// Three births in ten frames at 0.3 a frame (G-57 item 1), and 999 in 100 at 9.99 whatever the cap discards.
#[test]
fn parts_of_a_birth_add_up() {
    for (intensity, frames, cap, born, alive) in [(0.3, 10, 100, 3, 3), (9.99, 100, 5, 999, 5)] {
        let mut b = block(ParticleType::Snow);
        let still = Values { intensity, speed_min: 0.0, speed_max: 0.0, direction: [0.0; 3], ..b.values[0] };
        (b.max_particles, b.lifetime, b.area, b.values) = (cap, -1, [1999.0; 3], [still].into());
        let mut s = Simulation::new(Arc::new(b));
        s.run_to(frames, &mut || false).unwrap();
        assert_eq!((s.born(), s.count()), (born, alive), "{intensity} a frame");
    }
}

fn block(ty: ParticleType) -> Block {
    of(Kind::new(ty, None).unwrap())
}

/// A block as a new one of its type is; a shatter breaks into twelve pieces.
fn of(kind: Kind) -> Block {
    let pieces: Vec<V3> =
        (0..12).map(|i| [f64::from(i % 4) * 100.0 - 150.0, f64::from(i / 4) * 100.0 + 500.0, 0.0]).collect();
    let d = kind.defaults();
    Block {
        kind,
        seed: 1234,
        index: 0,
        start: 1,
        max_particles: d.max_particles,
        lifetime: d.lifetime,
        fade: d.fade,
        area: d.area,
        floor: d.floor,
        variants: 3,
        pieces: if kind.ty() == ParticleType::Shatter { Arc::from(pieces) } else { Arc::from([]) },
        values: Arc::from([d.values]),
        values_from: 1,
    }
}

fn with(b: Block, f: impl FnOnce(&mut Values)) -> Block {
    let mut v = b.at(b.start);
    f(&mut v);
    Block { values: Arc::from([v]), ..b }
}

fn at(b: &Block, frame: i32) -> Vec<Place> {
    let mut s = Simulation::new(Arc::new(b.clone()));
    s.run_to(frame, &mut || false).unwrap();
    s.places()
}

/// Every number of a frame, in order.
fn bytes(places: &[Place]) -> u64 {
    let mut words = vec![places.len() as u64];
    for p in places {
        words.extend([u64::from(p.group), p.number, u64::from(p.age), u64::from(p.variant)]);
        let reals = [p.size, p.rotation, p.alpha];
        words.extend(p.pos.iter().chain(&p.vel).chain(&reals).map(|v| v.to_bits()));
    }
    hash(&words)
}

/// Frame N is the same bytes whether it is asked for first, after a later one, in a run, or from a kept state.
#[test]
fn a_frame_is_the_same_however_it_is_reached() {
    for ty in kinds() {
        let b = of(ty);
        let first = at(&b, 60);
        assert!(!first.is_empty(), "{ty:?}");
        let mut run = Simulation::new(Arc::new(b.clone()));
        let mut kept = None;
        for f in 1..=110 {
            run.step();
            if f == 24 {
                kept = Some(run.clone());
            }
            if f == 60 {
                assert_eq!(run.places(), first, "{ty:?}: in a run");
            }
        }
        assert_eq!(at(&b, 60), first, "{ty:?}: asked for again after a later one");
        let mut from = kept.unwrap();
        from.run_to(60, &mut || false).unwrap();
        assert_eq!(bytes(&from.places()), bytes(&first), "{ty:?}: from the state kept at 24");
        from.run_to(30, &mut || false).unwrap();
        assert_eq!(from.frame(), 60, "a frame already passed is left as it is");
    }
}

/// The particles of every type and variant by default, at three frames, on every system and in both builds.
#[test]
fn the_default_particles_are_the_recorded_ones() {
    let got: Vec<(String, &str, [u64; 3])> = kinds()
        .iter()
        .map(|k| (format!("{:?}", k.ty()), k.variant().unwrap_or(""), [1, 48, 240].map(|f| bytes(&at(&of(*k), f)))))
        .collect();
    let want: Vec<_> = RECORDED.iter().map(|(ty, v, f)| ((*ty).to_owned(), *v, *f)).collect();
    assert!(got == want, "{got:#X?}");
}

const RECORDED: &[(&str, &str, [u64; 3])] = &[
    ("Rain", "", [0x7824_2e57_09ce_f5f7, 0x1ac1_24b0_4cd8_01a1, 0x419b_f427_3183_db6f]),
    ("Snow", "", [0xb084_ec43_20be_71f9, 0x680f_86f4_9a2d_8b69, 0x211d_2235_8016_13f5]),
    ("Hail", "", [0x187d_2639_6181_76c6, 0x55be_2308_d33c_60bf, 0xc1c0_41a6_1902_0d05]),
    ("Fog", "", [0x0461_558e_4554_eb70, 0x17b7_3427_3f38_c3fe, 0xb2ea_3f31_858d_6204]),
    ("Cloud", "", [0xf100_5935_f060_f2a4, 0x4fcf_bff9_692d_9456, 0xcc0b_3e8b_e469_fa90]),
    ("Eruption", "", [0x5f5c_9ac7_1e51_41e0, 0x109b_bb9b_6e4c_3229, 0x2865_b7d3_cd09_5883]),
    ("Shatter", "", [0xf27d_4974_e3b9_9ec8, 0x9d96_5ddc_3a4e_5f6a, 0xaf63_bd4c_8601_b7df]),
    ("Magic", "glitter", [0x07b6_fca2_124b_b0be, 0xdf01_fa75_4305_04d0, 0x20b8_3328_3024_0401]),
    ("Magic", "bubbles", [0x8576_6ebe_6ccd_e829, 0x4d7a_6fcf_babd_6df1, 0x91f4_6676_057b_40aa]),
    ("Magic", "radiatingStars", [0x50c8_f841_ebd6_f33b, 0x2473_0d23_ed40_2481, 0x610a_1d73_536f_5f4a]),
    ("Magic", "spinningStars", [0x74ec_6f54_87c6_16a3, 0x7049_46f1_182e_9648, 0x53eb_8a39_59d0_2945]),
    ("Magic", "circlingStars", [0xaf63_bd4c_8601_b7df, 0x1838_9470_7581_553f, 0xb5fd_5146_bd42_d4ed]),
    ("Explosion", "blast", [0x23da_0305_ea7a_180a, 0x1c6a_05b8_5239_df3c, 0x6875_7f49_1a7c_2129]),
    ("Explosion", "electricSparks", [0x4412_ed4f_927a_d283, 0xc7b0_b94a_28aa_f32e, 0x61d8_9ce2_fe0b_4eac]),
    ("Explosion", "fireworks", [0x820e_5f76_894c_ca7d, 0xcc2b_d14f_5198_762c, 0x9aae_88d7_de3b_bd56]),
    ("Splash", "", [0xcd88_7e75_34c8_2b50, 0x105a_be9f_d0d6_8c97, 0x5ea0_9139_6abd_3caa]),
    ("Fire", "flame", [0xffc1_36d4_f6fb_0089, 0x14a8_bc3a_4395_34f6, 0x42d2_69c7_7ae4_4514]),
    ("Fire", "smoke", [0xb54a_541b_f66c_9c15, 0x2ae3_3433_4fa2_f2f7, 0x7cf8_42a5_5fbd_3378]),
    ("Fire", "sparks", [0x502e_cac4_6ef5_26af, 0x4a30_ae71_6603_bf4d, 0xdcf9_1f79_c944_cb28]),
    ("Celestial", "fireBurst", [0xc68e_d326_74d0_8f40, 0x5406_3054_7196_a82a, 0x2c24_bf73_cea0_ed15]),
    ("Celestial", "lightBurst", [0x69d7_0f8f_7f4f_e08a, 0x556b_d67b_8130_79c4, 0xb2ff_ff02_8f2c_9ca6]),
    ("Celestial", "meteorRain", [0xaf63_bd4c_8601_b7df, 0xa340_2503_c672_e352, 0xb887_a70e_c5d8_3fc3]),
];

#[test]
fn the_seed_and_the_blocks_place_choose_the_particles() {
    let b = block(ParticleType::Rain);
    let of = |b: &Block| bytes(&at(b, 20));
    assert_ne!(of(&b), of(&Block { seed: 1235, ..b.clone() }));
    assert_ne!(of(&b), of(&Block { index: 1, ..b.clone() }));
    assert_eq!(of(&b), of(&b.clone()));
}

/// Particles stay in their region and over its floor, in no wind and in a strong one, and those that fall end.
#[test]
fn what_falls_stays_in_the_region_and_ends_at_the_floor() {
    for ty in FALLING {
        for direction in [[0.0, -1000.0, 0.0], [1000.0, -400.0, 300.0]] {
            let b = with(Block { floor: 200.0, ..block(ty) }, |v| v.direction = direction);
            let mut s = Simulation::new(Arc::new(b));
            let (mut most, mut gone) = (0, false);
            for _ in 0..400 {
                let before = s.count();
                s.step();
                gone |= s.count() < before + 1 && before > 0;
                most = most.max(s.count());
                for p in s.places() {
                    let [x, y, z] = p.pos;
                    assert!(x.abs() <= 800.0 && z.abs() <= 300.0 && y >= 200.0 - 1e-9, "{ty:?}: {:?}", p.pos);
                }
            }
            assert!(gone && most > 10, "{ty:?}: {most}");
        }
    }
}

#[test]
fn the_cap_is_never_passed_and_raising_it_keeps_the_first_ones() {
    let mut met = 0;
    for ty in kinds() {
        let few = Block { max_particles: 25, ..with(of(ty), |v| v.intensity = 10.0) };
        let mut s = Simulation::new(Arc::new(few.clone()));
        for _ in 0..200 {
            s.step();
            assert!(s.count() <= 25, "{ty:?}");
        }
        // Until the cap is met the two are one simulation, and the first births stay who they were after it.
        let many = Block { max_particles: 26, ..few.clone() };
        let (a, b) = (at(&few, 3), at(&many, 3));
        if a.len() == 25 && b.len() == 26 && a.iter().chain(&b).all(|p| p.group == 0) {
            assert_eq!(a[..], b[..25], "{ty:?}");
            met += 1;
        }
    }
    assert!(met >= 14, "{met} types meet the cap by their third frame");
}

#[test]
fn no_intensity_and_no_room_give_no_particles() {
    for ty in kinds() {
        for f in [1, 10, 100] {
            assert!(at(&with(of(ty), |v| v.intensity = 0.0), f).is_empty(), "{ty:?}");
            assert!(at(&Block { max_particles: 0, ..of(ty) }, f).is_empty(), "{ty:?}");
        }
    }
}

/// A rate of less than one a frame bears one every few frames.
#[test]
fn a_part_of_a_birth_is_kept_for_the_next_step() {
    let b = with(block(ParticleType::Snow), |v| v.intensity = 0.25);
    let born: Vec<usize> = (1..=8).map(|f| at(&b, f).len()).collect();
    assert_eq!(born, [0, 0, 0, 1, 1, 1, 1, 2]);
}

/// The block's scale sizes the picture of a frame and changes nothing of the simulation.
#[test]
fn the_scale_changes_the_size_alone() {
    let b = block(ParticleType::Hail);
    let (one, three) = (at(&b, 30), at(&with(b.clone(), |v| v.scale = 300.0), 30));
    assert_eq!(one.len(), three.len());
    for (p, q) in one.iter().zip(&three) {
        assert!((q.size - 3.0 * p.size).abs() < 1e-9 && p.pos == q.pos && p.vel == q.vel);
    }
}

/// Values before the first stated frame are its values, and after the last the last's (the pre-roll uses them).
#[test]
fn the_values_hold_before_the_first_and_after_the_last() {
    let mut b = block(ParticleType::Rain);
    let v = b.at(1);
    b.values = Arc::from([Values { intensity: 1.0, ..v }, Values { intensity: 2.0, ..v }]);
    b.values_from = 10;
    for (f, want) in [(-500, 1.0), (9, 1.0), (10, 1.0), (11, 2.0), (12, 2.0), (5000, 2.0)] {
        assert!((b.at(f).intensity - want).abs() < f64::EPSILON, "{f}");
    }
}

/// Rest and fade: a flake that lands fades over its frames and goes; without fade it stays its rest at its opacity.
#[test]
fn what_lands_fades_and_goes() {
    for fade in [true, false] {
        // One flake, born low.
        let b = Block {
            fade,
            area: [10.0, 8.0, 0.0],
            floor: 0.0,
            max_particles: 1,
            ..with(block(ParticleType::Snow), |v| {
                v.intensity = 1.0;
                (v.speed_min, v.speed_max) = (4.0, 4.0);
            })
        };
        let mut s = Simulation::new(Arc::new(b));
        let mut seen = Vec::new();
        for _ in 0..60 {
            s.step();
            let Some(p) = s.places().into_iter().find(|p| p.number == 0) else { break };
            if p.pos[1].abs() < 1e-9 {
                seen.push(p.alpha);
            }
        }
        if fade {
            assert_eq!(seen.len(), LANDING_FADE as usize, "{seen:?}");
            assert!(seen.windows(2).all(|w| w[1] < w[0]) && seen.iter().all(|a| *a > 0.0), "{seen:?}");
        } else {
            assert!(seen.len() >= 24 && seen.iter().all(|a| (*a - 1.0).abs() < f64::EPSILON), "{seen:?}");
        }
    }
}

#[test]
fn whoever_asked_can_stop_it() {
    let mut s = Simulation::new(Arc::new(block(ParticleType::Rain)));
    let mut asked = 0;
    let got = s.run_to(100, &mut || {
        asked += 1;
        asked > 10
    });
    assert_eq!((got, s.frame(), asked), (Err(Stopped), 10, 11));
}

/// The types' table (06 §3.8): twelve, their variants' names unique, every default inside the type's own bounds.
#[test]
fn the_types_defaults_are_inside_their_bounds() {
    for ty in TYPES {
        let names = variants(ty);
        for (i, name) in names.iter().enumerate() {
            assert!(!names[..i].contains(name), "{ty:?} {name}");
            assert_eq!(Kind::new(ty, Some(name)).unwrap().variant(), Some(*name));
        }
        assert_eq!(Kind::new(ty, None).unwrap().variant(), names.first().copied());
        assert!(Kind::new(ty, Some("nothing")).is_none());
        let d = Kind::new(ty, None).unwrap().defaults();
        assert!(d.max_particles <= cap(ty) && d.max_particles > 0, "{ty:?}");
        assert!(d.values.speed_min <= d.values.speed_max && d.values.speed_min >= 0.0, "{ty:?}");
        assert!(d.area.iter().all(|a| *a > 0.0) && d.floor >= 0.0 && d.lifetime >= -1, "{ty:?}");
    }
}

// ----- the other nine types ---------------------------------------------------------------------------------------------

fn variant(ty: ParticleType, name: &str) -> Block {
    of(Kind::new(ty, Some(name)).unwrap())
}

/// Every particle of every type stays in its block's region, over its floor, in any direction; but a fall's and a throw's
/// height, which has no top.
#[test]
fn every_type_stays_in_its_region() {
    use ParticleType::{Eruption, Explosion, Hail, Rain, Shatter, Snow, Splash};
    for kind in kinds() {
        for direction in [[0.0; 3], [0.0, 1000.0, 0.0], [900.0, -300.0, 300.0]] {
            let b = with(Block { floor: 60.0, ..of(kind) }, |v| v.direction = direction);
            let [w, h, d] = b.area;
            let open = matches!(kind.ty(), Rain | Snow | Hail | Eruption | Splash | Shatter | Explosion)
                || kind.variant() == Some("meteorRain");
            let drifts = matches!(kind.ty(), ParticleType::Fog | ParticleType::Cloud);
            let mut s = Simulation::new(Arc::new(b));
            for f in 0..200 {
                s.step();
                for p in s.places() {
                    let [x, y, z] = p.pos;
                    let (low, top) = (60.0 - 1e-9, if open { f64::INFINITY } else { h });
                    let aside =
                        x.abs() > w / 2.0 + if drifts { f64::min(320.0, w / 2.0) } else { 0.0 } || z.abs() > d / 2.0;
                    // A fire's region is its base: the wind carries it past the sides.
                    assert!(
                        (!aside || kind.ty() == ParticleType::Fire) && y >= low && y <= top,
                        "{kind:?} {direction:?}, frame {f}: {:?}",
                        p.pos
                    );
                    assert!(
                        p.size.is_finite() && p.size > 0.0 && (0.0..=1.0).contains(&p.alpha) && p.rotation.is_finite()
                    );
                }
            }
        }
    }
}

/// The bounciness changes the particles of the types that say they bounce, and of no other.
#[test]
fn a_type_bounces_where_its_bounciness_counts() {
    for kind in kinds() {
        let run = |bounciness: f64| {
            let mut s = Simulation::new(Arc::new(with(of(kind), |v| v.bounciness = bounciness)));
            (0..200)
                .map(|_| {
                    s.step();
                    bytes(&s.places())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(run(0.0) != run(90.0), kind.bounces(), "{kind:?}");
    }
}

/// A region without width, height or depth has every birth on its plane, whatever shape the type's births have (06 §3.7).
#[test]
fn an_axis_without_size_has_no_birth_beside_it() {
    for kind in kinds() {
        // How far off the plane a particle is seen that nothing throws, and until which frame.
        let (last, most) = match (kind.ty(), kind.variant()) {
            // Its pieces stand where the picture has them.
            (ParticleType::Shatter, _) => continue,
            // These swing, in their first frame already.
            (ParticleType::Snow, _) | (_, Some("bubbles" | "flame")) => (1, 1.2),
            // A rocket climbs within a narrow cone from the plane.
            (_, Some("fireworks")) => (1, 6.0),
            _ => (60, 0.0),
        };
        // Without height it is the floor's plane, off which a frame's own force takes a particle.
        for (axis, last, most) in [(0, last, most), (2, last, most), (1, 1, 2.0)] {
            let mut b = with(of(kind), |v| *v = Values { intensity: 50.0, speed_min: 0.0, speed_max: 0.0, ..*v });
            b = with(b, |v| v.direction = [0.0; 3]);
            b.area[axis] = 0.0;
            b.floor = 0.0;
            for p in (1..=last).flat_map(|f| at(&b, f)) {
                let way = (kind.ty(), kind.variant(), axis);
                assert!(p.pos[axis].abs() <= most, "{way:?}: {:?}", p.pos);
            }
        }
    }
}

/// The middle of a drifting sprite goes past the sides by 320 units or half the region's width, whichever is less (G-57
/// item 2): all of that width is used and nothing beyond it.
#[test]
fn a_drifting_sprite_stays_by_its_region() {
    for ty in [ParticleType::Fog, ParticleType::Cloud] {
        for (w, over) in [(1700.0, 320.0), (640.0, 320.0), (100.0, 50.0), (10.0, 5.0)] {
            let mut b = with(block(ty), |v| (v.speed_min, v.speed_max) = (1.0, 3.0));
            (b.area[0], b.max_particles) = (w, 50);
            let mut s = Simulation::new(Arc::new(b));
            let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
            for _ in 0..400 {
                s.step();
                for p in s.places() {
                    (least, most) = (least.min(p.pos[0]), most.max(p.pos[0]));
                }
            }
            let side = w / 2.0 + over;
            assert!(least >= -side && most <= side, "{ty:?} {w}: {least} to {most}");
            assert!(most - least >= 1.9 * side, "{ty:?} {w}: {least} to {most}");
        }
    }
}

/// The sprites of fog and cloud start even over the room (G-55 item 1): with 2^k of them or more there is one in each of
/// 2^k parts of every axis. Those of one speed stay so round the room when they wrap.
#[test]
fn drifting_sprites_start_even_over_the_room() {
    for ty in [ParticleType::Fog, ParticleType::Cloud] {
        for (seed, count) in (1..=20).flat_map(|s| [(s, 1_u32), (s, 4), (s, 7), (s, 30), (s, 50)]) {
            let b = Block {
                seed,
                max_particles: count,
                ..with(block(ty), |v| (v.intensity, v.speed_min, v.speed_max) = (3.0, 4.0, 4.0))
            };
            let parts = 1 << count.ilog2();
            let (low, size) = ([-1170.0, b.floor, -200.0], [2340.0, b.area[1] - b.floor, 400.0]);
            let first = at(&b, 1);
            assert_eq!(first.len(), count as usize);
            for i in 0..3 {
                let mut met: Vec<u32> = first
                    .iter()
                    .map(|p| ((p.pos[i] - p.vel[i] - low[i]).rem_euclid(size[i]) / size[i] * f64::from(parts)) as u32)
                    .collect();
                met.sort_unstable();
                met.dedup();
                assert_eq!(met, (0..parts).collect::<Vec<_>>(), "{ty:?}, seed {seed}, {count}, axis {i}");
            }
            for f in [1, 150, 700] {
                let mut x: Vec<f64> = at(&b, f).iter().map(|p| p.pos[0]).collect();
                x.sort_by(f64::total_cmp);
                let round = x[0] + 2340.0 - x[x.len() - 1];
                let widest = x.windows(2).map(|p| p[1] - p[0]).fold(round, f64::max);
                assert!(widest <= 2.0 * 2340.0 / f64::from(parts) + 1e-6, "{ty:?}, seed {seed}, frame {f}: {widest}");
            }
        }
    }
}

/// Fog and cloud fill the region at the first frame and keep their number, at a rate of 0 nothing comes, and one that
/// rises later fills it from then on (G-31 condition 3).
#[test]
fn fog_and_cloud_fill_the_region_at_once_and_keep_their_number() {
    for ty in [ParticleType::Fog, ParticleType::Cloud] {
        let b = block(ty);
        let first = at(&b, 1);
        assert_eq!(first.len(), b.max_particles as usize, "{ty:?}");
        assert!(first.iter().any(|p| p.pos[0] < -300.0) && first.iter().any(|p| p.pos[0] > 300.0), "{ty:?}");
        let later = at(&b, 2000);
        let numbers = |p: &[Place]| p.iter().map(|p| p.number).collect::<Vec<_>>();
        assert_eq!(numbers(&later), numbers(&first), "{ty:?}: the same ones drift and wrap");
        assert!(later.iter().zip(&first).any(|(a, b)| a.pos[0] < b.pos[0]), "{ty:?}: some have wrapped");

        let little = Block { max_particles: 50, ..with(b.clone(), |v| v.intensity = 0.5) };
        assert_eq!([1, 2, 3, 5].map(|f| at(&little, f).len()), [12, 12, 13, 14], "{ty:?}");
        let v = b.at(1);
        let rising = Block {
            values: Arc::from([
                Values { intensity: 0.0, ..v },
                Values { intensity: 0.0, ..v },
                Values { intensity: 2.0, ..v },
            ]),
            ..b
        };
        assert_eq!([1, 2, 3, 4].map(|f| at(&rising, f).len()), [0, 0, 2, 4], "{ty:?}");
    }
    // A cloud keeps its height, whatever the direction.
    let up = with(block(ParticleType::Cloud), |v| v.direction = [500.0, 800.0, 0.0]);
    assert!(at(&up, 1).iter().zip(at(&up, 90)).all(|(a, b)| a.pos[1].to_bits() == b.pos[1].to_bits()));
}

/// An eruption rises from a small place in the middle of the floor, turns under gravity and is thrown back by the floor.
#[test]
fn an_eruption_rises_from_the_floor_and_comes_back() {
    let b = block(ParticleType::Eruption);
    for p in at(&b, 1) {
        assert!(p.pos[0].abs() < 80.0 && (170.0..215.0).contains(&p.pos[1]) && p.vel[1] > 0.0, "{p:?}");
    }
    let mut s = Simulation::new(Arc::new(b));
    let (mut highest, mut bounced) = (0.0_f64, false);
    let mut falling = std::collections::BTreeSet::new();
    for _ in 0..96 {
        s.step();
        for p in s.places() {
            highest = highest.max(p.pos[1]);
            if p.vel[1] < 0.0 {
                falling.insert(p.number);
            } else if p.vel[1] > 0.0 && falling.contains(&p.number) {
                bounced = true;
            }
        }
    }
    assert!((500.0..900.0).contains(&highest) && bounced, "{highest} {bounced}");
}

/// A shatter bears its pieces at its first frame alone, each as itself, in its place; they fly from the middle and fall.
#[test]
fn a_shatter_breaks_once_into_its_pieces() {
    let b = block(ParticleType::Shatter);
    let first = at(&b, 1);
    assert_eq!(first.iter().map(|p| p.variant).collect::<Vec<_>>(), (0..12).collect::<Vec<_>>());
    for (p, from) in first.iter().zip(b.pieces.iter()) {
        assert!(length(sub(p.pos, *from)) <= b.at(1).speed_max + 1.0, "{p:?}");
        assert!(p.vel[0] * from[0] > 0.0, "away from the middle: {p:?}");
    }
    let mut s = Simulation::new(Arc::new(b.clone()));
    let counts: Vec<usize> = (0..400).map(|_| (s.step(), s.count()).1).collect();
    assert!(counts.windows(2).all(|w| w[1] <= w[0]) && counts[399] == 0, "{counts:?}");
    let few = at(&Block { max_particles: 5, ..b.clone() }, 1);
    assert_eq!(few.len(), 5);
    assert_eq!(few, first[..5], "the nearest to the impact point come first");
    // Later values do nothing: whether it breaks is the first frame's.
    let v = b.at(1);
    let late = Block { values: Arc::from([Values { intensity: 0.0, ..v }, v]), ..b };
    assert!(at(&late, 30).is_empty());
}

#[test]
fn bubbles_rise_to_their_own_speed_and_glitter_falls_and_twinkles() {
    let bubbles = variant(ParticleType::Magic, "bubbles");
    let low = at(&bubbles, 1);
    assert!(low.iter().all(|p| (100.0..110.0).contains(&p.pos[1]) && p.vel[1] > 0.0));
    for p in at(&bubbles, 60).iter().filter(|p| p.age > 40) {
        assert!((4.9..=10.1).contains(&p.vel[1]), "{p:?}");
    }
    let glitter = Block { fade: false, ..variant(ParticleType::Magic, "glitter") };
    let mut s = Simulation::new(Arc::new(glitter));
    let mut seen = Vec::new();
    for _ in 0..30 {
        s.step();
        if let Some(p) = s.places().iter().find(|p| p.number == 0) {
            assert!(p.vel[1] < 0.0);
            seen.push(p.alpha);
        }
    }
    let (least, most) = seen.iter().fold((1.0_f64, 0.0_f64), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!((0.25..0.4).contains(&least) && most > 0.9, "{seen:?}");
}

/// Stars radiate from the middle in all directions, or around the block's one; they spin or not; they circle on the region's
/// ellipse at their own speed.
#[test]
fn stars_radiate_spin_and_circle() {
    let stars = variant(ParticleType::Magic, "radiatingStars");
    let middle = stars.middle();
    let all = at(&stars, 40);
    assert!(all.iter().all(|p| p.rotation == 0.0 && crate::domain::dot(sub(p.pos, middle), p.vel) > 0.0));
    for (axis, sign) in [(0, -1.0), (0, 1.0), (1, -1.0), (1, 1.0)] {
        assert!(all.iter().any(|p| p.vel[axis] * sign > 2.0), "some fly to {axis} {sign}");
    }
    for p in at(&with(stars, |v| v.direction = [1000.0, 0.0, 0.0]), 40) {
        assert!(p.vel[0] >= length(p.vel) * 0.866 - 1e-9, "within 30 degrees of the direction: {p:?}");
    }
    assert!(at(&variant(ParticleType::Magic, "spinningStars"), 40).iter().any(|p| p.rotation.abs() > 90.0));

    let b = Block { lifetime: -1, ..variant(ParticleType::Magic, "circlingStars") };
    let (middle, [w, _, d]) = (b.middle(), b.area);
    let place = |p: &Place| {
        let [x, y, z] = sub(p.pos, middle);
        // Its two parts on the half axes, the second of which leans up by half.
        let v = [0.0, d * 0.45 * 0.5, d * 0.45];
        let part = (y * v[1] + z * v[2]) / (v[1] * v[1] + v[2] * v[2]);
        ((x / (w * 0.45)).powi(2) + part * part).sqrt()
    };
    let mut s = Simulation::new(Arc::new(b));
    let mut starts = std::collections::BTreeMap::new();
    let mut seen = [false; 4];
    for _ in 0..400 {
        s.step();
        for p in s.places().iter().filter(|p| p.number < 3) {
            let start = *starts.entry(p.number).or_insert_with(|| place(p));
            assert!((place(p) - start).abs() < 1e-6 && (0.6..1.1).contains(&start), "{start} {}", place(p));
            seen[usize::from(p.pos[0] > 0.0) * 2 + usize::from(p.pos[2] > 0.0)] = true;
        }
    }
    assert_eq!(seen, [true; 4], "all the way around");
}

/// A blast slows and grows its smoke while its debris falls; a spark stands on the path and the path jumps.
#[test]
fn a_blast_slows_and_sparks_stand_on_one_path() {
    let b = variant(ParticleType::Explosion, "blast");
    let (early, late) = (at(&b, 2), at(&b, 20));
    let of = |g: u32, n: u64, p: &[Place]| p.iter().find(|p| p.group == g && p.number == n).cloned();
    let mut both = 0;
    for n in 0..40 {
        let (Some(a), Some(z)) = (of(0, n, &early), of(0, n, &late)) else { continue };
        assert!(length(z.vel) < length(a.vel) * 0.2 && z.size > a.size * 1.8, "{a:?} {z:?}");
        both += 1;
    }
    assert!(both > 20 && early.iter().filter(|p| p.group == 1).count() > 50);

    let sparks = variant(ParticleType::Explosion, "electricSparks");
    // Between two jumps the sparks of a frame stand on one broken line: sorted along it, their steps add up to its length.
    let line = |f: i32| {
        let mut p: Vec<V3> = at(&sparks, f).iter().map(|p| p.pos).collect();
        p.sort_by(|a, b| a[0].total_cmp(&b[0]));
        p
    };
    let (a, b) = (line(20), line(21));
    assert!(a.len() > 40 && a.first().unwrap()[0] < -300.0 && a.last().unwrap()[0] > 300.0, "{}", a.len());
    let height = |line: &[V3], x: f64| {
        let i = line.partition_point(|p| p[0] < x).clamp(1, line.len() - 1);
        let (p, q) = (line[i - 1], line[i]);
        p[1] + (q[1] - p[1]) * (x - p[0]) / (q[0] - p[0]).max(1e-9)
    };
    let apart = |a: &[V3], b: &[V3]| {
        (-5..=5).map(|i| (height(a, 50.0 * f64::from(i)) - height(b, 50.0 * f64::from(i))).abs()).sum::<f64>() / 11.0
    };
    let jump = (16..=24).map(|f| apart(&line(f), &line(f + 1))).fold(0.0_f64, f64::max);
    let still = (16..=24).map(|f| apart(&line(f), &line(f + 1))).fold(f64::MAX, f64::min);
    assert!(jump > 40.0 && still < 25.0, "jump {jump}, still {still}; {} {}", a.len(), b.len());
}

/// A rocket climbs, bursts where it stops into its sixty stars of its own colour, and is gone; with a small cap the stars
/// take the room it leaves.
#[test]
fn a_rocket_bursts_into_its_stars() {
    let b = Block { max_particles: 2000, ..variant(ParticleType::Explosion, "fireworks") };
    let mut s = Simulation::new(Arc::new(b.clone()));
    let mut rockets: Vec<Place> = Vec::new();
    let mut burst = None;
    for f in 1..200 {
        s.step();
        let now = s.places();
        let stars: Vec<&Place> = now.iter().filter(|p| p.group == 1).collect();
        if !stars.is_empty() {
            let gone: Vec<&Place> =
                rockets.iter().filter(|r| !now.iter().any(|p| p.group == 0 && p.number == r.number)).collect();
            assert_eq!((stars.len(), gone.len()), (60, 1), "frame {f}");
            let at = gone[0];
            assert!(
                at.pos[1] > 400.0 && stars.iter().all(|s| s.variant == at.variant && length(sub(s.pos, at.pos)) < 20.0)
            );
            burst = Some(f);
            break;
        }
        rockets = now;
    }
    assert!(burst.is_some());
    let mut few = Simulation::new(Arc::new(Block { max_particles: 8, ..b }));
    let mut stars = 0;
    for _ in 0..200 {
        few.step();
        assert!(few.count() <= 8);
        stars = stars.max(few.places().iter().filter(|p| p.group == 1).count());
    }
    assert!((1..=8).contains(&stars), "{stars}");
}

/// A splash goes up and out along its way and ends at the floor; a flame rises and shrinks, smoke rises, grows and takes the
/// wind; a meteor falls aslant and leaves a trail that is soon gone.
#[test]
fn splash_fire_and_meteors_do_what_their_names_say() {
    let splash = at(&block(ParticleType::Splash), 12);
    assert!(splash.iter().any(|p| p.vel[0] < -3.0) && splash.iter().any(|p| p.vel[0] > 3.0));
    for p in splash.iter().filter(|p| length(p.vel) > 0.0) {
        assert!((p.rotation - heading(p.vel).unwrap()).abs() < 1e-9, "{p:?}");
    }

    let flame = Block { fade: false, ..variant(ParticleType::Fire, "flame") };
    let (a, z) = (at(&flame, 2), at(&flame, 14));
    for p in &a {
        let Some(q) = z.iter().find(|q| q.number == p.number) else { continue };
        assert!(q.pos[1] > p.pos[1] + 50.0 && q.size < p.size * 0.75);
    }
    let smoke = with(variant(ParticleType::Fire, "smoke"), |v| v.direction = [1000.0, 200.0, 0.0]);
    let (a, z) = (at(&smoke, 6), at(&smoke, 40));
    let (p, q) = (&a[0], z.iter().find(|q| q.number == a[0].number).unwrap());
    assert!(q.pos[1] > p.pos[1] + 60.0 && q.size > p.size * 1.7 && q.vel[0] > p.vel[0] + 1.0, "{p:?} {q:?}");

    let meteors = at(&variant(ParticleType::Celestial, "meteorRain"), 60);
    let (heads, trail): (Vec<&Place>, Vec<&Place>) = meteors.iter().partition(|p| p.group == 0);
    assert!(heads.len() > 5 && trail.len() > heads.len() * 8, "{} {}", heads.len(), trail.len());
    assert!(heads.iter().all(|p| p.vel[0] > 0.0 && p.vel[1] < 0.0) && trail.iter().all(|p| p.age <= 14));
}

/// What the sprites are decides how they fly where the type leaves it open (G-55 items 7, 8, 11 and 12; SI-280).
#[test]
fn sprites_fly_as_what_they_are() {
    let flying = |ty, flight| Block { kind: Kind::new(ty, None).unwrap().flying(flight), ..block(ty) };
    let along = |p: &Place| (p.rotation - heading(p.vel).unwrap()).abs() < 1e-9;
    // Rain falls head first; a leaf in it turns by chance and spins.
    assert!(at(&flying(ParticleType::Rain, Flight::Type), 20).iter().all(along));
    let leaves = flying(ParticleType::Rain, Flight::Tumbling);
    let (a, z) = (at(&leaves, 20), at(&leaves, 21));
    let turns: Vec<f64> = a.iter().map(|p| p.rotation.rem_euclid(360.0)).collect();
    assert!((0..4).all(|q| turns.iter().any(|t| (t / 90.0) as i32 == q)), "{turns:?}");
    assert!(
        a.iter().all(|p| z
            .iter()
            .find(|q| q.number == p.number)
            .is_none_or(|q| q.rotation.to_bits() != p.rotation.to_bits()))
    );
    // Sparks thrown up and snow driven by the wind point along their way; the same sets' types do not turn others so.
    for ty in [ParticleType::Eruption, ParticleType::Snow] {
        let moving = |b: &Block| at(b, 20).into_iter().filter(|p| length(p.vel) > 0.0).collect::<Vec<_>>();
        assert!(moving(&flying(ty, Flight::Along)).iter().all(along), "{ty:?}");
        assert!(!moving(&flying(ty, Flight::Type)).iter().all(along), "{ty:?}");
    }
    // Lava falls back; smoke from the same vent slows, rises on and grows.
    let one = |flight, f| {
        let b = with(flying(ParticleType::Eruption, flight), |v| (v.speed_min, v.speed_max) = (12.0, 12.0));
        at(&b, f).into_iter().find(|p| p.number == 0).unwrap()
    };
    assert!(one(Flight::Type, 30).vel[1] <= 0.0);
    let (a, b, c) = (one(Flight::Rising, 5), one(Flight::Rising, 30), one(Flight::Rising, 60));
    assert!(a.vel[1] > b.vel[1] && b.vel[1] > c.vel[1] && c.vel[1] > 8.0, "{a:?} {b:?} {c:?}");
    assert!(c.pos[1] > b.pos[1] + 200.0 && c.size > b.size * 1.5 && b.size > a.size * 1.4, "{a:?} {b:?} {c:?}");
}

/// A leaf on the floor lies there for a second or two before it fades (G-55 item 10); a hailstone fades at once.
#[test]
fn a_tumbling_sprite_lies_before_it_fades() {
    for (flight, lies) in [(Flight::Type, 0), (Flight::Tumbling, LYING)] {
        for fade in [true, false] {
            let kind = Kind::new(ParticleType::Hail, None).unwrap().flying(flight);
            let b = Block { fade, max_particles: 1, ..with(of(kind), |v| v.bounciness = 0.0) };
            let mut s = Simulation::new(Arc::new(b));
            let mut seen = Vec::new();
            for _ in 0..200 {
                s.step();
                seen.extend(s.places().into_iter().filter(|p| p.number == 0 && length(p.vel) == 0.0).map(|p| p.alpha));
            }
            let whole = seen.iter().filter(|a| **a >= 1.0).count();
            let (lying, after) = if fade { (lies, LANDING_FADE) } else { (lies + 24, 0) };
            assert_eq!((whole, seen.len()), (lying as usize, (lying + after) as usize), "{flight:?} {fade}: {seen:?}");
        }
    }
}

/// The flames from the sides of a fire are lower and smaller than those from its middle (G-55 item 13).
#[test]
fn a_fire_is_lower_at_its_sides() {
    for width in [120.0, 420.0, 1300.0] {
        let mut b = with(variant(ParticleType::Fire, "flame"), |v| (v.intensity, v.direction) = (20.0, [0.0; 3]));
        (b.area[0], b.max_particles) = (width, 3000);
        // Each flame's place at birth, its size then and the highest it came.
        let mut seen: std::collections::BTreeMap<u64, (f64, f64, f64)> = std::collections::BTreeMap::new();
        let mut s = Simulation::new(Arc::new(b.clone()));
        for _ in 0..90 {
            s.step();
            for p in s.places() {
                let of = seen.entry(p.number).or_insert((p.pos[0].abs(), p.size, 0.0));
                of.2 = of.2.max(p.pos[1] - b.floor);
            }
        }
        let rim = f64::min(width / 2.0, 210.0);
        let of = |here: &dyn Fn(f64) -> bool| {
            let here: Vec<_> = seen.values().filter(|v| here(v.0)).collect();
            let n = here.len() as f64;
            (here.iter().map(|v| v.1).sum::<f64>() / n, here.iter().map(|v| v.2).fold(0.0, f64::max))
        };
        let (large, high) = of(&|x| x <= width / 2.0 - rim * 0.8);
        let (small, low) = of(&|x| x >= width / 2.0 - rim * 0.2);
        assert!(low < high * 0.7 && small < large * 0.7, "{width}: {low} of {high}, {small} of {large}");
    }
}

/// A particle born with an age does not outlive its block's lifetime, and no frame sees a whole birth go at once.
#[test]
fn those_of_a_frame_do_not_all_end_together() {
    let b = with(Block { lifetime: 40, ..variant(ParticleType::Fire, "flame") }, |v| v.intensity = 40.0);
    let v = b.at(1);
    let b = Block { values: Arc::from([v, Values { intensity: 0.0, ..v }]), ..b };
    let left: Vec<usize> = (1..=45).map(|f| at(&b, f).len()).collect();
    assert_eq!((left[0], left[40]), (40, 0), "{left:?}");
    assert!(left.windows(2).map(|w| w[0] - w[1]).max().unwrap() <= 12, "{left:?}");
}

/// The cells are convex, are in the box, cover it once, and are the block's own; their number has a bound.
#[test]
fn a_picture_breaks_into_cells_that_cover_it() {
    let (min, max) = ([-400.0, -300.0], [400.0, 300.0]);
    for count in [1, 2, 40, MOST_CELLS, MOST_CELLS + 1] {
        let made = cells(min, max, [0.0; 2], count, 7, 0);
        assert_eq!(made.len(), count.min(MOST_CELLS) as usize);
        let mut all = 0.0;
        for cell in &made {
            let ([x, y], twice) = centre(cell);
            assert!(twice > 0.0 && x > min[0] && x < max[0] && y > min[1] && y < max[1]);
            let n = cell.len();
            for i in 0..n {
                let (a, b, c) = (cell[i], cell[(i + 1) % n], cell[(i + 2) % n]);
                assert!((b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) > -1e-6, "{cell:?}");
            }
            all += twice / 2.0;
        }
        assert!((all - 480_000.0).abs() < 1e-3, "{count}: {all}");
    }
    assert!(cells(min, max, [0.0; 2], 0, 7, 0).is_empty() && cells(min, [400.0, -300.0], [0.0; 2], 5, 7, 0).is_empty());
    assert_ne!(cells(min, max, [0.0; 2], 9, 7, 0), cells(min, max, [0.0; 2], 9, 8, 0));
    assert_ne!(cells(min, max, [0.0; 2], 9, 7, 0), cells(min, max, [0.0; 2], 9, 7, 1));
    // Smaller where it was struck.
    let at = cells(min, max, [300.0, 200.0], 200, 7, 0);
    let near = |p: [f64; 2]| {
        at.iter()
            .filter(|c| {
                let q = centre(c).0;
                (q[0] - p[0]).abs() < 100.0 && (q[1] - p[1]).abs() < 100.0
            })
            .count()
    };
    assert!(near([300.0, 200.0]) > 2 * near([-300.0, -200.0]));
}
