//! How late each path through the mix is, for the engine's delay
//! compensation (`phosphor_core::mixer::compensation`).
//!
//! Only a hosted plugin delays anything — every built-in is held to zero by
//! its own tests — so a path's latency is the latency of the live plugins
//! on it: the instrument, and every insert that is not bypassed (a bypassed
//! slot is not run, so its delay is not on the path). Read from the
//! plugins' homes by their keys, the same lookup the panel draws from.

use phosphor_core::mixer::{Latencies, TrackLatency};
use phosphor_core::project::TrackKind;

use super::{host, PluginSlot};
use crate::state::{FxInstance, TrackState};

/// Samples of delay on one path: the plugin instrument behind
/// `instrument`, then each slot of `chain` with the live key beside it.
#[must_use]
pub fn path(instrument: Option<u64>, chain: &[FxInstance], keys: impl IntoIterator<Item = Option<u64>>) -> usize {
    let of = |key| of_key(key) as usize;
    of(instrument) + chain.iter().zip(keys).filter(|(slot, _)| !slot.bypass).map(|(_, key)| of(key)).sum::<usize>()
}

/// Samples of delay the live plugin behind `key` reported: zero for no
/// plugin, or one not loaded on this thread.
#[must_use]
pub fn of_key(key: Option<u64>) -> u32 {
    key.and_then(host::live::latency).unwrap_or(0)
}

/// The same for the plugin in a slot.
#[must_use]
pub fn of_slot(slot: Option<&PluginSlot>) -> u32 {
    of_key(slot.and_then(|s| s.live))
}

/// What `samples` of plugin delay are in the player's words at `rate`:
/// `1.5 ms delay`. The rest of the mix is held back to match, so it is a
/// fact about the plugin, not a fault. Short, to fit the bottom bar of a
/// small terminal. `None` when there is none.
#[must_use]
pub fn words(samples: u32, rate: u32) -> Option<String> {
    (samples > 0 && rate > 0).then(|| format!("{:.1} ms delay", f64::from(samples) * 1000.0 / f64::from(rate)))
}

/// Gathers the paths of a mix into what the planner reads, a strip at a
/// time, in whatever order they are built.
#[derive(Default)]
pub struct Gather {
    latencies: Latencies,
}

impl Gather {
    /// One strip — a track, a bus or the master — and how late it is.
    pub fn strip(&mut self, track: &TrackState, frames: usize) {
        match track.kind {
            TrackKind::SendA => self.latencies.buses[0] = frames,
            TrackKind::SendB => self.latencies.buses[1] = frames,
            TrackKind::Master => self.latencies.master = frames,
            TrackKind::Instrument | TrackKind::Audio => {
                if let Some(track_id) = track.mixer_id {
                    self.latencies.tracks.push(TrackLatency { track_id, frames });
                }
            }
        }
    }

    /// What was gathered.
    #[must_use]
    pub fn finish(self) -> Latencies {
        self.latencies
    }
}

/// Every path of the mix the mirror describes, read through the keys its
/// slots hold — the live plugins on this thread.
#[must_use]
pub fn of_mirror(tracks: &[TrackState]) -> Latencies {
    let mut gather = Gather::default();
    for track in tracks {
        let instrument = track.plugin.as_ref().and_then(|p| p.live);
        let keys = track.fx_chain.iter().map(|slot| slot.plugin.as_ref().and_then(|p| p.live));
        gather.strip(track, path(instrument, &track.fx_chain, keys));
    }
    gather.finish()
}
