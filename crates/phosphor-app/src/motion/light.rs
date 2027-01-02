//! How the lit lines a window draws move: the flare as a note lands, the
//! light that lingers after it stops, the highlight travelling up a beam
//! and the beat's pulse on the hit line.
//!
//! Each is a plain function of the motion setting and a time the app
//! already has — the song's own milliseconds since a note began or a beat
//! fell, or the frame's clock — so a frame is the same however it is
//! reached, and a stopped song, whose times stand still, draws the same
//! picture frame after frame and the window rests. Calm is the same light
//! done more gently: a smaller, longer flare, a dimmer afterglow, a
//! shallower pulse and no travelling highlight. Off draws none of it.

use super::Level;

/// How long the flare as a note lands lasts on full, and on calm, in
/// milliseconds: short, so a hit reads as tight.
const FLARE_MS: [f32; 2] = [110.0, 150.0];
/// How much brighter than the note the flare starts.
const FLARE_GAIN: [f32; 2] = [0.3, 0.1];
/// How quickly a beam dims once its note stops: it falls to about a third
/// in this many milliseconds, and is gone by four times it.
const AFTER_MS: [f32; 2] = [70.0, 100.0];
/// How bright a beam is at all, against full.
const BEAM: [f32; 2] = [1.0, 0.7];
/// One sweep of the travelling highlight up a beam, in milliseconds — its
/// own pace, not the tempo's, so a busy song does not look frantic.
const SHIMMER_MS: u64 = 800;
/// The beat's pulse: how long it takes to rise and to fall, in
/// milliseconds, and how deep it goes on a beat and on full.
const PULSE_RISE_MS: f32 = 30.0;
const PULSE_FALL_MS: f32 = 150.0;
const PULSE_DEPTH: [f32; 2] = [0.1, 0.045];
/// A bar's first beat pulses this much deeper.
const DOWNBEAT: f32 = 1.5;

impl Level {
    /// Which column of the tables above: full or calm. `None` is off.
    fn gentle(self) -> Option<usize> {
        match self {
            Self::Off => None,
            Self::Calm => Some(1),
            Self::Full => Some(0),
        }
    }

    /// The flare `since_ms` after a note began: 0 to 1, at once at its
    /// brightest and easing out to nothing — multiply by [`Self::flare_gain`]
    /// for how much brighter than the note it is.
    #[must_use]
    pub fn flare(self, since_ms: f32) -> f32 {
        let Some(g) = self.gentle() else { return 0.0 };
        if !(0.0..FLARE_MS[g]).contains(&since_ms) {
            return 0.0;
        }
        ease_out(1.0 - since_ms / FLARE_MS[g])
    }

    /// How much brighter than the note the flare makes it at its start.
    #[must_use]
    pub fn flare_gain(self) -> f32 {
        self.gentle().map_or(0.0, |g| FLARE_GAIN[g])
    }

    /// How bright a note's beam is, 0 to 1: full while it sounds, then
    /// dimming away over a fifth of a second or so once it has stopped
    /// `after_ms` ago — never so long that a quick part turns to mush.
    #[must_use]
    pub fn beam(self, after_ms: f32) -> f32 {
        let Some(g) = self.gentle() else { return 0.0 };
        let left = if after_ms <= 0.0 { 1.0 } else { (-after_ms / AFTER_MS[g]).exp() };
        if left < 0.02 { 0.0 } else { left * BEAM[g] }
    }

    /// Where the travelling highlight is on a beam, 0 at its foot to 1 at
    /// its top, at the frame's clock `now_ms`; none on calm.
    #[must_use]
    pub fn shimmer(self, now_ms: u64) -> Option<f32> {
        (self == Self::Full).then(|| (now_ms % SHIMMER_MS) as f32 / SHIMMER_MS as f32)
    }

    /// The hit line's pulse `ms` after a beat fell, 0 to about a tenth: a
    /// quick rise and a slower fall, deeper on a bar's first beat.
    #[must_use]
    pub fn pulse(self, ms: f32, downbeat: bool) -> f32 {
        let Some(g) = self.gentle() else { return 0.0 };
        if ms < 0.0 {
            return 0.0;
        }
        let shape = if ms < PULSE_RISE_MS { ms / PULSE_RISE_MS } else { (-(ms - PULSE_RISE_MS) / PULSE_FALL_MS).exp() };
        shape * PULSE_DEPTH[g] * if downbeat { DOWNBEAT } else { 1.0 }
    }
}

/// `x` (0..1) eased out: quick at first and settling, as light dies.
#[must_use]
pub fn ease_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Off draws none of it; calm draws all of it but the highlight, and
    /// less of it than full.
    #[test]
    fn off_is_still_and_calm_is_gentler() {
        assert_eq!(Level::Off.flare(0.0), 0.0);
        assert_eq!(Level::Off.beam(0.0), 0.0);
        assert_eq!(Level::Off.pulse(10.0, true), 0.0);
        assert_eq!(Level::Off.shimmer(123), None);
        assert_eq!(Level::Calm.shimmer(123), None);
        assert!(Level::Calm.flare_gain() < Level::Full.flare_gain());
        assert!(Level::Calm.beam(0.0) < Level::Full.beam(0.0));
        assert!(Level::Calm.pulse(30.0, false) < Level::Full.pulse(30.0, false));
    }

    /// The flare is brightest as the note lands, eases away and is gone
    /// within an eighth of a second on full; never before the note.
    #[test]
    fn the_flare_is_short_and_eases_out() {
        assert_eq!(Level::Full.flare(0.0), 1.0);
        assert!(Level::Full.flare(30.0) > Level::Full.flare(60.0));
        assert_eq!(Level::Full.flare(110.0), 0.0);
        assert_eq!(Level::Full.flare(-1.0), 0.0);
    }

    /// A beam is full while its note sounds, dims after, and is dark a
    /// third of a second on: fast parts stay apart.
    #[test]
    fn a_beam_fades_after_its_note() {
        assert_eq!(Level::Full.beam(-5.0), 1.0);
        assert!(Level::Full.beam(70.0) < 0.4);
        assert_eq!(Level::Full.beam(330.0), 0.0);
        assert_eq!(Level::Calm.beam(500.0), 0.0);
    }

    /// The highlight goes round once a sweep, the same at the same clock.
    #[test]
    fn the_highlight_is_a_function_of_the_clock() {
        assert_eq!(Level::Full.shimmer(0), Some(0.0));
        assert_eq!(Level::Full.shimmer(SHIMMER_MS / 2), Some(0.5));
        assert_eq!(Level::Full.shimmer(SHIMMER_MS), Some(0.0));
    }

    /// The pulse rises quickly, falls slowly, and goes deeper on the bar's
    /// first beat — never past an eighth of the light.
    #[test]
    fn the_pulse_is_subtle_and_deeper_on_the_downbeat() {
        assert!(Level::Full.pulse(30.0, false) > Level::Full.pulse(5.0, false));
        assert!(Level::Full.pulse(30.0, false) > Level::Full.pulse(200.0, false));
        assert!(Level::Full.pulse(30.0, true) > Level::Full.pulse(30.0, false));
        assert!(Level::Full.pulse(30.0, true) <= 0.16);
    }
}
