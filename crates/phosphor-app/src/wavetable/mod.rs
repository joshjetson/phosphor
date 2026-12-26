//! The wavetable synth's tables, on this side of the audio thread: which
//! table each oscillator of a panel plays, and the one road a table takes to
//! an engine.
//!
//! The synth never builds or picks a table itself. Its table selector is
//! the panel's record of which factory table the player chose; the table
//! is built here (the first time any track asks for it, then shared) and
//! handed over built. Every place a synth is made from a panel hands it its
//! tables through here: [`deliver`] for a mixer being built — a session
//! load, an undo's rebuild, a render, a freeze — and [`equip`] for a synth
//! built on this thread and given away whole, as a sampler's child is. A
//! live engine whose panel moves is kept in step by the front end's
//! reconcile pass, through [`engines`].

pub mod curve_edit;
pub mod engines;
pub mod files;
pub mod gesture;
pub mod routing;
pub mod routings_list;
pub mod import_job;
pub mod saved;
pub mod table_cache;
pub mod table_edit;
pub mod user;
#[cfg(test)]
pub(crate) mod testing;

use std::sync::Arc;

use phosphor_core::mixer::MixerCommand;
use phosphor_dsp::wavetable::factory_tables;
use phosphor_dsp::wavetable::panel::OSCS;

use crate::state::TrackState;
use phosphor_plugin::wavetable::Wavetable;
use phosphor_plugin::Plugin;

/// Every oscillator's table on a wavetable panel `params`, in order. Builds
/// one no track has asked for yet, so never call it from the audio thread.
#[must_use]
pub fn tables(params: &[f32]) -> [Arc<Wavetable>; OSCS] {
    factory_tables(params)
}

/// The commands that give `track`'s wavetable synth, mixer track
/// `track_id`, its tables — its own where it has them — and its drawn LFO
/// curves: what [`crate::engine_build::body`] sends after the panel, so a
/// render plays what playback plays.
pub fn deliver(track_id: usize, track: &TrackState, out: &mut Vec<MixerCommand>) {
    let tables = user::tables_of(&track.synth_params, &track.user_tables);
    out.extend(tables.into_iter().enumerate().map(|(osc, table)| MixerCommand::SetWavetable { track_id, osc, table }));
    if let Some(curves) = track.lfo_curves.as_ref() {
        out.push(MixerCommand::SetLfoCurves { track_id, curves: Arc::clone(curves) });
    }
}

/// Whether two of a track's shared things — drawn curves, a user table —
/// are the same: by handle, since every edit makes a new one, and two
/// nones alike.
#[must_use]
pub fn same_handle<T: ?Sized>(a: Option<&Arc<T>>, b: Option<&Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// Give a wavetable synth built on this thread its tables directly. What
/// it hands back is dropped here, on this thread.
pub fn equip(plugin: &mut dyn Plugin, params: &[f32]) {
    for (osc, table) in tables(params).into_iter().enumerate() {
        drop(plugin.set_wavetable(osc, table));
    }
}

#[cfg(test)]
mod tests;
