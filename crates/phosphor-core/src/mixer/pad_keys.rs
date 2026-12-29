//! Pad keys: a slot keyed off one pad of another track's drum kit or
//! sampler — the kick, not the whole kit.
//!
//! A pad key is a whole-track key with a pad named on it: the key track is
//! resolved exactly as before, and then the pad is asked for in that
//! track's [`PadTaps`]. The key track's instrument renders the pads asked
//! for beside its mix (`Plugin::process_with_taps`), and the keyed slot
//! reads its pad's tap where it would have read the track's pass-one
//! buffers. Everything else — the two passes, which strips wait, key
//! listen — is the whole-track key's.
//!
//! The buffers are sized off the audio thread and arrive with the pad key
//! as its slot's spare; the key track takes the first spare offered the
//! first block it has none, and keeps it until no slot names a pad of it.
//! A song with no pad key has no taps anywhere, and every instrument
//! renders through plain `process` exactly as it always did.
//!
//! The taps are handed out in track order and, on a track, in slot order:
//! the order the front end mirrors when it says a pad cannot be served.
//!
//! A pad that cannot be served — a key track with no taps yet, a block
//! longer than the taps were sized for, a seventeenth pad — falls back to
//! the keyed slot's own track's sound for that block, the way a key whose
//! track has gone does.

use super::*;

/// Ask for every pad key's pad, once each slot's `from` is settled for a
/// block of `frames`. Before any sound is made: the instruments render the
/// pads asked for here.
pub(super) fn resolve(tracks: &mut [AudioTrack], frames: usize) {
    // Asked again each block, so a pad key that has gone stops costing its
    // instrument anything at once.
    for track in tracks.iter_mut() {
        if let Some(taps) = track.pad_taps.as_deref_mut() {
            taps.clear();
        }
    }
    for index in 0..tracks.len() {
        for at in 0..tracks[index].chain.len() {
            let Some(slot) = tracks[index].chain.slot(at) else { continue };
            let (Some(from), Some(pad)) = (slot.key().from, slot.key().pad) else { continue };
            let (keyed, source) = pair_mut(tracks, index, from);
            let Some(key) = keyed.chain.key_mut(at) else { continue };
            if source.pad_taps.is_none() {
                source.pad_taps = key.spare.take();
            }
            let tap = source.pad_taps.as_deref_mut().filter(|taps| taps.block() >= frames).and_then(|taps| taps.want(pad));
            key.tap = tap;
            if tap.is_none() {
                key.from = None;
            }
        }
        // A slot whose pad could not be served hears its own track now:
        // the strip waits for nobody unless another slot is still keyed.
        let track = &mut tracks[index];
        track.keyed = track.chain.slots().any(|s| s.key().from.is_some());
    }
    // Every pad asked for starts the block silent and `frames` long, here
    // rather than where the instrument renders: a key track whose
    // instrument plays nothing this block — none in its slot — still hands
    // its keyed slots a block of silence the right length.
    for track in tracks.iter_mut() {
        if let Some(taps) = track.pad_taps.as_deref_mut().filter(|taps| !taps.is_empty()) {
            taps.begin(frames);
        }
    }
}

/// Hand back the taps of every track no slot's pad key names any more, to
/// be freed off the audio thread. A slot that keeps a pad key — even one
/// its effect is not listening to this block — keeps its source's taps,
/// since the spare that brought them has been spent. A walk of the slots
/// only for a track that has taps, which a song with no pad key has none
/// of.
pub(super) fn release_unused(tracks: &mut [AudioTrack], mut retire: impl FnMut(Box<PadTaps>)) {
    for index in 0..tracks.len() {
        if tracks[index].pad_taps.is_none() {
            continue;
        }
        let id = tracks[index].id;
        let named = tracks.iter().any(|t| t.chain.slots().any(|s| s.key().pad.is_some() && s.key().source == Some(id)));
        if !named {
            if let Some(taps) = tracks[index].pad_taps.take() {
                retire(taps);
            }
        }
    }
}

/// Two different tracks of the list, both to write.
fn pair_mut(tracks: &mut [AudioTrack], a: usize, b: usize) -> (&mut AudioTrack, &mut AudioTrack) {
    assert_ne!(a, b, "a track keyed off itself");
    if a < b {
        let (low, high) = tracks.split_at_mut(b);
        (&mut low[a], &mut high[0])
    } else {
        let (low, high) = tracks.split_at_mut(a);
        (&mut high[0], &mut low[b])
    }
}
