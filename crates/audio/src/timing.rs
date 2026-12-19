//! A sound placement's timing (07 §1.2, §1.3; design note `reviews/M8-design-sound-kernel.md` §1).
//!
//! Pure arithmetic on the placement's numbers: the natural end, the source time of a frame, and the pieces that play
//! the audio of a placement from a frame on (split, range delete, insert cells). No document, no audio.

/// The tolerance under a whole number of frames: `2.5 s × 24 fps` is 60 frames even when the product lands a hair
/// above 60. The same operation on every system, so the answer is too.
const FRAME_EPS: f64 = 1e-9;

/// Most frames a placement can span (the scene bound of 04, `MAX_FRAMES`).
pub const MAX_FRAMES: u32 = 1_000_000;

/// The timing numbers of one placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    /// First frame (1-based scene frame).
    pub start: u32,
    /// Last frame.
    pub stop: u32,
    /// In-point in the source (seconds).
    pub in_point: f64,
    /// Out-point in the source (seconds).
    pub out_point: f64,
    /// Repetitions of the kept segment.
    pub loops: u32,
}

/// Frames that `seconds` of audio cover at `fps`: at least one, `ceil(seconds × fps)` otherwise (07 line 74). `None`
/// when the numbers are not finite, not positive or past [`MAX_FRAMES`].
#[must_use]
pub fn frames_for(seconds: f64, fps: f64) -> Option<u32> {
    if !seconds.is_finite() || !fps.is_finite() || seconds <= 0.0 || fps <= 0.0 {
        return None;
    }
    let f = (seconds * fps - FRAME_EPS).ceil().max(1.0);
    if f > f64::from(MAX_FRAMES) {
        return None;
    }
    // In range and integral: the cast is exact.
    Some(f as u32)
}

impl Span {
    /// The trimmed segment's length in seconds (`out - in`).
    #[must_use]
    pub fn segment(&self) -> f64 {
        self.out_point - self.in_point
    }

    /// Played duration: `(out - in) × loops` (07 line 73).
    #[must_use]
    pub fn played(&self) -> f64 {
        self.segment() * f64::from(self.loops)
    }

    /// The natural end frame `start + ceil(played × fps) - 1` (07 line 74); `None` past [`MAX_FRAMES`] or for numbers
    /// that do not make a placement.
    #[must_use]
    pub fn natural_end(&self, fps: f64) -> Option<u32> {
        if self.loops == 0 || self.start == 0 {
            return None;
        }
        let n = frames_for(self.played(), fps)?;
        let end = self.start.checked_add(n - 1)?;
        (end <= MAX_FRAMES).then_some(end)
    }

    /// Frames from start to stop.
    #[must_use]
    pub fn length(&self) -> u32 {
        self.stop.saturating_sub(self.start).saturating_add(1)
    }

    /// Placement time (seconds since the start frame began) at the start of scene frame `frame`.
    #[must_use]
    pub fn placement_time(&self, frame: u32, fps: f64) -> f64 {
        (f64::from(frame) - f64::from(self.start)) / fps
    }

    /// The source time that frame `frame` starts at: `in + ((f - s)/fps mod (out - in))` (07 line 91).
    #[must_use]
    pub fn source_time(&self, frame: u32, fps: f64) -> f64 {
        let (_, offset) = self.loop_at(self.placement_time(frame, fps));
        self.in_point + offset
    }

    /// The loop a placement time falls in (0-based) and the offset into it, with a time within a hair of a loop's end
    /// counted as the next loop's start.
    #[must_use]
    pub fn loop_at(&self, t: f64) -> (u64, f64) {
        let l = self.segment();
        if l <= 0.0 || t <= 0.0 {
            return (0, 0.0);
        }
        let q = (t / l + FRAME_EPS).floor();
        let offset = (t - q * l).max(0.0);
        // q is a whole number >= 0 bounded by the placement's loops in practice; saturate otherwise.
        let k = q as u64;
        (k, offset)
    }

