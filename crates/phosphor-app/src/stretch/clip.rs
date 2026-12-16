//! Where a synced audio clip's recording lands under the song's tempo map.
//!
//! An audio clip knows where it is, so unlike a pad it can follow every
//! tempo change exactly. Its recording was made at `bpm`: a frame `f` of it
//! is `(f − skip) / rate × bpm / 60` beats after the clip's first tick —
//! `skip` being the frame heard there — and the map says how many seconds
//! that many beats take from there. The line through those points is the
//! render's warp. It bends only where the tempo changes, so its corners are
//! the map's own: every tempo point, and every step of a ramp.
//!
//! A song of one tempo is a straight line, and then the clip's render is
//! keyed exactly as a pad's is: the same recording at the same two tempos
//! is the same render wherever the clip sits, so moving it renders nothing.

use std::hash::{Hash, Hasher};

use phosphor_core::tempo_map::{TempoMap, RAMP_STEP};
use phosphor_core::transport::Transport;
use phosphor_dsp::stretch::Warp;

/// A number that changes whenever the map's tempos do — what a render that
/// follows the map is keyed by. The signatures are not in it: they move bar
/// lines, not time.
#[must_use]
pub fn digest(map: &TempoMap) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for point in map.tempos() {
        (point.tick, point.centibpm, point.ramp).hash(&mut hasher);
    }
    hasher.finish()
}

/// Seconds from the top of the song to a fractional tick.
fn seconds_at(map: &TempoMap, tick: f64) -> f64 {
    let whole = tick.floor();
    let at = whole as i64;
    map.seconds_at(at) + (tick - whole) * 60.0 / (map.bpm_at(at) * Transport::PPQ as f64)
}

/// The warp of a recording of `frames` frames at `rate`, made at `bpm`,
/// heard from frame `skip` at tick `start`. The clip plays its render from
/// `skip`'s place on it, `output_at(skip)`.
#[must_use]
pub fn warp(map: &TempoMap, start: i64, skip: i64, bpm: f64, frames: u64, rate: f32) -> Warp {
    let rate = f64::from(rate.max(1.0));
    let ticks_per_frame = bpm.max(1.0) / 60.0 * Transport::PPQ as f64 / rate;
    let tick_of = |frame: f64| start as f64 + (frame - skip as f64) * ticks_per_frame;
    let frame_of = |tick: f64| skip as f64 + (tick - start as f64) / ticks_per_frame;
    let origin = seconds_at(map, start as f64);
    let out_of = |tick: f64| (seconds_at(map, tick) - origin) * rate;

    let (first, last) = (tick_of(0.0), tick_of(frames as f64));
    // The corners: every tempo point, and every step of a ramp, inside the
    // recording.
    let mut corners: Vec<f64> = Vec::new();
    let tempos = map.tempos();
    for (i, point) in tempos.iter().enumerate() {
        let end = tempos.get(i + 1).map_or(point.tick, |next| next.tick);
        let mut tick = point.tick;
        loop {
            if (tick as f64) > first && (tick as f64) < last {
                corners.push(tick as f64);
            }
            if !point.ramp {
                break;
            }
            tick += RAMP_STEP;
            if tick >= end {
                break;
            }
        }
    }
    corners.push(last);
    let zero = out_of(first);
    let points = corners.into_iter().map(|tick| (frame_of(tick), out_of(tick) - zero)).collect();
    Warp::new(points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};

    const PPQ: i64 = Transport::PPQ;

    fn map(points: &[(i64, u32, bool)]) -> TempoMap {
        TempoMap::new(
            points.iter().map(|&(tick, centibpm, ramp)| TempoPoint { tick, centibpm, ramp }).collect(),
            vec![MeterPoint { tick: 0, sig: Signature::COMMON }],
        )
    }

    /// One tempo: a straight line at the ratio of the two tempos, and the
    /// clip plays from where its skip lands.
    #[test]
    fn one_tempo_is_a_straight_line() {
        let w = warp(&TempoMap::constant(12_000), 4 * PPQ, 4_800, 100.0, 96_000, 48_000.0);
        assert!((w.output_at(48_000.0) - 40_000.0).abs() < 1e-6);
        assert!((w.output_at(4_800.0) - 4_000.0).abs() < 1e-6, "the clip's first tick moved");
        assert_eq!(w.output_frames(), 80_000);
    }

    /// A loop made at 120 in a song that halves its tempo after one beat:
    /// its first beat lasts half a second, its second a whole one.
    #[test]
    fn a_tempo_change_bends_the_line_where_it_happens() {
        let song = map(&[(0, 12_000, false), (PPQ, 6_000, false)]);
        let w = warp(&song, 0, 0, 120.0, 48_000, 48_000.0);
        assert!((w.output_at(24_000.0) - 24_000.0).abs() < 1e-6, "{}", w.output_at(24_000.0));
        assert!((w.output_at(48_000.0) - 72_000.0).abs() < 1e-6);
    }

    /// A ramp is followed step by step: the line lands where the map's own
    /// clock does at every beat.
    #[test]
    fn a_ramp_is_followed_where_the_map_is() {
        let song = map(&[(0, 9_000, true), (8 * PPQ, 18_000, false)]);
        let w = warp(&song, 0, 0, 90.0, 48_000 * 8, 48_000.0);
        for beat in 0..=5i64 {
            let frame = beat as f64 * 48_000.0 * 60.0 / 90.0;
            let want = song.seconds_at(beat * PPQ) * 48_000.0;
            assert!((w.output_at(frame) - want).abs() < 0.5, "beat {beat}: {} against {want}", w.output_at(frame));
        }
    }

    #[test]
    fn the_digest_follows_the_tempos_and_not_the_bars() {
        let a = map(&[(0, 12_000, false), (PPQ, 6_000, false)]);
        let b = TempoMap::new(a.tempos().to_vec(), vec![MeterPoint { tick: 0, sig: Signature::new(3, 4).unwrap() }]);
        let c = map(&[(0, 12_000, false), (PPQ, 6_100, false)]);
        assert_eq!(digest(&a), digest(&b));
        assert_ne!(digest(&a), digest(&c));
    }
}
