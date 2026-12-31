//! Gradient stops (03 §6.4): evaluation, order and the solid ↔ gradient conversions.

use tt_model::entities::palette::GradientStop;
use tt_model::value::Colour;

use crate::hsb::channel;

/// The colour of sorted stops at `t`: linear per channel (alpha included) between neighbouring stops, the end colours
/// extended before the first and after the last stop (03 §6.4). `None` for no stops.
#[must_use]
pub fn evaluate(stops: &[GradientStop], t: f64) -> Option<[u8; 4]> {
    let first = stops.first()?;
    let last = stops.last()?;
    let t = if t.is_nan() { 0.0 } else { t };
    if t <= first.position {
        return Some(first.rgba.channels());
    }
    if t >= last.position {
        return Some(last.rgba.channels());
    }
    for w in stops.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if t <= b.position {
            let span = b.position - a.position;
            if span <= 0.0 {
                return Some(b.rgba.channels());
            }
            let f = (t - a.position) / span;
            let (ca, cb) = (a.rgba.channels(), b.rgba.channels());
            let mut out = [0u8; 4];
            for i in 0..4 {
                out[i] = channel(f64::from(ca[i]) + (f64::from(cb[i]) - f64::from(ca[i])) * f);
            }
            return Some(out);
        }
    }
    Some(last.rgba.channels())
}

/// Sorts stops by position, stably: stops at equal positions keep their given order, so one input has one stored
/// form (03 §6.4 "the list is kept sorted by position").
pub fn sort(stops: &mut [GradientStop]) {
    stops.sort_by(|a, b| a.position.total_cmp(&b.position));
}

/// The two stops a solid colour becomes (03 §6.4: "two stops at 0 and 1, both the current solid colour").
#[must_use]
pub fn from_solid(rgba: Colour) -> Vec<GradientStop> {
    vec![GradientStop { position: 0.0, rgba }, GradientStop { position: 1.0, rgba }]
}

/// The solid colour a gradient becomes (03 §6.4: "keeps the first stop's colour"); black for no stops.
#[must_use]
pub fn to_solid(stops: &[GradientStop]) -> Colour {
    stops.first().map_or(Colour::BLACK, |s| s.rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(position: f64, c: [u8; 4]) -> GradientStop {
        GradientStop { position, rgba: Colour::rgba(c[0], c[1], c[2], c[3]) }
    }

    #[test]
    fn evaluation_interpolates_and_extends() {
        let s = vec![stop(0.25, [0, 0, 0, 0]), stop(0.75, [200, 100, 50, 255])];
        assert_eq!(evaluate(&s, 0.0), Some([0, 0, 0, 0]));
        assert_eq!(evaluate(&s, 0.5), Some([100, 50, 25, 128]));
        assert_eq!(evaluate(&s, 1.0), Some([200, 100, 50, 255]));
        assert_eq!(evaluate(&[], 0.5), None);
    }

    #[test]
    fn sorting_is_stable() {
        let mut s = vec![stop(0.5, [1, 0, 0, 255]), stop(0.2, [2, 0, 0, 255]), stop(0.5, [3, 0, 0, 255])];
        sort(&mut s);
        let order: Vec<u8> = s.iter().map(|x| x.rgba.channels()[0]).collect();
        assert_eq!(order, vec![2, 1, 3]);
    }
}
