//! What a voice reads beside its own state, a stretch at a time: the panel
//! and its plan, the tables, the limits the session's rate sets, and where
//! the song and the performance controls are. The instrument hands one to
//! every voice it ticks or renders ([`super::WavetableSynth`]'s `split`).

use phosphor_plugin::curve::Curve;
use phosphor_plugin::wavetable::Wavetable;

use super::lfo::Song;
use super::matrix::Plan;
use super::panel::{OSCS, PARAM_COUNT};

pub(crate) struct Context<'a> {
    pub panel: &'a [f32; PARAM_COUNT],
    pub plan: &'a Plan,
    pub tables: [&'a Wavetable; OSCS],
    /// The sub's shapes: factory "Basic Shapes".
    pub shapes: &'a Wavetable,
    pub sample_rate: f64,
    /// The highest a partial may reach at the session's rate.
    pub limit: f64,
    /// A warped oscillator's DC blocker's pole at the session's rate.
    pub dc_pole: f64,
    pub song: Song,
    /// The bend lever, −1..1, and what it bends by, in semitones.
    pub lever: f32,
    pub bend: f64,
    pub wheel: f32,
    /// The channel's pressure, 0..1: what a key with none of its own reads.
    pub pressure: f32,
    /// Each oscillator's swapped-out table while it fades, and its share
    /// of the sound at the end of this tick.
    pub before: [Option<(&'a Wavetable, f32)>; OSCS],
    /// Each LFO's drawn curve, what its custom shape plays: one an LFO,
    /// which the instrument holds it to when they arrive.
    pub curves: &'a [Curve],
}
