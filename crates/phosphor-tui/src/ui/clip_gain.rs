//! An audio clip's gain on the lanes: a small tag centred on the clip's
//! top row — Reaper's item-volume handle, Bitwig's gain handle — on the
//! clip held for editing, and on any clip whose gain is not 0 dB, so a
//! clip turned down says so where it lies. Dragged up or down it is the
//! clip view's `k`/`j`, a step a row; a double click is its Backspace, back
//! to 0 dB. Too narrow a clip carries none; its view still turns it.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use phosphor_app::state::AudioClip;

use super::hit::{HitMap, Target};
use crate::theme;

/// A clip gain as it is said: "0 dB", "-6 dB", "off".
pub(super) fn gain_label(gain: f32) -> String {
    match phosphor_dsp::meter::db_of(gain) {
        Some(db) if db.round() == 0.0 => "0 dB".to_string(),
        Some(db) => format!("{:+.0} dB", db),
        None => "off".to_string(),
    }
}

/// The tag on the top row of the clip drawn over columns `a..b` of the
/// lane, when it is held or turned: written into `grid`, and a handle in
/// `hits` over the same cells.
pub(super) fn tag(
    grid: &mut [Vec<(char, Style)>],
    hits: &mut HitMap,
    area: Rect,
    (track, clip): (usize, usize),
    audio: &AudioClip,
    (a, b): (usize, usize),
    held: bool,
) {
    if !held && (audio.gain - 1.0).abs() < 1e-4 {
        return;
    }
    let words = format!(" {} ", gain_label(audio.gain));
    let len = words.chars().count();
    // Room for the tag and the fade handles at the corners either side.
    if b - a < len + 4 || grid.is_empty() {
        return;
    }
    let start = a + (b - a - len) / 2;
    let style = Style::default().fg(theme::bg_val()).bg(theme::glow().accent).add_modifier(Modifier::BOLD);
    for (i, ch) in words.chars().enumerate() {
        if let Some(cell) = grid[0].get_mut(start + i) {
            *cell = (ch, style);
        }
    }
    hits.add(Rect::new(area.x + start as u16, area.y, len as u16, 1), Target::ClipGain(track, clip));
}
