//! The note strip and the meter.
//!
//! ```text
//!  notes  C   C#  D   D#  E~  F   F#  G   G#  A   A#  ·
//!  A3 −18c  ───────────|────●───────
//! ```
//!
//! A cell a note, four columns each: bright where the voice may land, in
//! the Wingman's colour where the note is a tone of the chord in force,
//! dim where the key or the chord leaves it out, `~` after a note sung
//! freely, `·` for a note taken out; underlined where the strip overrides
//! what is followed; in reverse the note being corrected to now; in
//! brackets the one under the cursor. Each cell is a click target. While
//! played notes are held, or a learn listens, those notes are lit in the
//! record colour and the rules stand back.

use super::*;

use phosphor_app::fx::tune::lit_notes;
use phosphor_dsp::fx::tune::{no_note_of, note_rule, NoNote, NoteRule, PARAM_NOTE_C};
use phosphor_midi::note::NOTE_NAMES;

use crate::ui::kit::put_str;

/// A cell's columns.
const CELL_W: u16 = 4;
/// The label before the cells.
const LABEL: &str = " notes ";

/// The strip across `area`'s one row.
pub(super) fn render(buf: &mut Buffer, area: Rect, nav: &NavState, slot: &FxInstance, hits: &mut HitMap) {
    let params = &slot.params;
    let band = nav.clip_view.fx.band;
    let editing = tune_on_strip(band) && panel_focused(nav);
    let notes = lit_notes(params, &nav.chord_map, nav.playhead_ticks);
    let now = slot.pitch.as_ref().map(|m| m.now()).unwrap_or_default();
    let target = now.target.map(|n| usize::from(n) % 12);
    // Played notes take the strip while any is held, and a learn while it
    // listens: those notes lit in the record colour, the strip's own rules
    // standing back. Nothing held and the voice passing, nothing is lit.
    let learning = nav.tune_learn.filter(|l| Some(l.at) == KeyAt::panel(nav)).map(|l| l.notes);
    let played = learning.or(now.held.filter(|&held| held != 0));
    let passing = learning.is_none() && now.held == Some(0) && no_note_of(params) == NoNote::Pass;
    let label_style = if editing { theme::amber_bright() } else { theme::dim() };
    // Where it is narrow the label goes first, then the cells shrink to
    // the notes alone: all twelve always show.
    let label = if area.width >= LABEL.len() as u16 + 12 * 3 { LABEL } else { " " };
    let mut x = put_str(buf, area.x, area.y, label, label_style);
    hits.add(Rect::new(area.x, area.y, label.len() as u16, 1).intersection(area), Target::Control(Control::Fx(PARAM_NOTE_C)));
    let room = area.width.saturating_sub(label.len() as u16) / 12;
    let cell_w = room.clamp(2, CELL_W);
    for (class, note) in NOTE_NAMES.iter().enumerate() {
        if x + cell_w > area.right() {
            break;
        }
        let rule = note_rule(params, class);
        let bit = 1u16 << class;
        let lands = notes.allowed & bit != 0;
        let (name, mut style) = match (played, rule) {
            (Some(mask), _) if mask & bit != 0 => ((*note).to_string(), Style::default().fg(theme::rec_active_val()).bg(theme::bg_val())),
            (Some(_), _) => ((*note).to_string(), theme::dim()),
            _ if passing => ((*note).to_string(), theme::dim()),
            (None, NoteRule::Remove) => ("\u{00b7}".to_string(), theme::dim()),
            (None, NoteRule::Bypass) => (format!("{note}~"), theme::dim()),
            _ if lands => ((*note).to_string(), theme::bright()),
            _ => ((*note).to_string(), theme::dim()),
        };
        if played.is_none() && !passing {
            if notes.chord & bit != 0 {
                style = Style::default().fg(theme::wingman_key()).bg(theme::bg_val());
            }
            if rule != NoteRule::Follow {
                style = style.add_modifier(Modifier::UNDERLINED);
            }
        }
        if target == Some(class) && (lands || played.is_some_and(|mask| mask & bit != 0)) {
            style = style.add_modifier(Modifier::REVERSED);
        }
        let here = editing && band == PARAM_NOTE_C + class;
        let text = match (here, cell_w) {
            (true, w) if w >= 4 => format!("[{name}]"),
            (false, w) if w >= 3 => format!(" {name}"),
            _ => name,
        };
        let text: String = format!("{text:<width$}", width = usize::from(cell_w)).chars().take(usize::from(cell_w)).collect();
        put_str(buf, x, area.y, &text, if here { style.add_modifier(Modifier::BOLD) } else { style });
        if here {
            crate::pixels::light(Rect::new(x, area.y, cell_w, 1).intersection(area), crate::pixels::FOCUS);
        }
        hits.add(Rect::new(x, area.y, cell_w, 1).intersection(area), Target::Control(Control::Fx(PARAM_NOTE_C + class)));
        x += cell_w;
    }
}

/// The note heard and how far off it is, over a bar a hundred cents wide,
/// the note's centre its middle — or, while more than one note sounds,
/// that Tune is passing them through.
pub(super) fn meter(slot: &FxInstance, width: usize) -> Line<'static> {
    let Some(now) = slot.pitch.as_ref().map(|m| m.now()) else {
        return Line::from(Span::styled("  listening\u{2026}", theme::dim()));
    };
    if now.polyphonic {
        return Line::from(Span::styled("  chord heard \u{00b7} passing through \u{00b7} Tune hears one voice", alarm_style()));
    }
    let Some(note) = now.target else {
        return Line::from(Span::styled("  \u{2014} no voice \u{2014}", theme::dim()));
    };
    let name = phosphor_midi::note::note_name(note);
    let words = format!("  {name:<4}{:+4.0}c  ", now.cents);
    let bar = width.saturating_sub(words.chars().count() + 2).clamp(9, 41) | 1;
    let middle = bar / 2;
    let at = (middle as f32 + now.cents.clamp(-50.0, 50.0) / 50.0 * middle as f32).round() as usize;
    let cells: String = (0..bar).map(|i| if i == at { '\u{25CF}' } else if i == middle { '\u{2502}' } else { '\u{2500}' }).collect();
    let off = now.cents.abs();
    let ink = if off <= 10.0 { theme::bright() } else if off <= 30.0 { theme::amber() } else { theme::amber_bright() };
    Line::from(vec![Span::styled(words, ink.add_modifier(Modifier::BOLD)), Span::styled(cells, theme::dim())])
}
