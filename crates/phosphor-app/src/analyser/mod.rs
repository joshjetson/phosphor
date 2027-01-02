//! The signal passing through the effect whose panel is open: its
//! spectrum going in and coming out, and its level either side — what an
//! EQ's curve is doing to the sound, seen as it plays, the way Pro-Q and EQ
//! Eight show it behind theirs.
//!
//! The audio thread's whole share is a copy of the slot's input and output
//! into two rings, for that one slot and only while its panel is open (see
//! `phosphor_core::fx::tap`). Everything else is here, on the screen's
//! thread, and bounded a frame: what came is read up to [`MOST_FRAMES`] a
//! side, and the two spectra are worked out at most once every
//! [`READ_MS`].
//!
//! How it reads, after the analysers players know:
//!
//! - **4096 points under a Hann window**, in [`BANDS`] bands spaced evenly
//!   by octave from 20 Hz to 20 kHz — the EQ curve's own axis, so a band
//!   of the spectrum sits under the same stretch of the curve.
//! - **Tilted 4.5 dB an octave about 1 kHz**, as Pro-Q tilts its analyser:
//!   a mix falls about that fast, and untilted it is a slope down to the
//!   right with the top end lost in the floor.
//! - **Up at once, down at [`RELEASE_DB_PER_S`]**, in decibels, so a peak
//!   is seen the frame it comes and the picture settles rather than
//!   flickers — and so the output of a 6 dB boost reads exactly 6 dB over
//!   its input.
//! - **Silence falls to the floor and then rests**: [`Analyser::moving`]
//!   is how the screen knows to stop drawing.

mod aim;
mod side;
#[cfg(test)]
mod tests;

use phosphor_core::fx::tap::{fx_tap, FxTap, TapAt};
use phosphor_core::record_tap::TapKeep;
use phosphor_dsp::spectrum::{band_centre, Spectrum, SILENT_DB};

use side::Side;

/// Bands across the picture: a twentieth of an octave each, finer than the
/// widest EQ curve draws dots.
pub const BANDS: usize = 192;

/// The picture's frequency axis, the EQ curve's.
pub const RANGE: (f32, f32) = (20.0, 20_000.0);

/// Samples a spectrum is read from: 85 ms at 48 kHz, fine enough to part
/// the low notes of a bass line.
pub const FFT_LEN: usize = 4096;

/// The bottom of the picture, and its top, in tilted dBFS: 90 dB of range.
pub const FLOOR_DB: f32 = -90.0;
pub const TOP_DB: f32 = 0.0;

/// The quietest level a meter of the signal is drawn to: below it a
/// meter is empty.
pub const LEVEL_FLOOR_DB: f32 = -60.0;

/// The analyser's tilt, about 1 kHz.
pub const TILT_DB_PER_OCT: f32 = 4.5;

/// How fast a band falls once its sound has gone.
pub const RELEASE_DB_PER_S: f32 = 30.0;

/// How often a spectrum is read: about thirty times a second.
pub const READ_MS: u64 = 33;

/// The most frames read a side a frame, and what each ring holds: four
/// spectra's worth, a third of a second at 48 kHz, longer than the screen
/// waits at rest. More waiting means the screen stalled, and the oldest
/// are let go.
pub const MOST_FRAMES: usize = 16_384;

/// The preference the view is kept under.
pub const VIEW_PREF: &str = "fx_analyser";

/// What an effect's panel shows of the signal: in and out, out alone, or
/// nothing. One choice for every panel, kept for the next run. `i` steps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    InAndOut,
    Out,
    Off,
}

impl View {
    /// The next view, round the three.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::InAndOut => Self::Out,
            Self::Out => Self::Off,
            Self::Off => Self::InAndOut,
        }
    }

    /// Whether the signal is shown at all.
    #[must_use]
    pub const fn on(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Whether what goes in is shown beside what comes out.
    #[must_use]
    pub const fn shows_in(self) -> bool {
        matches!(self, Self::InAndOut)
    }

    /// What `i` says it switched to.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::InAndOut => "signal: in (dim) and out \u{00b7} i for out alone",
            Self::Out => "signal: out alone \u{00b7} i turns it off",
            Self::Off => "signal off \u{00b7} i shows it again",
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::InAndOut => "in_out",
            Self::Out => "out",
            Self::Off => "off",
        }
    }

    /// The preference as saved.
    #[must_use]
    pub fn to_pref(self) -> serde_json::Value {
        self.key().into()
    }

    /// The preference as read; a word this build does not know is the
    /// default, so a newer build's choice never stops an older one.
    #[must_use]
    pub fn from_pref(value: Option<&serde_json::Value>) -> Self {
        let word = value.and_then(serde_json::Value::as_str);
        [Self::InAndOut, Self::Out, Self::Off].into_iter().find(|v| Some(v.key()) == word).unwrap_or_default()
    }
}

