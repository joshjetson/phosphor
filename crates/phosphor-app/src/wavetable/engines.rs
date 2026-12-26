//! What each live wavetable engine has been given, so the front end's
//! reconcile pass sends it only what has changed.
//!
//! A wavetable track's tables change by more roads than its table knob: a
//! patch stepped to, undo and redo, a session opening, a sequencer's child
//! swapped. Rather than teaching each of them to talk to the engine, the
//! pass runs after every input and asks one question per oscillator of
//! every wavetable track — is the table its panel names the one its engine
//! was last given? — and sends the difference when it is not. A table's
//! identity is its content hash, so the question costs a comparison of two
//! integers. The engine keeps the table it replaces until the next swap
//! hands it back down the retire channel, so no table the screen lets go of
//! is ever freed on the audio thread.
//!
//! The same pass hands each engine, once, the tap its modulation is
//! published into (`phosphor_plugin::modtap`); the screen keeps its own
//! handle on it and draws a modulated knob's live value from there. And it
//! sends the track's drawn LFO curves whenever they are a new set — an
//! edit, an undo, a load.

use std::collections::HashMap;
use std::sync::Arc;

use phosphor_core::mixer::MixerCommand;
use phosphor_dsp::wavetable::panel::OSCS;
use phosphor_plugin::curve::Curve;
use phosphor_plugin::modtap::ModTap;

use crate::state::{InstrumentType, TrackState};

/// What one engine was last given: each oscillator's table id, or `None`
/// where it has not been told, and the tap it publishes into, once it has
/// one.
#[derive(Debug, Default)]
struct Given {
    tables: [Option<u64>; OSCS],
    tap: Option<Arc<ModTap>>,
    /// The track's drawn curves it was last given, by handle (`None`: the
    /// defaults).
    curves: Option<Arc<[Curve]>>,
}

/// Every live wavetable engine's [`Given`], by mixer id.
#[derive(Debug, Default)]
pub struct Engines(HashMap<usize, Given>);

impl Engines {
    /// The commands that bring every wavetable engine of `tracks` in step
    /// with its panel: the tables it was not last given, and a tap where it
    /// has none. Forgets the engines no track has any more.
    pub fn reconcile(&mut self, tracks: &[TrackState], out: &mut Vec<MixerCommand>) {
        let live: Vec<usize> = tracks.iter().filter_map(|t| t.mixer_id).collect();
        self.0.retain(|id, _| live.contains(id));
        for track in tracks {
            let (Some(track_id), Some(InstrumentType::Wavetable)) = (track.mixer_id, track.instrument_type) else {
                continue;
            };
            let given = self.0.entry(track_id).or_default();
            for (osc, table) in super::user::tables_of(&track.synth_params, &track.user_tables).into_iter().enumerate() {
                if given.tables[osc] != Some(table.id()) {
                    given.tables[osc] = Some(table.id());
                    out.push(MixerCommand::SetWavetable { track_id, osc, table });
                }
            }
            if given.tap.is_none() {
                let tap = Arc::new(ModTap::new(phosphor_dsp::wavetable::TAP_SLOTS));
                given.tap = Some(Arc::clone(&tap));
                out.push(MixerCommand::SetModTap { track_id, tap });
            }
            if !super::same_handle(given.curves.as_ref(), track.lfo_curves.as_ref()) {
                given.curves = track.lfo_curves.clone();
                let curves = track.lfo_curves.clone().unwrap_or_else(phosphor_dsp::wavetable::default_curves);
                out.push(MixerCommand::SetLfoCurves { track_id, curves });
            }
        }
    }

    /// `track`'s engine has just been built and handed its tables and
    /// curves whole (`engine_build::body`), so the pass is told so rather
    /// than sending them again. It has no tap yet; the pass sends one.
    pub fn built(&mut self, track: &TrackState) {
        let (Some(track_id), Some(InstrumentType::Wavetable)) = (track.mixer_id, track.instrument_type) else { return };
        let tables = super::user::tables_of(&track.synth_params, &track.user_tables).map(|t| Some(t.id()));
        self.0.insert(track_id, Given { tables, tap: None, curves: track.lfo_curves.clone() });
    }

    /// Mixer track `track_id`'s plugin has been replaced by a fresh one,
    /// which holds its own defaults' tables and no tap: the next pass sends
    /// what the panel names, and a tap.
    pub fn forget(&mut self, track_id: usize) {
        self.0.remove(&track_id);
    }

    /// The live modulation of the wavetable synth on mixer track
    /// `track_id`, once its engine has been handed a tap.
    #[must_use]
    pub fn tap(&self, track_id: usize) -> Option<&ModTap> {
        self.0.get(&track_id)?.tap.as_deref()
    }
}
