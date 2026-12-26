//! App methods: the tables each wavetable synth's engine plays.
//!
//! # The reconcile pass
//!
//! A wavetable track's tables change by more roads than its table knob: a
//! patch stepped to, undo and redo, a session opening, a sequencer's child
//! swapped. Rather than teaching each of them to talk to the engine,
//! [`App::reconcile_wavetables`] runs after every input and asks one
//! question per oscillator of every wavetable track — is the table its
//! panel names the one its engine was last given? — and sends the
//! difference when it is not. A table's identity is its content hash, so
//! the question costs a comparison of two integers.
//!
//! The engine keeps the table it replaces until the next swap hands it
//! back down the retire channel, so no table the screen lets go of is ever
//! freed on the audio thread.

use super::*;

use phosphor_core::mixer::MixerCommand;
use phosphor_dsp::wavetable::panel::OSCS;

/// What a wavetable engine was last given: each oscillator's table id, or
/// `None` where it has not been told.
pub(crate) type EngineTables = [Option<u64>; OSCS];

impl App {
    /// Send each wavetable engine the tables its track's panel names, where
    /// they are not the ones it was last given — see the module notes.
    pub(crate) fn reconcile_wavetables(&mut self) {
        let live: Vec<usize> = self.nav.tracks.iter().filter_map(|t| t.mixer_id).collect();
        self.tables_in_engine.retain(|id, _| live.contains(id));
        for track in &self.nav.tracks {
            let (Some(track_id), Some(InstrumentType::Wavetable)) = (track.mixer_id, track.instrument_type) else {
                continue;
            };
            let given = self.tables_in_engine.entry(track_id).or_default();
            for (osc, table) in phosphor_app::wavetable::tables(&track.synth_params).into_iter().enumerate() {
                if given[osc] != Some(table.id()) {
                    given[osc] = Some(table.id());
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetWavetable { track_id, osc, table });
                }
            }
        }
    }

    /// A track's engine has just been built and handed its tables whole
    /// (`engine_build::body`), so the reconcile pass is told so rather than
    /// sending them again.
    pub(crate) fn note_tables_in_engine(&mut self, track_index: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let (Some(track_id), Some(InstrumentType::Wavetable)) = (track.mixer_id, track.instrument_type) else { return };
        let ids = phosphor_app::wavetable::tables(&track.synth_params).map(|t| Some(t.id()));
        self.tables_in_engine.insert(track_id, ids);
    }

    /// A track's plugin has been replaced by a fresh one, which holds its
    /// own defaults' tables — the next reconcile pass sends what the panel
    /// names.
    pub(crate) fn forget_engine_tables(&mut self, track_id: usize) {
        self.tables_in_engine.remove(&track_id);
    }
}
