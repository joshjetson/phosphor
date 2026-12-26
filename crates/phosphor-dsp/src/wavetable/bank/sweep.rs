//! FX: sounds that are not notes.

use super::Recipe;
use crate::wavetable::curves::volume_knob;
use crate::wavetable::filter::Kind;
use crate::wavetable::lfo::{Mode, Shape};
use crate::wavetable::matrix::Source;
use crate::wavetable::panel::*;

/// A whole note.
const WHOLE: usize = 3;

pub(super) const PATCHES: &[Recipe] = &[("Noise Sweep", |p| {
    p.switch(osc_param(0, osc::ON), false);
    p.switch(P_NOISE_ON, true).set(P_NOISE_LEVEL, 1.0);
    // A band of noise is a small part of all of it: the patch's own volume
    // makes it up, so it stands as loud as the notes beside it.
    p.filter(Kind::Bp12).cutoff(800.0).set(filter_param(0, filt::RES), 0.45).set(P_VOLUME, volume_knob(6.0));
    p.env(0, [0.5, 1.0, 1.0, 1.5]);
    p.lfo(0, Shape::Sine, Some(WHOLE), Mode::Free);
    p.route(Source::Lfo1, filter_param(0, filt::CUTOFF), 0.45);
})];
