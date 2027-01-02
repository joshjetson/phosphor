//! A key is a slot's: the compressor that ducks to the kick and the
//! vocoder that hears the singer sit on one strip with a key each.
//!
//! The key travels inside the slot ([`crate::state::FxInstance::key`]), so
//! moving, copying, pasting and undoing a slot carry its key without a
//! second list to keep in step; the engine keeps it inside its own slot
//! for the same reason (`phosphor_core::fx::SlotKey`).

use phosphor_plugin::pad_tap::PadRange;

use crate::state::{FxInstance, FxType, NavState, TrackState};

/// One slot's key as the front end holds it.
#[derive(Debug, Clone, Default)]
pub struct SlotKey {
    /// The track the slot keys off, by mixer id — an identity rather than
    /// a position, so adding or deleting a track above it does not
    /// silently re-point the key at something else. `None` is no key.
    pub source: Option<usize>,
    /// The pad of that track's drum kit or sampler the key is — the kick
    /// rather than the whole kit — by its keys; `None` is the whole track.
    pub pad: Option<PadRange>,
    /// What that track was called when the key was set.
    ///
    /// Kept only so that a key whose track has been deleted can say *which*
    /// track — `Kick (missing)` rather than a bare `(missing)` — and so an
    /// undo that brings the track back can find it again. Not persisted and
    /// not authoritative: the id is the key, this is a label.
    pub source_name: Option<String>,
}

/// Two keys are the same key when they name the same track and pad; the
/// remembered name is a label.
impl PartialEq for SlotKey {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source && self.pad == other.pad
    }
}

/// Where a key lives: the strip's place in the track list and the insert
/// slot on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyAt {
    pub track: usize,
    pub slot: usize,
}

impl KeyAt {
    /// The slot whose panel is open on the track under the cursor, when a
    /// track's — not a loop's, not a Dream layer's — effect panel is open.
    #[must_use]
    pub fn panel(nav: &NavState) -> Option<Self> {
        let slot = nav.clip_view.fx.slot?;
        (!nav.chain_borrowed()).then_some(Self { track: nav.track_cursor, slot })
    }

    /// The key listen that hears this slot's key, as the engine names it.
    #[must_use]
    pub fn listen(self, nav: &NavState) -> Option<phosphor_core::fx::KeyListen> {
        Some(phosphor_core::fx::KeyListen { track: nav.tracks.get(self.track)?.mixer_id?, slot: self.slot })
    }
}

/// Whether an effect listens to a key: what the key row of its panel sets
/// — the compressor's sidechain, the vocoder's voice (or, on the mic's own
/// track, its carrier), what the filter's envelope follows, what opens the
/// gate; the track whose held notes Tune plays to — notes, not sound, but
/// named, saved, copied and followed the same way.
#[must_use]
pub fn takes_key(fx_type: FxType) -> bool {
    matches!(fx_type, FxType::Compressor | FxType::Vocoder | FxType::Filter | FxType::Gate | FxType::Tune)
}

/// The key of the slot at `at`, when that slot takes one.
#[must_use]
pub fn slot_key(nav: &NavState, at: KeyAt) -> Option<&SlotKey> {
    nav.tracks.get(at.track)?.fx_chain.get(at.slot).filter(|fx| takes_key(fx.fx_type)).map(|fx| &fx.key)
}

/// The keys of `track`'s slots that listen to one, slot by slot.
pub fn keys_of(track: &TrackState) -> impl Iterator<Item = (usize, &SlotKey)> {
    track.fx_chain.iter().enumerate().filter(|(_, fx)| takes_key(fx.fx_type)).map(|(slot, fx)| (slot, &fx.key))
}

/// Whether any slot of `track` keys off the track with mixer id `id`.
#[must_use]
pub fn keys_off(track: &TrackState, id: usize) -> bool {
    keys_of(track).any(|(_, key)| key.source == Some(id))
}

/// Every track any slot of `track` keys off, by mixer id, each once.
#[must_use]
pub fn sources_of(track: &TrackState) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for id in keys_of(track).filter_map(|(_, key)| key.source) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Slot `slot` of the track with mixer id `track_id` keyed off the track
/// with mixer id `key_id` (or one pad of it), its name remembered: how a
/// loaded song's keys are put back, headless or on the screen.
pub fn put_key(tracks: &mut [TrackState], track_id: usize, slot: usize, key_id: usize, pad: Option<PadRange>) {
    let name = tracks.iter().find(|t| t.mixer_id == Some(key_id)).map(|t| t.name.clone());
    let Some(fx) = tracks.iter_mut().find(|t| t.mixer_id == Some(track_id)).and_then(|t| t.fx_chain.get_mut(slot)) else { return };
    fx.key = SlotKey { source: Some(key_id), pad, source_name: name };
}

/// What deleting the track at `index` asks: plainly, or — when another
/// track's compressor or vocoder keys off it — naming the effect that
/// loses its key and where it is, or how many do. Within sixty columns.
/// The key keeps the track's name, so the effect then reads
/// `voice (missing)`, and an undo brings both back.
#[must_use]
pub fn delete_question(tracks: &[TrackState], index: usize) -> Option<String> {
    let track = tracks.get(index)?;
    let name = crate::state::elide_right(&track.name, 12);
    let keyed: Vec<(&TrackState, FxType)> = track
        .mixer_id
        .map(|id| {
            tracks
                .iter()
                .filter(|t| t.mixer_id != Some(id))
                .flat_map(|t| keys_of(t).filter(|(_, key)| key.source == Some(id)).map(move |(slot, _)| (t, t.fx_chain[slot].fx_type)))
                .collect()
        })
        .unwrap_or_default();
    Some(match keyed.as_slice() {
        [] => format!("Delete track '{name}'?  y/n"),
        [(on, fx)] => {
            let what = match fx {
                FxType::Vocoder => "vocoder",
                // Its notes, not its sound: the track leads Tune's melody.
                FxType::Tune => return Some(format!("'{name}' plays Tune's notes on '{}' \u{b7} delete?  y/n", crate::state::elide_right(&on.name, 12))),
                _ => "compressor",
            };
            format!("'{name}' keys the {what} on '{}' \u{b7} delete?  y/n", crate::state::elide_right(&on.name, 12))
        }
        many => format!("'{name}' keys {} effects \u{b7} delete?  y/n", many.len()),
    })
}

/// Keys a chain cannot keep where it is going cleared: on a strip that
/// takes no key (a group, a return, the master), every one; on a track,
/// one that names that same track — a track never keys off itself. What a
/// paste does to what it brings. Answers whether it cleared one.
pub fn fit_keys(chain: &mut [FxInstance], here: &TrackState) -> bool {
    let keyable = super::keys(here);
    let mut cleared = false;
    for fx in chain.iter_mut().filter(|fx| fx.key.source.is_some()) {
        if !keyable || fx.key.source == here.mixer_id {
            fx.key = SlotKey::default();
            cleared = true;
        }
    }
    cleared
}
