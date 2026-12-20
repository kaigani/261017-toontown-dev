//! What an agent reads instead of listening (07 §15.1, §15.3; design note 2 §5): sample statistics with dB values
//! floored at −120 (JSON has no −∞), and silence and speech ranges over 10 ms windows. Deterministic for the same
//! samples (07 line 871).

use std::ops::Range;

use crate::num;

/// The floor of every dB value.
pub const DB_FLOOR: f64 = -120.0;
/// The silence window (10 ms).
pub const WINDOW_SECONDS: f64 = 0.01;

/// Running statistics of samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    /// Smallest sample (0 when empty).
    pub min: f32,
    /// Largest sample (0 when empty).
    pub max: f32,
    /// Sum of squares.
    pub sum_sq: f64,
    /// Samples counted.
    pub n: u64,
}

impl Default for Stats {
    fn default() -> Self {
        Self { min: 0.0, max: 0.0, sum_sq: 0.0, n: 0 }
    }
}

impl Stats {
    /// Adds one sample.
    pub fn add(&mut self, s: f32) {
        if self.n == 0 {
            self.min = s;
            self.max = s;
        } else {
            self.min = self.min.min(s);
            self.max = self.max.max(s);
        }
        self.sum_sq += f64::from(s) * f64::from(s);
        self.n += 1;
    }

    /// Root mean square (0 when empty).
    #[must_use]
    pub fn rms(&self) -> f64 {
        if self.n == 0 { 0.0 } else { num::sqrt(self.sum_sq / self.n as f64) }
    }

    /// The largest magnitude.
    #[must_use]
    pub fn peak(&self) -> f64 {
        f64::from(self.min.abs().max(self.max.abs()))
    }

    /// `20·log10(peak)`, floored.
    #[must_use]
    pub fn peak_db(&self) -> f64 {
        to_db(self.peak())
    }

    /// `20·log10(rms)`, floored.
    #[must_use]
    pub fn rms_db(&self) -> f64 {
        to_db(self.rms())
    }
}

/// dB of an amplitude, floored at [`DB_FLOOR`].
#[must_use]
pub fn to_db(a: f64) -> f64 {
    num::db(a).map_or(DB_FLOOR, |d| d.max(DB_FLOOR))
}

/// Runs of windows whose level is under `threshold_db` for at least `min_windows` windows.
#[must_use]
pub fn silences(levels_db: &[f64], threshold_db: f64, min_windows: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, l) in levels_db.iter().enumerate() {
        match (start, *l < threshold_db) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                if i - s >= min_windows.max(1) {
                    out.push(s..i);
                }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start
        && levels_db.len() - s >= min_windows.max(1)
    {
        out.push(s..levels_db.len());
    }
    out
}

/// The rest of `0..total`: the speech between silences.
#[must_use]
pub fn speech(total: usize, silences: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    for s in silences {
        if s.start > at {
            out.push(at..s.start);
        }
        at = s.end;
    }
    if total > at {
        out.push(at..total);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics_and_db_values() {
        let mut s = Stats::default();
        for x in [0.5_f32, -0.5, 0.5, -0.5] {
            s.add(x);
        }
        assert_eq!((s.min, s.max, s.rms()), (-0.5, 0.5, 0.5));
        assert!((s.peak_db() + 6.020_599_913_279_624).abs() < 1e-9);
        assert_eq!(Stats::default().rms_db(), DB_FLOOR);
    }

    #[test]
    fn short_quiet_runs_are_not_silences() {
        let l = [-10.0, -60.0, -60.0, -10.0, -60.0, -60.0, -60.0, -60.0];
        assert_eq!(silences(&l, -40.0, 3), vec![4..8]);
        assert_eq!(silences(&l, -40.0, 2), vec![1..3, 4..8]);
        assert_eq!(speech(8, std::slice::from_ref(&(4..8))), vec![0..4]);
        assert_eq!(speech(8, &[]), vec![0..8]);
    }
}
