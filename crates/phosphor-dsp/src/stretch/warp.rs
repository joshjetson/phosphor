//! Where every frame of a recording lands once it is stretched.
//!
//! A warp is a line drawn through pairs of (source frame, output frame),
//! rising on both sides. One straight line is a loop sped up or slowed down
//! by one ratio; a bent one is a recording following a song whose tempo
//! changes. The stretchers never hear about tempo — they ask a warp where a
//! frame goes, which keeps them pure functions of the audio and this line,
//! and keeps the tempo arithmetic in the app that owns the tempo map.

/// A rising line from source frames to output frames, through `(0, 0)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Warp {
    /// `(source, output)` corners, both strictly rising, the first `(0, 0)`
    /// and the last at the end of the source.
    points: Vec<(f64, f64)>,
}

impl Warp {
    /// `frames` of source, every one landing `ratio` times as far in: 1.25
    /// is a loop played at four fifths of its tempo, a quarter longer.
    #[must_use]
    pub fn constant(frames: u64, ratio: f64) -> Self {
        let frames = frames as f64;
        Self::new(vec![(0.0, 0.0), (frames, frames * sane_ratio(ratio))])
    }

    /// A warp through these corners. Tidied rather than trusted: a corner
    /// that does not move forward on both sides is dropped, so the line
    /// always rises and both of its lookups always have one answer.
    #[must_use]
    pub fn new(corners: Vec<(f64, f64)>) -> Self {
        let mut points: Vec<(f64, f64)> = vec![(0.0, 0.0)];
        for (s, o) in corners {
            let &(ls, lo) = points.last().unwrap_or(&(0.0, 0.0));
            if s.is_finite() && o.is_finite() && s > ls && o > lo {
                points.push((s, o));
            }
        }
        Self { points }
    }

    /// How long the stretched sound is, in frames, rounded to the nearest.
    #[must_use]
    pub fn output_frames(&self) -> usize {
        self.points.last().map_or(0.0, |p| p.1).round().max(0.0) as usize
    }

    /// Whether every frame lands where it already was — the case where a
    /// render would be a copy, so none is made.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.points.iter().all(|&(s, o)| (s - o).abs() < 0.5)
    }

    /// The output frame source frame `s` lands on. Past either end the line
    /// carries on at the slope of its last stretch.
    #[must_use]
    pub fn output_at(&self, s: f64) -> f64 {
        lookup(&self.points, s, |p| p.0, |p| p.1)
    }

    /// The source frame heard at output frame `o` — the other way round.
    #[must_use]
    pub fn source_at(&self, o: f64) -> f64 {
        lookup(&self.points, o, |p| p.1, |p| p.0)
    }

    /// Output frames per source frame around output frame `o`: above one is
    /// slower than the recording, below one faster.
    #[must_use]
    pub fn stretch_at(&self, o: f64) -> f64 {
        let i = segment(&self.points, o, |p| p.1);
        match (self.points.get(i), self.points.get(i + 1)) {
            (Some(a), Some(b)) => (b.1 - a.1) / (b.0 - a.0),
            _ => 1.0,
        }
    }
}

/// A ratio the stretchers can live with: finite, positive, and inside the
/// eight-to-one either way past which nothing a player asks for lies.
fn sane_ratio(ratio: f64) -> f64 {
    if ratio.is_finite() && ratio > 0.0 {
        ratio.clamp(0.125, 8.0)
    } else {
        1.0
    }
}

/// The corner at or before `x` on the side `key` reads, held inside the
/// line so the last stretch carries on past its end. One binary search.
fn segment(points: &[(f64, f64)], x: f64, key: impl Fn(&(f64, f64)) -> f64) -> usize {
    let last = points.len().saturating_sub(2);
    points.partition_point(|p| key(p) <= x).saturating_sub(1).min(last)
}

fn lookup(
    points: &[(f64, f64)],
    x: f64,
    from: impl Fn(&(f64, f64)) -> f64,
    to: impl Fn(&(f64, f64)) -> f64,
) -> f64 {
    if points.len() < 2 {
        return x;
    }
    let i = segment(points, x, &from);
    let (a, b) = (points[i], points[i + 1]);
    let t = (x - from(&a)) / (from(&b) - from(&a));
    to(&a) + t * (to(&b) - to(&a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_constant_warp_scales_every_frame_by_its_ratio() {
        let w = Warp::constant(1_000, 1.5);
        assert_eq!(w.output_frames(), 1_500);
        assert_eq!(w.output_at(400.0), 600.0);
        assert_eq!(w.source_at(600.0), 400.0);
        assert_eq!(w.stretch_at(10.0), 1.5);
        assert!(!w.is_identity());
        assert!(Warp::constant(1_000, 1.0).is_identity());
    }

    #[test]
    fn a_bent_warp_answers_both_ways_and_carries_on_past_its_ends() {
        // Half speed for 100 frames, then double speed for 100.
        let w = Warp::new(vec![(100.0, 200.0), (200.0, 250.0)]);
        assert_eq!(w.output_at(50.0), 100.0);
        assert_eq!(w.output_at(150.0), 225.0);
        assert_eq!(w.source_at(225.0), 150.0);
        assert_eq!(w.stretch_at(220.0), 0.5);
        assert_eq!(w.output_at(300.0), 300.0, "the last stretch carries on");
        assert_eq!(w.output_frames(), 250);
    }

    #[test]
    fn corners_that_do_not_rise_are_dropped() {
        let w = Warp::new(vec![(10.0, 10.0), (5.0, 20.0), (20.0, 10.0), (f64::NAN, 1.0), (30.0, 40.0)]);
        assert_eq!(w.points, vec![(0.0, 0.0), (10.0, 10.0), (30.0, 40.0)]);
        assert_eq!(Warp::constant(100, f64::NAN).output_frames(), 100, "a broken ratio is no stretch");
    }
}
