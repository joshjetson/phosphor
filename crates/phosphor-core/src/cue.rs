//! The cue output: what the player hears in their headphones while the
//! room hears the main mix — a DJ mixer's pre-fader listen.
//!
//! The mixer makes the cue as a stereo block of its own beside the main
//! one (see the playground in [`crate::mixer`]). Where it goes is decided
//! here, at the device's frame, by [`route_block`]:
//!
//! * **off** — the device gets the main mix exactly as it always has; the
//!   cue goes nowhere.
//! * **outputs 3/4** — on an interface with four or more outputs the main
//!   stays on 1/2 and the cue goes to 3/4, where the headphones are
//!   plugged. [`CueOut::mix`] blends some of the main into them.
//! * **split** — on a plain stereo device: the left ear hears the cue and
//!   the right ear the main, each folded to mono. The cue mix does not
//!   apply: the right ear already is the main.
//!
//! The cue never reaches the main outputs in any of them.

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

/// Where the cue goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CueRoute {
    #[default]
    Off,
    /// Outputs 3 and 4 of a device with four or more.
    Outs34,
    /// Left ear cue, right ear main, both mono, on a stereo device.
    Split,
}

impl CueRoute {
    /// In the order the setup card steps through them.
    pub const ALL: [CueRoute; 3] = [CueRoute::Off, CueRoute::Outs34, CueRoute::Split];

    /// The word on the setup card and in `config.json`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Outs34 => "outputs 3/4",
            Self::Split => "split",
        }
    }

    /// The route a word names; anything unknown is off.
    #[must_use]
    pub fn from_label(word: &str) -> Self {
        Self::ALL.into_iter().find(|r| r.label() == word).unwrap_or_default()
    }

    /// The next one round, for a key that steps through them.
    #[must_use]
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|&r| r == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    fn to_u8(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Outs34 => 1,
            Self::Split => 2,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Outs34,
            2 => Self::Split,
            _ => Self::Off,
        }
    }
}

/// The cue's settings, shared between the screen and the device callback:
/// two atomics, read once a block, so changing them is never a lock.
#[derive(Debug, Default)]
pub struct CueOut {
    route: AtomicU8,
    /// How much of the main is in the headphones on outputs 3/4, 0..=1, as
    /// f32 bits: 0 (all cue) is where it starts.
    mix: AtomicU32,
}

impl CueOut {
    #[must_use]
    pub fn new(route: CueRoute) -> Self {
        let cue = Self::default();
        cue.set_route(route);
        cue
    }

    pub fn set_route(&self, route: CueRoute) {
        self.route.store(route.to_u8(), Ordering::Relaxed);
    }

    #[must_use]
    pub fn route(&self) -> CueRoute {
        CueRoute::from_u8(self.route.load(Ordering::Relaxed))
    }

    pub fn set_mix(&self, mix: f32) {
        let mix = if mix.is_finite() { mix.clamp(0.0, 1.0) } else { 0.0 };
        self.mix.store(mix.to_bits(), Ordering::Relaxed);
    }

    #[must_use]
    pub fn mix(&self) -> f32 {
        f32::from_bits(self.mix.load(Ordering::Relaxed))
    }
}

/// Whether a route can be heard on a device of `channels` outputs: 3/4
/// needs four; split needs a stereo pair and no more — on a wider device
/// output 1 is a main speaker, and the cue in it would be heard in the
/// room, so there the cue belongs on 3/4.
#[must_use]
pub fn route_fits(route: CueRoute, channels: usize) -> bool {
    match route {
        CueRoute::Off => true,
        CueRoute::Outs34 => channels >= 4,
        CueRoute::Split => channels == 2,
    }
}

/// One block onto the device's frame: `main` and `cue` are interleaved
/// stereo of the same length, `data` is `channels` wide. A route the device
/// cannot carry falls back to off, so the main is never lost to a setting.
///
/// The headphones are held to full scale: a cue is several sounds summed
/// with no limiter of its own, and it goes straight into someone's ears.
pub fn route_block(main: &[f32], cue: &[f32], data: &mut [f32], channels: usize, route: CueRoute, mix: f32) {
    let route = if route_fits(route, channels) { route } else { CueRoute::Off };
    let ear = |s: f32| s.clamp(-1.0, 1.0);
    let pairs = || main.as_chunks::<2>().0.iter().zip(cue.as_chunks::<2>().0);
    match route {
        CueRoute::Off => fold_stereo_into(main, data, channels),
        CueRoute::Split => {
            for (frame, (m, c)) in data.chunks_exact_mut(channels).zip(pairs()) {
                frame[0] = ear((c[0] + c[1]) * 0.5);
                frame[1] = (m[0] + m[1]) * 0.5;
                for extra in &mut frame[2..] {
                    *extra = 0.0;
                }
            }
        }
        CueRoute::Outs34 => {
            let keep = 1.0 - mix;
            for (frame, (m, c)) in data.chunks_exact_mut(channels).zip(pairs()) {
                frame[0] = m[0];
                frame[1] = m[1];
                frame[2] = ear(c[0] * keep + m[0] * mix);
                frame[3] = ear(c[1] * keep + m[1] * mix);
                for extra in &mut frame[4..] {
                    *extra = 0.0;
                }
            }
        }
    }
}

