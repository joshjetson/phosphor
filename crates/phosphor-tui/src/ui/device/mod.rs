//! Devices drawn as pictures: the instrument's panel and face, the face
//! every face device shares, the chain of tiles along the top of a page,
//! and the pictures the instruments are drawn with.

use super::*;

pub(crate) mod chain;
pub(crate) mod face;
mod fm;
pub(in crate::ui) mod inst;
pub(crate) mod inst_pictures;

/// The colour a track's devices draw their pictures in: its own colour,
/// lifted so a line of it reads on the background.
pub(crate) fn ink(track: &TrackState) -> Color {
    theme::lighten(theme::track_color(track.color_index), 40)
}
