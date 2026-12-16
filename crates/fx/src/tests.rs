//! The engine's unit tests (design note M7-design-particles §3, §11): the generator against numbers worked out apart
//! from this code, the domains and actions against numbers worked out by hand, and the falling types' own rules.

use std::sync::Arc;

use tt_model::entities::effect::ParticleType;

use crate::actions::{Action, Particle, heading};
use crate::domain::{Domain, V3, length, sub};
use crate::engine::{Block, LANDING_FADE, Place, Simulation, Stopped, Values};
use crate::rng::{BLOCK_STREAM, Rng};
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

fn block(ty: ParticleType) -> Block {
    let kind = Kind::new(ty, None).unwrap();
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
        words.extend(p.pos.iter().chain(&p.vel).chain(&p.tint).chain(&reals).map(|v| v.to_bits()));
    }
    hash(&words)
}

/// Frame N is the same bytes whether it is asked for first, after a later one, in a run, or from a kept state.
#[test]
fn a_frame_is_the_same_however_it_is_reached() {
    for ty in FALLING {
        let b = block(ty);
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

/// The pictures of the three types by default, at three frames, on every system and in both builds.
#[test]
fn the_default_particles_are_the_recorded_ones() {
    let got: Vec<(ParticleType, [u64; 3])> =
        FALLING.iter().map(|ty| (*ty, [1, 48, 240].map(|f| bytes(&at(&block(*ty), f))))).collect();
    assert_eq!(got, RECORDED, "{got:#X?}");
}

const RECORDED: [(ParticleType, [u64; 3]); 3] = [
    (ParticleType::Rain, [0xDD1F_2505_2B2D_DD3D, 0x9088_40D4_2915_5D51, 0x1330_0141_9443_80DD]),
    (ParticleType::Snow, [0x0382_317C_55F2_8E0F, 0xDD25_63C1_FFCE_864D, 0xD017_6E2F_6564_58BF]),
    (ParticleType::Hail, [0x5A10_C099_3E10_CE04, 0x9262_36F8_0744_05CB, 0x41CB_9344_6CE9_FD44]),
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
    for ty in FALLING {
        let few = Block { max_particles: 25, ..with(block(ty), |v| v.intensity = 10.0) };
        let mut s = Simulation::new(Arc::new(few.clone()));
        for _ in 0..200 {
            s.step();
            assert!(s.count() <= 25, "{ty:?}");
        }
        // Until the cap is met the two are one simulation, and the first births stay who they were after it.
        let many = Block { max_particles: 26, ..few.clone() };
        let (a, b) = (at(&few, 3), at(&many, 3));
        assert_eq!(a.len(), 25);
        assert_eq!(a[..], b[..25], "{ty:?}");
    }
}

#[test]
fn no_intensity_and_no_room_give_no_particles() {
    for ty in FALLING {
        assert!(at(&with(block(ty), |v| v.intensity = 0.0), 100).is_empty(), "{ty:?}");
        assert!(at(&Block { max_particles: 0, ..block(ty) }, 100).is_empty(), "{ty:?}");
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
