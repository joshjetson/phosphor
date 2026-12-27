//! The transport's motion: what the track under the cursor is sounding —
//! `SOUNDING Dm7  D3 F3 A3 C4`, or `♪ Dm7` when room is short — and the
//! little bars saying how busy each kind of track is, `DR▆ IN▃ AU▁ FX▅`.
//!
//! Both keep a fixed width while they are shown, whatever they say, so
//! the song strip beside them never jumps as the music changes.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use phosphor_app::motion::groups::Group;
use phosphor_app::state::NavState;

use super::super::kit::{put_char, put_str};
use crate::theme;

/// The readout's width: long, and short.
const LONG_W: u16 = 30;
const SHORT_W: u16 = 14;

/// The most notes named before the rest are counted: `+2`.
const MOST_NAMED: usize = 6;

/// The cells the readout takes given `room`: the long form where it fits,
/// the short one where that does, none with motion off, no instrument to
/// read or too little room. Decided by the room alone, never by what it
/// says, so it keeps its width while the music changes.
pub(in crate::ui) fn sounding_width(nav: &NavState, room: u16) -> u16 {
    if !super::on(nav) || nav.motion.sounding.track.is_none() {
        0
    } else if room >= LONG_W {
        LONG_W
    } else if room >= SHORT_W {
        SHORT_W
    } else {
        0
    }
}

/// The readout in `area`: the label, the chord when the notes make one,
/// then the notes lowest first — dropped before the chord when room runs
/// out — and a dash for silence.
pub(in crate::ui) fn draw_sounding(buf: &mut Buffer, area: Rect, nav: &NavState) {
    let sounding = &nav.motion.sounding;
    let Some(track) = sounding.track.and_then(|ti| nav.tracks.get(ti)) else { return };
    let end = area.right();
    let y = area.y;
    let long = area.width >= LONG_W;
    let mut x = put_str(buf, area.x, y, if long { "SOUNDING " } else { "\u{266A} " }, theme::muted());
    if sounding.notes == 0 {
        put_str(buf, x, y, "\u{2014}", theme::dim());
        return;
    }
    let accent = Style::default().fg(theme::glow().accent).bg(theme::bg_val()).add_modifier(Modifier::BOLD);
    if let Some(chord) = sounding.chord() {
        if x + chord.chars().count() as u16 <= end {
            x = put_str(buf, x, y, chord, accent) + if long { 2 } else { 1 };
        }
        // Short, the chord says it: the notes are for the long form.
        if !long {
            return;
        }
    }
    let kit = track.drum_kit();
    let total = sounding.pitches().count();
    for (i, pitch) in sounding.pitches().enumerate() {
        let name = if sounding.drums {
            super::super::sequencer_labels::drum_label(pitch, kit)
        } else {
            phosphor_app::format::note_name(pitch)
        };
        let rest = total - i;
        // Room for this name, and — when more follow — for the count
        // after it: `+` and up to three digits.
        let count_w = if rest > 1 { 2 + u16::from(rest >= 10) + u16::from(rest >= 100) + 1 } else { 0 };
        if i == MOST_NAMED || x + name.chars().count() as u16 + count_w > end {
            put_str(buf, x, y, &format!("+{rest}"), theme::muted());
            return;
        }
        x = put_str(buf, x, y, &name, theme::normal()) + 1;
    }
}

/// The bars' width: each kind's two letters and a cell, a space between.
pub(in crate::ui) const BARS_W: u16 = 15;

/// The screen width from which the bars are drawn.
pub(in crate::ui) const BARS_FROM: u16 = 100;

/// Whether the bars are drawn on a screen `screen_w` wide.
pub(in crate::ui) fn bars_shown(nav: &NavState, screen_w: u16) -> bool {
    super::on(nav) && screen_w >= BARS_FROM
}

/// The eighth blocks a bar rises through, silence first.
const BLOCKS: [char; 9] = ['\u{2581}', '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}'];

/// The bar's height, 0 to 8, for a linear level: -48 dBFS to full scale.
pub(in crate::ui) fn bar_eighths(level: f32) -> usize {
    if level <= 0.0 || !level.is_finite() {
        return 0;
    }
    let db = 20.0 * level.log10();
    (((db + 48.0) / 48.0).clamp(0.0, 1.0) * 8.0).round() as usize
}

/// The bars in `area`: each kind the song has, its letters and its level.
pub(in crate::ui) fn draw_bars(buf: &mut Buffer, area: Rect, nav: &NavState) {
    let groups = &nav.motion.groups;
    let mut x = area.x;
    for group in Group::ALL.into_iter().filter(|&g| groups.present(g)) {
        if x + 3 > area.right() {
            break;
        }
        x = put_str(buf, x, area.y, group.label(), theme::muted());
        let eighths = bar_eighths(groups.level(group));
        let style = if eighths == 0 { theme::dim() } else { Style::default().fg(theme::glow().accent).bg(theme::bg_val()) };
        put_char(buf, x, area.y, BLOCKS[eighths], style);
        x += 2;
    }
}
