//! Saying so when nothing can be heard.
//!
//! The silent clock ([`phosphor_core::silent_clock`]) keeps time when there
//! is no device to play through, so everything still moves — which is
//! exactly why it has to be said: a playhead crossing the screen with no
//! sound looks like a muted track, not a missing sound card.

use std::time::{Duration, Instant};

use phosphor_core::silent_clock::SilentClock;

use super::App;

/// No device opened at launch.
/// Both point at the help card rather than the web docs: the card is there
/// over SSH and on a Pi with no browser, and it names the docs page itself.
const NO_DEVICE: &str = "no sound \u{b7} no audio device found \u{b7} see help: audio tracks";
/// A device opened, then stopped calling, and the clock took over.
const STALLED: &str = "no sound \u{b7} the audio device stopped \u{b7} see help: audio tracks";
/// The stalled device came back and has the engine again.
const BACK: &str = "sound is back";

/// The least time between two "no sound" messages: a device that stalls
/// and recovers over and over keeps its indicator honest without the
/// bottom bar repeating itself.
const QUIET: Duration = Duration::from_secs(10);

/// What keeps time when no device does, and what has been said about it.
pub(crate) struct SoundWatch {
    clock: Option<SilentClock>,
    /// Sound was asked for: not `--no-audio`, where silence is the point
    /// and nothing is said.
    expected: bool,
    /// A device stream was started, so silence means it stopped.
    device: bool,
    /// Silent as of the last look.
    was_silent: bool,
    /// When the last "no sound" message went to the bottom bar.
    said_at: Option<Instant>,
    /// The last thing said was a "no sound" message, not yet answered.
    said_silence: bool,
}

impl SoundWatch {
    pub(crate) fn new(clock: Option<SilentClock>, expected: bool, device: bool) -> Self {
        Self { clock, expected, device, was_silent: false, said_at: None, said_silence: false }
    }

    /// Sound was asked for: a run without `--no-audio`.
    pub(crate) fn expected(&self) -> bool {
        self.expected
    }

    /// Sound was expected and the clock, not a device, is keeping time.
    fn is_silent(&self) -> bool {
        self.expected && self.clock.as_ref().is_some_and(SilentClock::is_silent)
    }

    /// What to say, if anything, now that silence is `silent` at `now`.
    fn change(&mut self, silent: bool, now: Instant) -> Option<&'static str> {
        if silent == self.was_silent {
            return None;
        }
        self.was_silent = silent;
        if !silent {
            // Always answered when a "no sound" was the last thing said, so
            // that message never outstays the SILENT tag it explained.
            return std::mem::take(&mut self.said_silence).then_some(BACK);
        }
        if self.said_at.is_some_and(|at| now.saturating_duration_since(at) < QUIET) {
            return None;
        }
        self.said_at = Some(now);
        self.said_silence = true;
        Some(if self.device { STALLED } else { NO_DEVICE })
    }
}

impl App {
    /// Once a frame: the transport's silent flag, and a message when it
    /// changes.
    pub(crate) fn poll_sound(&mut self) {
        let silent = self.sound.is_silent();
        self.nav.audio_silent = silent;
        if let Some(words) = self.sound.change(silent, Instant::now()) {
            self.flash(words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every message fits the smallest supported terminal.
    #[test]
    fn the_messages_fit_sixty_columns() {
        for words in [NO_DEVICE, STALLED, BACK] {
            assert!(words.chars().count() <= 60, "{words}");
        }
    }

    /// No device at launch says so once, and says where to look.
    #[test]
    fn no_device_is_said_once() {
        let mut watch = SoundWatch::new(None, true, false);
        let t0 = Instant::now();
        assert_eq!(watch.change(true, t0), Some(NO_DEVICE));
        assert_eq!(watch.change(true, t0 + Duration::from_secs(1)), None);
    }

    /// A stall is reported no more than once every ten seconds however
    /// often the device sputters, and every stall that was reported is
    /// answered when the sound returns — never one that was not.
    #[test]
    fn a_sputtering_device_is_not_repeated() {
        let mut watch = SoundWatch::new(None, true, true);
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        assert_eq!(watch.change(false, at(0)), None);
        assert_eq!(watch.change(true, at(1)), Some(STALLED));
        assert_eq!(watch.change(false, at(3)), Some(BACK));
        assert_eq!(watch.change(true, at(5)), None);
        assert_eq!(watch.change(false, at(7)), None);
        assert_eq!(watch.change(true, at(12)), Some(STALLED));
        assert_eq!(watch.change(false, at(13)), Some(BACK));
    }

    /// A test app has no clock and is never silent.
    #[test]
    fn no_clock_is_never_silent() {
        assert!(!SoundWatch::new(None, true, false).is_silent());
    }
}
