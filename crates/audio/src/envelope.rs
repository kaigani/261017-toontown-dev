//! The volume envelope (07 §9.5, lines 446-463): levels per channel at source times, linear between points, held
//! before the first and after the last; unity with no points. Mono sources take the left level for both outputs.

/// One point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvPoint {
    /// Source time in seconds.
    pub time: f64,
    /// Left level 0-1.
    pub left: f64,
    /// Right level 0-1.
    pub right: f64,
}

/// The levels `(left, right)` at source time `t`; the points sorted by time.
#[must_use]
pub fn level(points: &[EnvPoint], t: f64) -> (f64, f64) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return (1.0, 1.0) };
    if t <= first.time {
        return (first.left, first.right);
    }
    if t >= last.time {
        return (last.left, last.right);
    }
    // The first point after t; t lies strictly inside (first.time, last.time).
    let j = points.partition_point(|p| p.time <= t);
    match (points.get(j.wrapping_sub(1)), points.get(j)) {
        (Some(a), Some(b)) if b.time > a.time => {
            let u = (t - a.time) / (b.time - a.time);
            (a.left + (b.left - a.left) * u, a.right + (b.right - a.right) * u)
        }
        (Some(a), _) => (a.left, a.right),
        _ => (1.0, 1.0),
    }
}

/// The gain `1 + v/100` of a volume `v` in −50…50 (07 D2).
#[must_use]
pub fn volume_gain(volume: f64) -> f64 {
    1.0 + volume / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_hold_at_the_ends_and_interpolate_between() {
        let pts = [EnvPoint { time: 1.0, left: 0.0, right: 1.0 }, EnvPoint { time: 2.0, left: 1.0, right: 0.5 }];
        assert_eq!(level(&pts, 0.0), (0.0, 1.0));
        assert_eq!(level(&pts, 1.5), (0.5, 0.75));
        assert_eq!(level(&pts, 9.0), (1.0, 0.5));
        assert_eq!(level(&[], 3.0), (1.0, 1.0));
        assert_eq!(volume_gain(-50.0), 0.5);
        assert_eq!(volume_gain(50.0), 1.5);
    }
}
