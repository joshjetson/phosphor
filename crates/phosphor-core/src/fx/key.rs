//! One slot's sidechain key: which other signal the effect in it listens to.
//!
//! A key belongs to the slot, not to the track, because two effects on one
//! strip can want two different things: a vocoder hears the singer while
//! the ducking compressor after it hears the kick. It is stored where the
//! effect is, so moving a slot moves its key, removing it removes its key,
//! and nothing ever has to keep a second list in step with the chain.
//!
//! The chain does not know what a track is. `source` is an identity the
//! chain's owner — the mixer — hands out and resolves; `from` and `tap` are
//! where the owner found it this block. The chain only carries them and,
//! when it runs, gives each slot the slices the owner resolved for it.

use phosphor_plugin::pad_tap::{PadRange, PadTaps};

use super::MAX_FX_SLOTS;

/// The key of one slot, as the mixer stores and resolves it.
#[derive(Default)]
pub struct SlotKey {
    /// The track this slot keys off, by the mixer's track identity, or
    /// `None` for none — the effect hears its own strip.
    pub(crate) source: Option<usize>,
    /// The pad of `source`'s instrument the key is, or `None` for the
    /// whole track.
    pub(crate) pad: Option<PadRange>,
    /// Where `source` is in the track list this block, once resolved:
    /// `None` when there is no key, or its track is gone, frozen or a group.
    pub(crate) from: Option<usize>,
    /// Where this block's pad is in its source's taps, resolved with
    /// `from`.
    pub(crate) tap: Option<usize>,
    /// Buffers sized off the audio thread, brought by a pad key and handed
    /// to its source the first block the source has none.
    pub(crate) spare: Option<Box<PadTaps>>,
    /// This block's notes, for an effect that plays to them (see
    /// [`super::NotesFrom`]): copied in before the strips run, never grown
    /// on the audio thread — empty, with no room, for every other effect.
    pub(crate) notes: Vec<phosphor_plugin::MidiEvent>,
}

impl SlotKey {
    /// The track this slot names, by identity.
    #[must_use]
    pub fn source(&self) -> Option<usize> {
        self.source
    }

    /// The pad of that track this slot names, when it names one.
    #[must_use]
    pub fn pad(&self) -> Option<PadRange> {
        self.pad
    }
}

/// One slot's key as it is heard this block, left and right, each exactly
/// as long as the block.
pub type KeySignal<'a> = Option<(&'a [f32], &'a [f32])>;

/// Every slot's key for one block, in slot order. A fixed array rather
/// than a list, so a strip hands its chain its keys without allocating.
pub type ChainKeys<'a> = [KeySignal<'a>; MAX_FX_SLOTS];

/// A chain with nothing keyed.
pub const NO_KEYS: ChainKeys<'static> = [None; MAX_FX_SLOTS];

/// Which slot's key is being listened to in place of its track's output:
/// one at a time in the whole mix, and never saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyListen {
    /// The track, by identity.
    pub track: usize,
    /// The slot on it whose key is heard.
    pub slot: usize,
}

/// The same keys over the frames `from..to` of the block: what a chain run
/// a step at a time hands each step.
#[must_use]
pub fn window<'a>(keys: &ChainKeys<'a>, from: usize, to: usize) -> ChainKeys<'a> {
    keys.map(|key| key.map(|(l, r)| (&l[from..to], &r[from..to])))
}
