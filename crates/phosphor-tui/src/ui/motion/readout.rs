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

use std::fmt::Write;

use phosphor_midi::note;

use super::super::kit::short::Short;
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
    let accent = Style::default().fg(super::sparks::glow_colour()).bg(theme::bg_val()).add_modifier(Modifier::BOLD);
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
    // Each name and the count are written into a line on the stack: the
    // readout is drawn every frame, and allocates nothing.
    let mut name = Short::<8>::new();
    for (i, pitch) in sounding.pitches().enumerate() {
        name.clear();
        if sounding.drums {
            super::super::sequencer_labels::write_drum_label(&mut name, pitch, kit);
        } else {
            let _ = write!(name, "{}{}", note::pitch_class_name(pitch), note::octave_of(pitch));
        }
        let rest = total - i;
        // Room for this name, and — when more follow — for the count
        // after it: `+` and up to three digits.
        let count_w = if rest > 1 { 2 + u16::from(rest >= 10) + u16::from(rest >= 100) + 1 } else { 0 };
        if i == MOST_NAMED || x + name.as_str().chars().count() as u16 + count_w > end {
            name.clear();
            let _ = write!(name, "+{rest}");
            put_str(buf, x, y, name.as_str(), theme::muted());
            return;
        }
        x = put_str(buf, x, y, name.as_str(), theme::normal()) + 1;
    }
}

/// One kind's bar: its marker, its two letters and the bar itself —
/// `■ DR ███▌` — and the gap before the next.
const BAR_CELLS: u16 = 4;
const GROUP_W: u16 = 1 + 1 + 2 + 1 + BAR_CELLS;
const GROUP_GAP: u16 = 2;

/// The gap the bars keep from the fields before them.
pub(in crate::ui) const BARS_GAP: u16 = 3;

/// The screen width from which the bars are offered.
const BARS_FROM: u16 = 100;

/// The cells the bars take — every kind the song has, whole — or none
/// with motion off or on a narrow screen. Never squashed: they are drawn
/// whole or given up together.
pub(in crate::ui) fn bars_width(nav: &NavState, screen_w: u16) -> u16 {
    if !super::on(nav) || screen_w < BARS_FROM {
        return 0;
    }
    let groups = &nav.motion.groups;
    let n = Group::ALL.into_iter().filter(|&g| groups.present(g)).count() as u16;
    if n == 0 { 0 } else { n * GROUP_W + (n - 1) * GROUP_GAP }
}

/// The left-eighth blocks a bar's last cell fills through.
const EIGHTHS: [char; 8] = ['\u{258F}', '\u{258E}', '\u{258D}', '\u{258C}', '\u{258B}', '\u{258A}', '\u{2589}', '\u{2588}'];

/// How much of a bar a linear level fills, in eighths of a cell: -48
/// dBFS empty, full scale full.
pub(in crate::ui) fn bar_eighths(level: f32, cells: u16) -> usize {
    if level <= 0.0 || !level.is_finite() {
        return 0;
    }
    let db = 20.0 * level.log10();
    (((db + 48.0) / 48.0).clamp(0.0, 1.0) * f32::from(cells) * 8.0).round() as usize
}

/// The bars in `area`: for each kind the song has, a marker in the glow,
/// its letters and a bar across its track, filled to its level an eighth
/// of a cell at a time.
pub(in crate::ui) fn draw_bars(buf: &mut Buffer, area: Rect, nav: &NavState) {
    let groups = &nav.motion.groups;
    let accent = super::sparks::glow_colour();
    let bg = theme::bg_val();
    let track = theme::blend(bg, theme::normal_val(), 14);
    let mut x = area.x;
    for group in Group::ALL.into_iter().filter(|&g| groups.present(g)) {
        if x + GROUP_W > area.right() {
            break;
        }
        put_char(buf, x, area.y, '\u{25A0}', Style::default().fg(accent).bg(bg));
        x = put_str(buf, x + 2, area.y, group.label(), theme::muted()) + 1;
        let mut left = bar_eighths(groups.level(group), BAR_CELLS);
        for _ in 0..BAR_CELLS {
            let ch = match left {
                0 => ' ',
                n if n >= 8 => '\u{2588}',
                n => EIGHTHS[n - 1],
            };
            put_char(buf, x, area.y, ch, Style::default().fg(accent).bg(track));
            left = left.saturating_sub(8);
            x += 1;
        }
        x += GROUP_GAP;
    }
}
