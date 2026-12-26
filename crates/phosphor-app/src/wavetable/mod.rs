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
pub mod gesture;
pub mod routing;
pub mod routings_list;
pub mod saved;
#[cfg(test)]
pub(crate) mod testing;

use std::sync::Arc;

use phosphor_core::mixer::MixerCommand;
use phosphor_dsp::wavetable::factory_tables;
use phosphor_dsp::wavetable::panel::OSCS;
use phosphor_plugin::curve::Curve;
use phosphor_plugin::wavetable::Wavetable;
use phosphor_plugin::Plugin;

/// Every oscillator's table on a wavetable panel `params`, in order. Builds
/// one no track has asked for yet, so never call it from the audio thread.
#[must_use]
pub fn tables(params: &[f32]) -> [Arc<Wavetable>; OSCS] {
    factory_tables(params)
}

/// The commands that give a mixer's wavetable track `track_id` its tables
/// and its drawn LFO curves, where it has any: what
/// [`crate::engine_build::body`] sends after the panel, so a render plays
/// the curves playback does.
pub fn deliver(track_id: usize, params: &[f32], curves: Option<&Arc<[Curve]>>, out: &mut Vec<MixerCommand>) {
    out.extend(tables(params).into_iter().enumerate().map(|(osc, table)| MixerCommand::SetWavetable { track_id, osc, table }));
    if let Some(curves) = curves {
        out.push(MixerCommand::SetLfoCurves { track_id, curves: Arc::clone(curves) });
    }
}

/// Whether two tracks' drawn curves are the same set: by handle, since
/// every edit makes a new one. `None` is the defaults.
#[must_use]
pub fn same_curves(a: Option<&Arc<[Curve]>>, b: Option<&Arc<[Curve]>>) -> bool {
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
