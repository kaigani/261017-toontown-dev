//! Whole things from a part of one a step (06 §4: "fractional rates accumulate"; ruling G-57 item 1).

/// How far under a whole number a sum may end and be it: a rate in thousandths is no binary fraction.
const GRACE: f64 = 1e-9;

/// The sum of a rate over the steps, and how many whole things it makes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Due {
    sum: f64,
    /// What the sum's last digit could not hold of the terms.
    rest: f64,
}

impl Due {
    /// Adds a step's rate, which is not below 0, and answers how many are due since the first step.
    pub fn after(&mut self, rate: f64) -> u64 {
        let sum = self.sum + rate;
        // The part of the smaller term that the sum dropped.
        self.rest += if self.sum >= rate { (self.sum - sum) + rate } else { (rate - sum) + self.sum };
        self.sum = sum;
        let whole = sum as u64;
        let left = (sum - whole as f64) + self.rest + GRACE;
        if left >= 1.0 {
            whole + 1
        } else if left < 0.0 {
            whole.saturating_sub(1)
        } else {
            whole
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every rate the intensity takes in thousandths, 0 to 999, over 10,000 steps: exactly the whole part of rate times
    /// steps after each.
    #[test]
    fn a_constant_rate_makes_the_whole_part_of_rate_times_steps() {
        const RATES: u64 = 999_000;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
        std::thread::scope(|s| {
            for t in 0..threads {
                s.spawn(move || {
                    for k in (t..=RATES).step_by(threads as usize) {
                        let (rate, mut due, mut thousandths) = (k as f64 / 1000.0, Due::default(), 0);
                        for n in 1..=10_000_u64 {
                            thousandths += k;
                            let got = due.after(rate);
                            assert!(
                                got * 1000 <= thousandths && thousandths < got * 1000 + 1000,
                                "{rate} x {n}: {got}"
                            );
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn a_rate_that_changes_is_summed() {
        let mut due = Due::default();
        let got: Vec<u64> = [0.5, 0.0, 0.25, 0.25, 1e6, 0.1, 0.9, 3.0].map(|r| due.after(r)).into();
        assert_eq!(got, [0, 0, 0, 1, 1_000_001, 1_000_001, 1_000_002, 1_000_005]);
    }
}