    /// The same placement ending at `stop` (a truncation on the frame axis: the audio is cut after that frame).
    #[must_use]
    pub fn truncated(&self, stop: u32) -> Span {
        Span { stop, ..*self }
    }

    /// The placements that play this placement's audio from frame `from` to its stop frame, at the same scene frames
    /// (07 lines 275, 282; design note 2 §1). `from` must lie in `start + 1 ..= stop`; `None` otherwise.
    ///
    /// With one loop, or `from` on a loop boundary, one placement: the in-point advanced to the source time of `from`.
    /// Inside loop `k` of `n` with more loops to come, two: the rest of loop `k` (`in + offset … out`, one loop), then
    /// the remaining `n - k - 1` whole loops from the first frame that starts at or after the loop boundary. That second
    /// part is late by less than one frame unless the segment is a whole number of frames long (SI-287); the scene's
    /// last frame of audio stays at the original stop frame.
    #[must_use]
    pub fn tail(&self, from: u32, fps: f64) -> Option<Vec<Span>> {
        if from <= self.start || from > self.stop || self.loops == 0 {
            return None;
        }
        let (k, offset) = self.loop_at(self.placement_time(from, fps));
        let k = u32::try_from(k).ok()?;
        if k >= self.loops {
            return None;
        }
        let first = Span {
            start: from,
            stop: self.stop,
            in_point: self.in_point + offset,
            out_point: self.out_point,
            loops: 1,
        };
        if offset <= 0.0 {
            let whole = Span { in_point: self.in_point, loops: self.loops - k, ..first };
            let end = whole.natural_end(fps)?;
            return Some(vec![whole.truncated(end.min(self.stop))]);
        }
        let end = first.natural_end(fps)?;
        let rest = self.loops - k - 1;
        if rest == 0 || end >= self.stop {
            return Some(vec![first.truncated(end.min(self.stop))]);
        }
        let second =
            Span { start: end + 1, stop: self.stop, in_point: self.in_point, out_point: self.out_point, loops: rest };
        let second_end = second.natural_end(fps)?;
        Some(vec![first.truncated(end), second.truncated(second_end.min(self.stop))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(start: u32, in_point: f64, out_point: f64, loops: u32, fps: f64) -> Span {
        let mut s = Span { start, stop: start, in_point, out_point, loops };
        s.stop = s.natural_end(fps).unwrap_or(start);
        s
    }

    #[test]
    fn natural_end_counts_whole_frames_at_common_rates() {
        // 2.5 s: 60 frames at 24, 59.94 -> 60 at 23.976, 62.5 -> 63 at 25, 75 at 30, 30 at 12, 150 at 60.
        for (fps, frames) in [(24.0, 60), (23.976, 60), (25.0, 63), (30.0, 75), (12.0, 30), (60.0, 150), (29.97, 75)] {
            let s = span(1, 0.0, 2.5, 1, fps);
            assert_eq!(s.stop, frames, "at {fps} fps");
        }
        // Loops multiply the played duration; a hair of audio still takes one frame.
        assert_eq!(span(10, 0.5, 1.5, 3, 24.0).stop, 10 + 72 - 1);
        assert_eq!(span(1, 0.0, 0.001, 1, 24.0).stop, 1);
    }

    #[test]
    fn frames_for_refuses_what_is_not_a_duration() {
        assert_eq!(frames_for(0.0, 24.0), None);
        assert_eq!(frames_for(-1.0, 24.0), None);
        assert_eq!(frames_for(f64::NAN, 24.0), None);
        assert_eq!(frames_for(1.0, f64::INFINITY), None);
        assert_eq!(frames_for(1e12, 24.0), None);
        assert_eq!(frames_for(f64::from(MAX_FRAMES) / 24.0, 24.0), Some(MAX_FRAMES));
    }

    #[test]
    fn source_time_wraps_with_the_loops() {
        let s = span(25, 0.25, 3.25, 2, 24.0);
        assert!((s.source_time(25, 24.0) - 0.25).abs() < 1e-12);
        assert!((s.source_time(25 + 24, 24.0) - 1.25).abs() < 1e-12);
        // The segment is 72 frames: frame 25 + 72 starts the second loop at the in-point.
        assert!((s.source_time(25 + 72, 24.0) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn a_tail_of_one_loop_advances_the_in_point() {
        let s = span(1, 0.0, 2.5, 1, 24.0);
        let t = s.tail(13, 24.0).unwrap_or_default();
        assert_eq!(t.len(), 1);
        assert_eq!((t[0].start, t[0].stop, t[0].loops), (13, 60, 1));
        assert!((t[0].in_point - 0.5).abs() < 1e-12);
        assert!((t[0].out_point - 2.5).abs() < 1e-12);
    }

    #[test]
    fn a_tail_keeps_a_truncated_stop() {
        let s = span(1, 0.0, 2.5, 1, 24.0).truncated(40);
        let t = s.tail(13, 24.0).unwrap_or_default();
        assert_eq!((t[0].start, t[0].stop), (13, 40));
    }

    #[test]
    fn a_tail_on_a_loop_boundary_is_one_placement_of_the_remaining_loops() {
        // A 1 s segment at 24 fps is 24 frames: frame 25 starts loop 2 of 3.
        let s = span(1, 0.0, 1.0, 3, 24.0);
        let t = s.tail(25, 24.0).unwrap_or_default();
        assert_eq!(t.len(), 1);
        assert_eq!((t[0].start, t[0].stop, t[0].loops), (25, 72, 2));
        assert!(t[0].in_point.abs() < 1e-12);
    }

    #[test]
    fn a_tail_inside_a_loop_is_the_rest_of_it_then_the_whole_loops() {
        // 24-frame segment, three loops; from frame 13 (half of loop 1): frames 13-24 then loops 2-3 at 25-72.
        let s = span(1, 0.0, 1.0, 3, 24.0);
        let t = s.tail(13, 24.0).unwrap_or_default();
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].start, t[0].stop, t[0].loops), (13, 24, 1));
        assert!((t[0].in_point - 0.5).abs() < 1e-12);
        assert_eq!((t[1].start, t[1].stop, t[1].loops), (25, 72, 2));
        assert!(t[1].in_point.abs() < 1e-12);
    }

    #[test]
    fn every_piece_plays_the_source_time_the_original_plays_when_the_segment_is_whole_frames() {
        let s = span(7, 0.25, 1.25, 4, 24.0);
        for from in s.start + 1..=s.stop {
            let pieces = s.tail(from, 24.0).unwrap_or_default();
            assert!(!pieces.is_empty());
            assert_eq!(pieces[0].start, from);
            assert_eq!(pieces.last().map(|p| p.stop), Some(s.stop));
            for p in &pieces {
                assert!(p.stop <= p.natural_end(24.0).unwrap_or(0));
                for f in p.start..=p.stop {
                    assert!((p.source_time(f, 24.0) - s.source_time(f, 24.0)).abs() < 1e-9, "frame {f} from {from}");
                }
            }
            for w in pieces.windows(2) {
                assert_eq!(w[0].stop + 1, w[1].start);
            }
        }
    }

    #[test]
    fn a_segment_of_part_frames_is_late_by_less_than_a_frame_after_its_boundary() {
        // 0.9 s at 24 fps is 21.6 frames.
        let s = span(1, 0.0, 0.9, 3, 24.0);
        let pieces = s.tail(5, 24.0).unwrap_or_default();
        assert_eq!(pieces.len(), 2);
        let late = s.placement_time(pieces[1].start, 24.0) - 0.9;
        assert!((0.0..1.0 / 24.0).contains(&late), "late {late}");
        assert_eq!(pieces[1].stop, s.stop);
    }

    #[test]
    fn a_tail_outside_the_placement_is_none() {
        let s = span(10, 0.0, 1.0, 1, 24.0);
        assert!(s.tail(10, 24.0).is_none());
        assert!(s.tail(s.stop + 1, 24.0).is_none());
        assert!(s.tail(s.stop, 24.0).is_some());
    }
}