/// Where the analyser listens: effect `slot` of the chain `at` — a
/// strip's, a playground circle's or a Dream layer's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aim {
    pub at: TapAt,
    pub slot: usize,
}

/// Which side of the effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    In,
    Out,
}

/// The reading of one effect's signal.
pub struct Analyser {
    aim: Aim,
    input: Side,
    output: Side,
    spectrum: Spectrum,
    /// Each band's lift, [`TILT_DB_PER_OCT`] an octave from 1 kHz.
    tilt: Box<[f32; BANDS]>,
    chunk: Box<[f32]>,
    last_read_ms: Option<u64>,
}

impl std::fmt::Debug for Analyser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Analyser").field("aim", &self.aim).finish_non_exhaustive()
    }
}

impl Analyser {
    /// An analyser for `aim` at `sample_rate`; the mixer's end of its tap,
    /// and what the screen must keep of the tap's rings while the mixer
    /// holds them. Built here, off the audio thread, every buffer with it;
    /// the rings hold what a frame reads at most, a few spectra's worth.
    #[must_use]
    pub fn open(aim: Aim, sample_rate: u32) -> (Self, Box<FxTap>, [TapKeep; 2]) {
        let (tap, reader, keep) = fx_tap(aim.slot, MOST_FRAMES);
        let tilt = Box::new(std::array::from_fn(|b| TILT_DB_PER_OCT * (band_centre(b, BANDS, RANGE) / 1000.0).log2()));
        let analyser = Self {
            aim,
            input: Side::new(reader.pre),
            output: Side::new(reader.post),
            spectrum: Spectrum::with(sample_rate, FFT_LEN, RANGE, BANDS),
            tilt,
            chunk: vec![0.0; 2048].into_boxed_slice(),
            last_read_ms: None,
        };
        (analyser, tap, keep)
    }

    /// Where it listens.
    #[must_use]
    pub const fn aim(&self) -> Aim {
        self.aim
    }

    /// Read what came since the last frame, and new spectra when they are
    /// due. Bounded: [`MOST_FRAMES`] a side, two spectra.
    pub fn update(&mut self, now_ms: u64) {
        self.input.take(&mut self.chunk, MOST_FRAMES);
        self.output.take(&mut self.chunk, MOST_FRAMES);
        let dt = match self.last_read_ms {
            Some(last) if now_ms.saturating_sub(last) < READ_MS => return,
            Some(last) => now_ms.saturating_sub(last),
            None => READ_MS,
        };
        self.last_read_ms = Some(now_ms);
        let dt = dt.min(1_000) as f32;
        self.input.read(&mut self.spectrum, &self.tilt, dt);
        self.output.read(&mut self.spectrum, &self.tilt, dt);
    }

    /// Whether the picture is still moving: something above its floor,
    /// falling or played. Silence that has fallen all the way is still.
    #[must_use]
    pub fn moving(&self) -> bool {
        self.input.showing() || self.output.showing()
    }

    fn side(&self, which: Which) -> &Side {
        match which {
            Which::In => &self.input,
            Which::Out => &self.output,
        }
    }

    /// Band `band`'s level as shown, in tilted dBFS.
    #[must_use]
    pub fn band_db(&self, which: Which, band: usize) -> f32 {
        self.side(which).shown.get(band).copied().unwrap_or(SILENT_DB)
    }

    /// The level as shown at `t`, 0 to 1 across [`RANGE`] by octave, read
    /// between the two bands either side.
    #[must_use]
    pub fn db_at(&self, which: Which, t: f64) -> f32 {
        let at = (t.clamp(0.0, 1.0) * BANDS as f64 - 0.5).clamp(0.0, (BANDS - 1) as f64);
        let (i, frac) = (at.floor() as usize, (at - at.floor()) as f32);
        let shown = &self.side(which).shown;
        let next = shown[(i + 1).min(BANDS - 1)];
        shown[i] + (next - shown[i]) * frac
    }

    /// How high the picture stands at `t`, 0 at [`FLOOR_DB`] to 1 at
    /// [`TOP_DB`] — `None` at the floor, where nothing is drawn.
    #[must_use]
    pub fn height_at(&self, which: Which, t: f64) -> Option<f64> {
        let db = self.db_at(which, t);
        (db > FLOOR_DB).then(|| f64::from(((db - FLOOR_DB) / (TOP_DB - FLOOR_DB)).clamp(0.0, 1.0)))
    }

    /// The side's peak level as shown, in dBFS, with a meter's fall.
    #[must_use]
    pub fn level_db(&self, which: Which) -> f32 {
        self.side(which).level_db
    }
}
