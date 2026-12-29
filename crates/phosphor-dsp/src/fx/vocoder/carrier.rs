//! The carriers the vocoder makes itself, so a mic on an audio track
//! talks without any keys at all.
//!
//! * `noise` — white noise: the whisper.
//! * `robot` — a saw with a little narrow pulse for bite, band-limited
//!   with no aliasing at all (see [`crate::blit`]), on the `note`.
//! * `follow` — the same, on the voice's own pitch: YIN every 5 ms
//!   ([`crate::pitch_detect`]), the last confident pitch held through a
//!   breath, a 20 ms glide between pitches.
//! * `tuned` — `follow` snapped to the nearest semitone: the sung robot.
//!
//! Each sits at about −18 dBFS RMS, a patch gain-staged as the house's
//! instruments are (peaks near −12 dBFS), so the vocoder is about as loud
//! on its own carrier as on a synth (measured over every sound: within
//! 2 dB of `plain` on such a saw chord). The detector costs
//! a pitch only while a following carrier is chosen.

use crate::blit::BlitOsc;
use crate::noise::Noise;
use crate::pitch_detect::PitchDetector;

use super::params::Carrier;

/// The carriers' level: −18 dBFS RMS for the saw and for the noise.
const LEVEL: f64 = 0.2;

/// How much of the narrow pulse is in the robot.
const PULSE: f64 = 0.1;

/// The glide between pitches, seconds.
const GLIDE_S: f64 = 0.020;

/// The built-in carriers at one rate.
#[derive(Debug, Clone)]
pub(super) struct BuiltIn {
    noise: Noise,
    osc: BlitOsc,
    detector: PitchDetector,
    /// The pitch being sung, as log2 of hertz, and its glide coefficient.
    pitch: f64,
    glide: f64,
}

impl BuiltIn {
    pub(super) fn new(fs: f64) -> Self {
        Self {
            noise: Noise::new(0x5eed),
            osc: BlitOsc::new(fs),
            detector: PitchDetector::new(fs),
            pitch: note_hz(48.0).log2(),
            glide: f64::from(super::follow::one_pole(GLIDE_S, fs)),
        }
    }

    pub(super) fn reset(&mut self) {
        self.noise = Noise::new(0x5eed);
        self.osc.reset();
        self.detector.reset();
    }

    /// One sample of `kind` on `note` (a MIDI note), hearing `voice`.
    #[inline]
    pub(super) fn tick(&mut self, kind: Carrier, note: f64, voice: f64) -> f64 {
        match kind {
            Carrier::Track => 0.0,
            Carrier::Noise => LEVEL * self.noise.tick(),
            Carrier::Robot => self.sing(note_hz(note).log2()),
            Carrier::Follow | Carrier::Tuned => {
                self.detector.push(voice);
                let heard = self.detector.pitch().unwrap_or_else(|| note_hz(note));
                let target = if kind == Carrier::Tuned { note_hz(hz_note(heard).round()) } else { heard };
                self.sing(target.log2())
            }
        }
    }

    /// The saw and pulse, gliding to `target` (log2 hertz).
    #[inline]
    fn sing(&mut self, target: f64) -> f64 {
        self.pitch += self.glide * (target - self.pitch);
        let (saw, pulse) = self.osc.tick(self.pitch.exp2());
        LEVEL * (saw + PULSE * pulse)
    }

    /// The pitch the following carrier last heard, hertz.
    pub(super) fn heard(&self) -> Option<f64> {
        self.detector.pitch()
    }
}

/// A MIDI note's frequency; A4 (69) at 440 Hz, middle C (60) is C4.
#[must_use]
pub(super) fn note_hz(note: f64) -> f64 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

/// The MIDI note at `hz`.
fn hz_note(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}
