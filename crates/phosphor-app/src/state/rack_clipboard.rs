//! What `y` in a rack has copied, for `p` to put down on any strip: a
//! track's whole set of sends ("the same sends as the snare"), one audio
//! effect, or a whole chain. Where the player is, not part of the song:
//! never saved, never on the undo stack — the paste is.

use phosphor_core::fx::MAX_RETURNS;

use super::FxInstance;

#[derive(Debug, Clone, Default)]
pub struct RackClipboard {
    /// A strip's sends, a level a return slot.
    pub sends: Option<[f32; MAX_RETURNS]>,
    /// One audio effect, settings and switch.
    pub effect: Option<FxInstance>,
    /// A whole chain of audio effects, in order.
    pub chain: Option<Vec<FxInstance>>,
}
