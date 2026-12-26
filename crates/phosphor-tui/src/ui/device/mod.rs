//! Devices drawn as pictures: the instrument's panel and face, the face
//! every face device shares, the chain of tiles along the top of a page,
//! and the pictures the instruments are drawn with.

use super::*;

pub(crate) mod chain;
mod cs80_strip;
pub(crate) mod curve;
pub(crate) mod face;
mod fm;
pub(in crate::ui) mod inst;
pub(crate) mod inst_pictures;
pub(crate) mod modulation;
pub(crate) mod organ_face;

/// The colour a track's devices draw their pictures in: its own colour,
/// lifted so a line of it reads on the background.
pub(crate) fn ink(track: &TrackState) -> Color {
    theme::lighten(theme::track_color(track.color_index), 40)
}

/// The colour the devices of the chain the panels are on draw in: the
/// cursor track's, or — on a playground circle's chain — the theme's
/// accent, a loop having no colour of its own.
pub(crate) fn ink_here(nav: &NavState) -> Option<Color> {
    if nav.loop_fx().is_some() {
        return Some(theme::lighten(theme::glow().accent, 20));
    }
    nav.current_track().map(ink)
}
