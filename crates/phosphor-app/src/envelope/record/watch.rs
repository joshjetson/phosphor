//! What the recorder sees of every control a lane can draw, on every
//! track, while a run is on: the setting each had when it last looked.
//!
//! The follow's override watch only looks at controls that already carry a
//! lane. A recording has to see a turn of any of them — a knob with no lane
//! yet is the usual case — by whatever road it came: a key, the mouse, a
//! learned knob, the Deck, the mixer. So the recorder keeps each track's
//! settings as plain numbers, laid out as the track lays them out, and
//! compares them in place: no allocation, a few hundred numbers a look.
//!
//! **Not a turn:** a change while the recorder was not looking at the same
//! track — another instrument, effects added or moved (the layout differs),
//! or a sound recalled or an undo (the lanes' seen stamp moved, see
//! [`crate::envelope::Lanes::forget_seen`]). The recorder takes what it sees
//! afresh, as the override watch forgets what its lanes saw.

use std::collections::HashMap;

use phosphor_core::fx::ReturnSlot;
use phosphor_core::modulation::Target;

use super::super::Param;
use crate::state::{FxType, InstrumentType, TrackState};

/// One track's settings as last seen.
#[derive(Debug, Default)]
struct TrackSeen {
    stamp: u64,
    instrument: Option<InstrumentType>,
    synth: Vec<f32>,
    fx: Vec<(FxType, Vec<f32>)>,
    volume: f32,
    pan: f32,
    sends: Vec<f32>,
    muted: bool,
}

impl TrackSeen {
    /// Whether `track` is laid out as this was seen: the same instrument,
    /// the same effects in the same places, nothing recalled since.
    fn same_layout(&self, track: &TrackState) -> bool {
        self.stamp == track.automation.seen_stamp()
            && self.instrument == track.instrument_type
            && self.synth.len() == track.synth_params.len()
            && self.fx.len() == track.fx_chain.len()
            && self.fx.iter().zip(&track.fx_chain).all(|((kind, params), fx)| *kind == fx.fx_type && params.len() == fx.params.len())
    }

    /// Take `track`'s settings, in place where the layout is the same.
    fn take(&mut self, track: &TrackState) {
        self.stamp = track.automation.seen_stamp();
        self.instrument = track.instrument_type;
        self.synth.clone_from(&track.synth_params);
        self.fx.truncate(track.fx_chain.len());
        for (slot, fx) in track.fx_chain.iter().enumerate() {
            match self.fx.get_mut(slot) {
                Some((kind, params)) => {
                    *kind = fx.fx_type;
                    params.clone_from(&fx.params);
                }
                None => self.fx.push((fx.fx_type, fx.params.clone())),
            }
        }
        self.volume = track.volume;
        self.pan = track.pan;
        self.sends.clear();
        self.sends.extend(ReturnSlot::all().map(|slot| track.send(slot)));
        self.muted = track.muted;
    }

    /// Every control of `track` whose setting differs from what was seen,
    /// with the setting seen and the one there now.
    fn changes(&self, track: &TrackState, out: &mut Vec<(Param, f32, f32)>) {
        let mut differs = |param: Param, was: f32, now: f32| {
            if was.to_bits() != now.to_bits() {
                out.push((param, was, now));
            }
        };
        differs(Param::Control(Target::Volume), self.volume, track.volume);
        differs(Param::Control(Target::Pan), self.pan, track.pan);
        for (slot, &was) in ReturnSlot::all().zip(&self.sends) {
            differs(Param::Control(Target::Send(slot)), was, track.send(slot));
        }
        differs(Param::Mute, f32::from(u8::from(self.muted)), f32::from(u8::from(track.muted)));
        for (param, (&was, &now)) in self.synth.iter().zip(&track.synth_params).enumerate() {
            differs(Param::Control(Target::Instrument(param)), was, now);
        }
        for (slot, ((_, seen), fx)) in self.fx.iter().zip(&track.fx_chain).enumerate() {
            for (param, (&was, &now)) in seen.iter().zip(&fx.params).enumerate() {
                differs(Param::Control(Target::Effect { slot, param }), was, now);
            }
        }
    }
}

/// Every track's settings as last seen, by mixer id.
#[derive(Debug, Default)]
pub(super) struct Seen {
    tracks: HashMap<usize, TrackSeen>,
}

impl Seen {
    /// The controls of `track` (mixer id `id`) turned since the last look,
    /// into `out`. None the first time, or when the layout changed or a
    /// sound was recalled: those are taken as they are.
    pub(super) fn changes(&mut self, id: usize, track: &TrackState, out: &mut Vec<(Param, f32, f32)>) {
        if let Some(seen) = self.tracks.get(&id).filter(|seen| seen.same_layout(track)) {
            seen.changes(track, out);
        }
    }

    /// What `track` is set to now, as the next look's starting place.
    pub(super) fn take(&mut self, id: usize, track: &TrackState) {
        self.tracks.entry(id).or_default().take(track);
    }

    /// Nothing seen: the next look takes every track afresh.
    pub(super) fn forget(&mut self) {
        self.tracks.clear();
    }
}
