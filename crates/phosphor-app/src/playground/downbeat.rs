//! Where beat one is in a recording: a real track rarely starts on it — an
//! MP3 opens with a breath of silence, a song with a pickup — and a loop
//! read from its first frame then lands a fraction of a beat off the bar
//! for as long as it plays.
//!
//! The guess is the chop's own onset detection, over the first seconds:
//! the first hit it would cut at, snapped as its cuts are. Grid mode on the
//! screen sets it by ear, a few milliseconds a press, and draws the start
//! of the recording as a strip of [`peaks`] with the downbeat on it.

use phosphor_plugin::sample::SamplePcm;

use crate::sampler::chop::onset::{OnsetCurve, DEFAULT_SENSITIVITY};
use crate::sampler::chop::Band;

/// How far grid mode's small step moves the downbeat, in seconds.
pub const STEP_SECONDS: f64 = 0.005;

/// How much of the recording the guess listens to, in seconds: a pickup is
/// a bar or two, never a minute.
const LOOK_SECONDS: f64 = 4.0;

/// The first hit in `pcm`, in seconds — nothing for a recording with none.
#[must_use]
pub fn guess(pcm: &SamplePcm) -> f64 {
    let rate = f64::from(pcm.sample_rate.max(1.0));
    let end = pcm.frames().min((LOOK_SECONDS * rate) as u64);
    if end == 0 {
        return 0.0;
    }
    let curve = OnsetCurve::analyse(pcm, 0, end, Band::Full);
    let at = match curve.pick(pcm, DEFAULT_SENSITIVITY).first() {
        Some(cut) => cut.frame as f64 / rate,
        // The chop weighs a hit by the body after its attack, so a bare
        // click — a metronome, a rimshot — is no hit to it. Then the
        // first sound that stands out of the silence before it is.
        None => first_sound(pcm, end).map_or(0.0, |frame| frame as f64 / rate),
    };
    // A loop cut on its downbeat finds its first hit a hair in — a
    // pre-roll, a soft attack: that is its start, not a pickup.
    if at < SNAP_SECONDS { 0.0 } else { at }
}

/// A guess nearer the start than this is the start.
const SNAP_SECONDS: f64 = 0.02;

/// The first frame of `pcm`'s first `end` louder than a tenth of their
/// peak.
fn first_sound(pcm: &SamplePcm, end: u64) -> Option<u64> {
    let channels = usize::from(pcm.channels.max(1));
    let samples = &pcm.data[..(end as usize * channels).min(pcm.data.len())];
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    (peak > 0.0).then(|| samples.iter().position(|s| s.abs() > peak * 0.1).map(|i| (i / channels) as u64)).flatten()
}

/// A downbeat held inside the recording: never before its start, and never
/// so late that nothing is left to play.
#[must_use]
pub fn held(pcm: Option<&SamplePcm>, seconds: f64) -> f64 {
    let last = pcm.map_or(f64::MAX, |p| (p.frames() as f64 / f64::from(p.sample_rate.max(1.0)) - 0.05).max(0.0));
    if seconds.is_finite() { seconds.clamp(0.0, last) } else { 0.0 }
}

/// The loudest sample of each of `columns` equal stretches of the first
/// `seconds` of `pcm`: the strip grid mode draws. Made once when grid mode
/// opens, never a frame.
#[must_use]
pub fn peaks(pcm: &SamplePcm, seconds: f64, columns: usize) -> Vec<f32> {
    let channels = usize::from(pcm.channels.max(1));
    let rate = f64::from(pcm.sample_rate.max(1.0));
    let frames = ((seconds * rate) as usize).min(pcm.frames() as usize);
    let per = (frames / columns.max(1)).max(1);
    (0..columns)
        .map(|c| {
            let from = (c * per).min(frames);
            let to = ((c + 1) * per).min(frames);
            pcm.data[from * channels..to * channels].iter().fold(0.0f32, |m, s| m.max(s.abs()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Silence, then a hit: the guess lands on the hit, within a hop.
    #[test]
    fn the_guess_finds_the_first_hit_after_silence() {
        let rate = 48_000.0;
        let mut data = vec![0.0f32; 96_000];
        for (i, s) in data.iter_mut().enumerate().skip(24_000).take(4_800) {
            *s = (i as f32 * 0.3).sin() * (1.0 - (i - 24_000) as f32 / 4_800.0);
        }
        let pcm = SamplePcm { data, channels: 1, sample_rate: rate };
        let at = guess(&pcm);
        assert!((at - 0.5).abs() < 0.012, "the downbeat was guessed at {at}");
        assert_eq!(held(Some(&pcm), 9.0), 2.0 - 0.05);
        assert_eq!(held(Some(&pcm), -1.0), 0.0);
        let strip = peaks(&pcm, 2.0, 8);
        assert_eq!(strip.len(), 8);
        assert_eq!(strip[0], 0.0);
        assert!(strip[2] > 0.5, "{strip:?}");
    }

    /// A beat of short clicks after half a second: the first click.
    #[test]
    fn the_guess_finds_the_first_of_a_beat_of_clicks() {
        let rate = 44_100usize;
        let data: Vec<f32> = (0..rate * 4)
            .map(|i| match i.checked_sub(rate / 2).map(|n| n % (rate / 2)) {
                Some(into) if into < 400 => (into as f32 * 0.5).sin() * 0.6,
                _ => 0.0,
            })
            .collect();
        let pcm = SamplePcm { data, channels: 1, sample_rate: rate as f32 };
        let at = guess(&pcm);
        assert!((at - 0.5).abs() < 0.012, "the downbeat was guessed at {at}");
    }
}
