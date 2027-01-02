//! The take editor's sound: a recorded voice heard as the notes it sang,
//! and sung again with those notes moved.
//!
//! Two offline functions, each a pure function of its arguments, so the
//! same take and the same edits give the same samples on any thread —
//! what lets an export equal what played:
//!
//! - [`analyse`] hears a recording's pitch hop by hop with the whole take
//!   as look-ahead (see `pitch::offline`) and cuts it into notes
//!   ([`notes`]). A take that plays chords has no one pitch to hear: it is
//!   said so ([`Analysis::chords`]), and can only be moved whole.
//! - [`render`] sings the take again, each edited note moved by its
//!   [`Edit`]: its centre by so many cents, its drift and vibrato kept or
//!   flattened, its formant kept or moved. Only the stretches round an
//!   edited note are touched; every other frame is the take's own, to the
//!   bit. Breaths and consonants inside a note are never shifted — a
//!   pitched "s" is heard at once.
//!
//! The grains of `psola` move a voice's notes with their formants kept,
//! finely and cheaply, at any distance; the `spectral` vocoder moves a
//! take of chords whole. See [`Engine`] for the numbers behind the rule.

mod chords;
mod notes;
mod psola;
mod render;
mod spectral;
#[cfg(test)]
mod tests;

use phosphor_plugin::sample::SamplePcm;

pub use crate::pitch::offline::Contour;
pub use notes::{centre_between, midi_of, Detected};
pub use render::render;

/// What a take holds, heard once.
#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    /// Its pitch hop by hop.
    pub contour: Contour,
    /// The notes it sang, in order; none for a take of chords.
    pub notes: Vec<Detected>,
    /// Whether it plays chords: the pitch heard is mostly a note that does
    /// not sound, as a chord's common root does not (see `chords`) — or it
    /// sounds and holds no note a voice sings. Either way it can only be
    /// moved whole.
    pub chords: bool,
}

/// How one note is sung again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edit {
    /// The note's frames and the pitch it is sung round, as found.
    pub start: u64,
    pub end: u64,
    pub centre: f64,
    /// How far its centre moves, cents.
    pub cents: f64,
    /// How much of its drift and vibrato round the centre is kept: 1 as
    /// sung, 0 flat.
    pub drift: f64,
    /// Whether its formants stay where they were sung.
    pub formant: bool,
}

impl Edit {
    /// Whether it changes anything.
    #[must_use]
    pub fn is_edit(&self) -> bool {
        self.cents != 0.0 || self.drift != 1.0
    }
}

/// Which way a take is sung again.
///
/// Measured (the tests' `notes_moved_land_in_tune_with_their_formants_kept`)
/// on a man's and a woman's voice moved ±1 to ±12 semitones: both engines
/// land within 2 cents; the grains keep the formants within 1.1–1.6 dB of
/// the voice sung there (man) and 1.7–2.4 dB (woman) at every distance,
/// the vocoder 0.8–3.5 dB — a little closer within three semitones, further
/// at an octave — for twenty times the work (2 % of the take's length
/// against 0.1 %) and a vocoder's phasiness on a voice. So a voice is moved
/// by the grains, and the vocoder moves what grains cannot: chords, which
/// have no period to cut at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// Two-period grains laid at the new period: formants kept by nature,
    /// or squeezed with the pitch when the formant is to move.
    Grains,
    /// The phase vocoder with the envelope put back.
    Spectral,
}

impl Engine {
    /// The engine for a take of chords, or of a voice.
    #[must_use]
    pub fn for_take(chords: bool) -> Self {
        if chords { Self::Spectral } else { Self::Grains }
    }
}

/// How long a take must sound, seconds, to be moved whole when it holds
/// no notes.
const SOUNDS_S: f64 = 0.5;

/// `pcm` heard as a voice: its contour and its notes. `keep_going` hears
/// the fraction done and answers `false` to stop, and the answer is then
/// `None`. Offline.
#[must_use]
pub fn analyse(pcm: &SamplePcm, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<Analysis> {
    let mono = mono(pcm);
    let contour = crate::pitch::offline::contour(&mono, f64::from(pcm.sample_rate.max(1.0)), keep_going)?;
    let chords = chords::chords(&mono, &contour);
    let notes = if chords { Vec::new() } else { notes::notes(&contour) };
    // A take that sounds and holds no note a voice sings — a chord too
    // dense to have a root, a wash — can still be moved whole.
    let loud = contour.loud.iter().filter(|&&l| l).count() as f64 * contour.hop as f64 / contour.rate;
    let chords = chords || (notes.is_empty() && loud >= SOUNDS_S);
    Some(Analysis { contour, notes, chords })
}

/// The channels of `pcm` summed to one, as the pitch is heard.
fn mono(pcm: &SamplePcm) -> Vec<f32> {
    let channels = usize::from(pcm.channels.max(1));
    pcm.data.chunks(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32).collect()
}

/// `x` at a fractional frame, silence off either end.
fn hermite(x: &[f32], at: f64) -> f64 {
    let i = at.floor() as isize;
    let get = |k: isize| usize::try_from(i + k).ok().and_then(|j| x.get(j)).map_or(0.0, |&v| f64::from(v));
    crate::resample::hermite(get(-1), get(0), get(1), get(2), at - i as f64)
}

/// The ratio a render moves the voice by and how much of its formant it
/// keeps, frame by frame: made a hop at a time, read between the hops.
pub(crate) struct Curve {
    hop: f64,
    /// The ratio's log2, and the formant kept (1) or moved (0), a hop each.
    log_ratio: Vec<f64>,
    keep: Vec<f64>,
}

impl Curve {
    /// The ratio and the formant kept at `frame`.
    pub fn at(&self, frame: f64) -> (f64, f64) {
        let last = self.log_ratio.len().saturating_sub(1);
        let h = (frame / self.hop).clamp(0.0, last as f64);
        let i = (h.floor() as usize).min(last);
        let j = (i + 1).min(last);
        let w = h - i as f64;
        let lerp = |v: &[f64]| v.get(i).map_or(0.0, |&a| a + (v.get(j).copied().unwrap_or(a) - a) * w);
        (lerp(&self.log_ratio).exp2(), lerp(&self.keep))
    }
}
