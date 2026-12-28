//! Pad keys: a chain keyed off one pad of another track's drum kit or
//! sampler — the kick, not the whole kit.
//!
//! A pad key is a whole-track key with a pad named on it: the key track is
//! resolved exactly as before, and then the pad is asked for in that
//! track's [`PadTaps`]. The key track's instrument renders the pads asked
//! for beside its mix (`Plugin::process_with_taps`), and the keyed strip
//! reads its pad's tap where it would have read the track's pass-one
//! buffers. Everything else — the two passes, which strips wait, key
//! listen — is the whole-track key's.
//!
//! The buffers are sized off the audio thread and arrive with the pad key
//! as its track's spare; the key track takes the first spare offered the
//! first block it has none, and keeps it until it is removed. A song with
//! no pad key has no taps anywhere, and every instrument renders through
//! plain `process` exactly as it always did.
//!
//! A pad that cannot be served — a key track with no taps yet, a block
//! longer than the taps were sized for, a seventeenth pad — falls back to
//! the keyed track's own sound for that block, the way a key whose track
//! has gone does.

use super::*;

/// Ask for every pad key's pad, once each track's `key_from` is settled
/// for a block of `frames`. Before any sound is made: the instruments
/// render the pads asked for here.
pub(super) fn resolve(tracks: &mut [AudioTrack], frames: usize) {
    // Asked again each block, so a pad key that has gone stops costing its
    // instrument anything at once.
    for track in tracks.iter_mut() {
        if let Some(taps) = track.pad_taps.as_deref_mut() {
            taps.clear();
        }
        track.key_tap = None;
    }
    for index in 0..tracks.len() {
        let (Some(from), Some(pad)) = (tracks[index].key_from, tracks[index].key_pad) else { continue };
        let (keyed, source) = pair_mut(tracks, index, from);
        if source.pad_taps.is_none() {
            source.pad_taps = keyed.spare_taps.take();
        }
        let tap = source.pad_taps.as_deref_mut().filter(|taps| taps.block() >= frames).and_then(|taps| taps.want(pad));
        keyed.key_tap = tap;
        if tap.is_none() {
            keyed.key_from = None;
        }
    }
    // Every pad asked for starts the block silent and `frames` long, here
    // rather than where the instrument renders: a key track whose
    // instrument plays nothing this block — none in its slot — still hands
    // its keyed tracks a block of silence the right length.
    for track in tracks.iter_mut() {
        if let Some(taps) = track.pad_taps.as_deref_mut().filter(|taps| !taps.is_empty()) {
            taps.begin(frames);
        }
    }
}

/// Hand back the taps of every track no pad key names any more, to be
/// freed off the audio thread. A track that keeps a pad key — even one its
/// chain is not listening to this block — keeps its taps, since the spare
/// that brought them has been spent. A walk of the tracks only for a track
/// that has taps, which a song with no pad key has none of.
pub(super) fn release_unused(tracks: &mut [AudioTrack], mut retire: impl FnMut(Box<PadTaps>)) {
    for index in 0..tracks.len() {
        if tracks[index].pad_taps.is_none() {
            continue;
        }
        let id = tracks[index].id;
        let named = tracks.iter().any(|t| t.key_pad.is_some() && t.key_source == Some(id));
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