/// Carry a stereo block into a device frame of any width.
///
/// Mono folds the pair at half gain each, which keeps a centred sound at
/// the level it had on either speaker. Wider devices get the pair on
/// their first two channels and silence on the rest — a surround device
/// asked to play a stereo DAW is fronts-plus-nothing, not a guess at a
/// downmix nobody chose. Lengths are taken as they come: the loops walk
/// whole frames and a ragged tail sample is left as the fill it carries.
pub(crate) fn fold_stereo_into(stereo: &[f32], data: &mut [f32], channels: usize) {
    match channels {
        0 => {}
        1 => {
            for (out, pair) in data.iter_mut().zip(stereo.chunks_exact(2)) {
                *out = (pair[0] + pair[1]) * 0.5;
            }
        }
        _ => {
            for (frame, pair) in data.chunks_exact_mut(channels).zip(stereo.chunks_exact(2)) {
                frame[0] = pair[0];
                frame[1] = pair[1];
                for extra in &mut frame[2..] {
                    *extra = 0.0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A main of +0.5 everywhere and a cue of −0.25 everywhere: any trace
    /// of the cue on a main output, or of the main on a cue output, shows
    /// as a value that is not the one asked for.
    fn blocks(frames: usize) -> (Vec<f32>, Vec<f32>) {
        (vec![0.5; frames * 2], vec![-0.25; frames * 2])
    }

    #[test]
    fn on_outputs_three_and_four_the_cue_never_reaches_the_main() {
        let (main, cue) = blocks(8);
        let mut data = vec![9.0; 8 * 4];
        route_block(&main, &cue, &mut data, 4, CueRoute::Outs34, 0.0);
        for frame in data.as_chunks::<4>().0 {
            assert_eq!(&frame[..2], &[0.5, 0.5], "the cue reached the main outputs");
            assert_eq!(&frame[2..], &[-0.25, -0.25], "the main reached the headphones unasked");
        }
        // The cue mix is the one way the main reaches them, and only them.
        route_block(&main, &cue, &mut data, 4, CueRoute::Outs34, 1.0);
        for frame in data.as_chunks::<4>().0 {
            assert_eq!(frame, &[0.5, 0.5, 0.5, 0.5]);
        }
        // A six-output device: 5 and 6 are silent.
        let mut wide = vec![9.0; 8 * 6];
        route_block(&main, &cue, &mut wide, 6, CueRoute::Outs34, 0.0);
        assert_eq!(&wide[..6], &[0.5, 0.5, -0.25, -0.25, 0.0, 0.0]);
    }

    #[test]
    fn split_puts_the_cue_in_one_ear_and_the_main_in_the_other() {
        let (main, cue) = blocks(8);
        let mut data = vec![9.0; 16];
        // The cue mix does not apply to split: the right ear is the main.
        route_block(&main, &cue, &mut data, 2, CueRoute::Split, 1.0);
        for frame in data.as_chunks::<2>().0 {
            assert_eq!(frame, &[-0.25, 0.5]);
        }
        // Stereo content folds to mono on each side.
        let main = [1.0, 0.0, 0.0, 1.0];
        let cue = [0.0, 0.5, 0.5, 0.0];
        let mut data = [0.0; 4];
        route_block(&main, &cue, &mut data, 2, CueRoute::Split, 0.0);
        assert_eq!(data, [0.25, 0.5, 0.25, 0.5]);
    }

    #[test]
    fn off_and_routes_the_device_cannot_carry_play_the_main_as_before() {
        let (main, cue) = blocks(4);
        // Split on a four-output device would put the cue on a main
        // speaker: it plays the main as before instead.
        for (route, channels) in [(CueRoute::Off, 2), (CueRoute::Outs34, 2), (CueRoute::Split, 1), (CueRoute::Split, 4)] {
            let mut data = vec![9.0; 4 * channels];
            route_block(&main, &cue, &mut data, channels, route, 0.0);
            let mut expected = vec![9.0; 4 * channels];
            fold_stereo_into(&main, &mut expected, channels);
            assert_eq!(data, expected, "{route:?} on {channels}");
        }
    }

    #[test]
    fn the_headphones_are_held_to_full_scale() {
        let main = [0.0; 2];
        let cue = [3.0, -3.0];
        let mut data = [0.0; 4];
        route_block(&main, &cue, &mut data, 4, CueRoute::Outs34, 0.0);
        assert_eq!(&data[2..], &[1.0, -1.0]);
    }

    #[test]
    fn the_settings_round_trip_through_their_words_and_atomics() {
        for route in CueRoute::ALL {
            assert_eq!(CueRoute::from_label(route.label()), route);
            let cue = CueOut::new(route);
            assert_eq!(cue.route(), route);
        }
        assert_eq!(CueRoute::from_label("headphones 9"), CueRoute::Off);
        assert_eq!(CueRoute::Split.next(), CueRoute::Off);
        let cue = CueOut::default();
        assert_eq!(cue.mix(), 0.0, "the headphones start on the cue alone");
        cue.set_mix(2.0);
        assert_eq!(cue.mix(), 1.0);
        cue.set_mix(f32::NAN);
        assert_eq!(cue.mix(), 0.0);
    }
}
