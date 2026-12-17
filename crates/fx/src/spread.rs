//! Places that are even over a box (G-55 item 1), for the few large sprites of fog and cloud: places by chance leave a
//! third of the picture empty and crowd another. The sequence is even at every length, so a block that may hold more
//! sprites has the same first ones.

use crate::rng::{BLOCK_STREAM, Rng};

/// Halvings of the box on an axis; within the last part a place is by chance.
const DEPTH: u32 = 16;

/// The binary digits, the first the most significant, of a number of the sequence of one axis: of every 2^k numbers in
/// a row one lies in each of 2^k equal parts, and of the first two axes together in each of 2^k equal rectangles.
const fn digits(number: u32, axis: usize) -> u32 {
    // The directions of three primitive polynomials: 1, x + 1 and x^2 + x + 1.
    let mut out = 0;
    let (mut a, mut b): (u32, u32) = (1 << 31, if axis == 0 { 1 << 30 } else { 3 << 30 });
    let mut left = number;
    while left != 0 {
        if left & 1 == 1 {
            out ^= a;
        }
        let next = match axis {
            0 => b >> 1,
            1 => b ^ (b >> 1),
            _ => b ^ a ^ (a >> 2),
        };
        (a, b) = (b, next);
        left >>= 1;
    }
    out
}

/// The place of birth `number` of a block: three parts of 1. The two halves of the box, and of each half, and so on,
/// change places by the block's seed, so every seed has an order and a picture of its own.
pub(crate) fn spread(seed: u32, block: u32, number: u64, rng: &mut Rng) -> [f64; 3] {
    let number = u32::try_from(number % (1 << DEPTH)).unwrap_or(0);
    let mut out = [0.0; 3];
    for (axis, place) in out.iter_mut().enumerate() {
        let digits = digits(number, axis) >> (32 - DEPTH);
        let mut part = 0_u32;
        for level in 0..DEPTH {
            // The part so far with a 1 before it names this halving among all of the axis's.
            let of = (1_u64 << level) | u64::from(part);
            let swap = Rng::birth(seed, block, BLOCK_STREAM, ((axis as u64) << 32) | of).next_u64() >> 63;
            let digit = (digits >> (DEPTH - 1 - level)) & 1;
            part = (part << 1) | (digit ^ u32::from(swap == 1));
        }
        *place = (f64::from(part) + rng.unit()) / f64::from(1_u32 << DEPTH);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(seed: u32, from: u64, count: u64) -> Vec<[f64; 3]> {
        (from..from + count).map(|n| spread(seed, 3, n, &mut Rng::birth(seed, 3, 0, n))).collect()
    }

    /// One place in each of 2^k parts of every axis, and in each of 2^k rectangles of the first two.
    #[test]
    fn every_part_has_a_place() {
        for seed in 1..=20 {
            for k in 0..=6_u32 {
                let at = places(seed, 3 << k, 1 << k);
                for wide in 0..=k {
                    let part = |v: f64, parts: u32| (v * f64::from(1_u32 << parts)) as u32;
                    let mut met: Vec<(u32, u32)> =
                        at.iter().map(|p| (part(p[0], wide), part(p[1], k - wide))).collect();
                    met.sort_unstable();
                    met.dedup();
                    assert_eq!(met.len(), 1 << k, "seed {seed}, {k}, {wide}");
                }
                let mut deep: Vec<u32> = at.iter().map(|p| (p[2] * f64::from(1_u32 << k)) as u32).collect();
                deep.sort_unstable();
                assert_eq!(deep, (0..1 << k).collect::<Vec<_>>(), "seed {seed}, {k}");
            }
        }
    }

    /// The order is the seed's, the axes have nothing to do with each other, and nothing is outside.
    #[test]
    fn a_seed_has_an_order_of_its_own() {
        let order = |seed, axis: usize| places(seed, 0, 16).iter().map(|p| (p[axis] * 16.0) as u32).collect::<Vec<_>>();
        let mut met = std::collections::BTreeSet::new();
        for seed in 1..=50 {
            for axis in 0..3 {
                met.insert(order(seed, axis));
            }
        }
        assert!(met.len() >= 148, "{}", met.len());
        assert!(places(9, 0, 5000).iter().flatten().all(|v| (0.0..1.0).contains(v)));
    }
}
