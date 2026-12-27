//! Returns and sends as a session keeps them.
//!
//! A song written since returns could be added keeps every return in
//! [`super::SessionBuses::returns`], by its slot — the identity its sends
//! name — and every strip's open sends in a list of `[slot, gain]` pairs.
//! A song written before has neither: its two returns are the `send_a` /
//! `send_b` chains, levels and mutes beside them, and a strip's two sends
//! its `send_a` and `send_b`. Both read into the same thing, so an old song
//! opens as it always did — slot 0 and slot 1 — and renders the same.
//!
//! An older Phosphor opening a newer song finds no `send_a` chain and plays
//! its returns empty: a limit of the old build, never a loss in the file.

use serde::{Deserialize, Serialize};

use phosphor_core::fx::{ReturnSlot, MAX_RETURNS};

use super::{chain_from_session, chain_to_session, is_false, is_unity, unity, SessionBuses, SessionFx};
use crate::state::returns::new_return;
use crate::state::{NavState, TrackState};

/// One return: its slot, what the player named it, its effects, its level
/// and its mute.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionReturn {
    pub slot: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<SessionFx>,
    #[serde(default = "unity", skip_serializing_if = "is_unity")]
    pub level: f32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub muted: bool,
    /// Where it sits in the master's image; absent at the centre.
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub pan: f32,
    /// Whether the tracks feed it from before their faders; absent after.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pre_fader: bool,
    /// Its channel EQ, absent while flat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq: Option<super::SessionEq>,
}

/// A strip's open sends, `[slot, gain]` each: a closed one is not written.
pub type SessionSends = Vec<(u8, f32)>;

/// `sends` as a strip's own levels, a gain a slot: a slot past the eight
/// is dropped rather than guessed at.
pub fn sends_from_session(legacy: [f32; 2], sends: &SessionSends) -> [f32; MAX_RETURNS] {
    let mut out = [0.0; MAX_RETURNS];
    out[..2].copy_from_slice(&legacy);
    for &(slot, gain) in sends {
        if let Some(slot) = ReturnSlot::new(usize::from(slot)) {
            out[slot.index()] = gain;
        }
    }
    out
}

/// A strip's sends as the file writes them: the open ones.
#[must_use]
pub fn sends_to_session(track: &TrackState) -> SessionSends {
    ReturnSlot::all().filter(|&slot| track.send(slot) > 0.0).map(|slot| (slot.index() as u8, track.send(slot))).collect()
}

/// Every return in `nav`, in the order its rows stand.
pub(super) fn returns_to_session(nav: &NavState) -> Vec<SessionReturn> {
    nav.returns()
        .map(|(row, slot)| {
            let track = &nav.tracks[row];
            SessionReturn {
                slot: slot.index() as u8,
                name: track.name.clone(),
                fx: chain_to_session(&track.fx_chain),
                level: track.volume,
                muted: track.muted,
                pan: track.pan,
                pre_fader: track.pre_fader,
                eq: super::channel_eq::to_session(track.eq),
            }
        })
        .collect()
}

/// The returns a file holds, as strips in the order they stand, each
/// without its handle — whoever builds them gives them one.
///
/// A file with a buses section and its `returns` is the whole truth; one
/// with the section and no `returns` is from before returns could be
/// added, and has A and B in the legacy fields; one with no section at all
/// is from before the insert layer, and its returns are what a new song
/// starts with, so the previous song's reverb is not left on the send.
#[must_use]
pub fn returns_from_session(buses: Option<&SessionBuses>) -> Vec<TrackState> {
    let Some(buses) = buses else {
        return crate::state::initial_tracks().into_iter().filter(|t| t.return_slot().is_some()).map(without_handle).collect();
    };
    let stored: Vec<SessionReturn> = match &buses.returns {
        Some(returns) => returns.clone(),
        None => [(0, &buses.send_a, buses.return_a, buses.mute_a), (1, &buses.send_b, buses.return_b, buses.mute_b)]
            .into_iter()
            .map(|(slot, fx, level, muted)| SessionReturn {
                slot,
                name: String::new(),
                fx: fx.clone(),
                level,
                muted,
                pan: 0.0,
                pre_fader: false,
                eq: None,
            })
            .collect(),
    };
    let mut taken = [false; MAX_RETURNS];
    stored
        .into_iter()
        .filter_map(|stored| {
            let slot = ReturnSlot::new(usize::from(stored.slot))?;
            // One return a slot: a file naming one twice keeps the first.
            if std::mem::replace(&mut taken[slot.index()], true) {
                return None;
            }
            let mut track = new_return(slot);
            track.name = stored.name.chars().take(TrackState::NAME_CHARS).collect();
            let (chain, unknown) = chain_from_session(&stored.fx);
            if unknown > 0 {
                tracing::warn!("{unknown} return effect(s) are not in this build \u{2014} kept, passing audio through");
            }
            track.fx_chain = chain;
            track.volume = stored.level;
            track.muted = stored.muted;
            track.pan = if stored.pan.is_nan() { 0.0 } else { stored.pan.clamp(-1.0, 1.0) };
            track.pre_fader = stored.pre_fader;
            track.eq = super::channel_eq::from_session(stored.eq.as_ref());
            Some(track)
        })
        .collect()
}

fn without_handle(mut track: TrackState) -> TrackState {
    track.handle = None;
    track
}
