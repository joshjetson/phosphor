//! Devices drawn as pictures: the instrument's panel and face, the face
//! every face device shares, the chain of tiles along the top of a page,
//! and the pictures the instruments are drawn with.

use super::*;

pub(crate) mod chain;
mod cs80_strip;
pub(crate) mod curve;
pub(in crate::ui) mod dream;
mod dream_keyboard;
mod dream_stage;
pub(in crate::ui) mod external;
pub(crate) mod face;
mod fm;
pub(in crate::ui) mod inst;
pub(crate) mod inst_pictures;
pub(crate) mod modulation;
pub(crate) mod organ_face;
pub(crate) mod table_editor;

/// The box an editor opens over the panel (an LFO's shape, an
/// oscillator's table): centred near the top, up to 100 columns and `rows`
/// rows, cleared, titled, and covering what is under it for the mouse.
/// `None` when the terminal has no room for one.
fn editor_box(frame: &mut Frame, title: String, rows: u16, hits: &mut HitMap) -> Option<Rect> {
    let area = frame.area();
    let w = area.width.saturating_sub(4).min(100);
    let h = area.height.saturating_sub(4).min(rows);
    if w < 20 || h < 6 {
        return None;
    }
    let at = Rect::new(area.x + (area.width - w) / 2, area.y + 1, w, h);
    // Shortened with an ellipsis rather than cut mid-word by the border.
    let title = phosphor_app::state::elide_right(&title, usize::from(w - 2));
    frame.render_widget(Clear, at);
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD))),
        at,
    );
    hits.cover(at, Target::Cover);
    Some(at)
}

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
