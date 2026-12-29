//! Each slot's sidechain key in a song file, and how a song saved while a
//! track had one key for all its slots is read.
//!
//! A key is written on the slot it belongs to, naming its track by place
//! in the file. A song from before that wrote one key on the track; every
//! slot of it that listens to a key — every compressor, then — heard that
//! one key, so each of them is given it on loading and the song plays as
//! it did, sample for sample.

use phosphor_plugin::pad_tap::PadRange;

use super::{SessionFx, SessionTrack};
use crate::sidechain::takes_key;
use crate::state::{FxInstance, FxType};

/// The keys of `chain` written onto `stored`, the chain just made from it:
/// each key that listens, its track by place in the file. A key whose
/// track is not written — gone, or a strip that is not a track — is left
/// out, and the slot opens unkeyed.
pub fn write(stored: &mut [SessionFx], chain: &[FxInstance], position_of: impl Fn(usize) -> Option<usize>) {
    for (out, fx) in stored.iter_mut().zip(chain).filter(|(_, fx)| takes_key(fx.fx_type)) {
        let Some(position) = fx.key.source.and_then(&position_of) else { continue };
        out.key_track = Some(position);
        out.key_pad = fx.key.pad.map(|pad| [pad.lo, pad.hi]);
    }
}

/// The key slot `slot` of the stored track `st` was saved with, as the
/// file's place of its track and the pad: the slot's own, or — in a song
/// saved while a track had one key — the track's, on a slot that listens
/// to one.
#[must_use]
pub fn stored(st: &SessionTrack, slot: usize) -> Option<(usize, Option<PadRange>)> {
    let fx = st.fx.get(slot)?;
    let pad = |pad: Option<[u8; 2]>| pad.map(|[lo, hi]| PadRange::span(lo, hi));
    if let Some(position) = fx.key_track {
        return Some((position, pad(fx.key_pad)));
    }
    let listens = FxType::from_key(&fx.kind).is_some_and(takes_key);
    st.key_track.filter(|_| listens).map(|position| (position, pad(st.key_pad)))
}

/// Whether any slot of the stored track `st` is keyed.
#[must_use]
pub fn any(st: &SessionTrack) -> bool {
    (0..st.fx.len()).any(|slot| stored(st, slot).is_some())
}
