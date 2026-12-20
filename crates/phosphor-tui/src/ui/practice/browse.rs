//! The drill list: each drill with its level, how far its record has
//! climbed toward the drill's goal tempo, and which keys have a record.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use phosphor_app::practice::{exercise_id, Family, Room, KEY_CYCLE, NOTE_NAMES};

use super::gauges::tempo_bar;
use super::{centered, mode_pill, Inks};
use crate::theme;
use crate::ui::hit::{HitMap, List, Target};

/// The page's width on a screen with room for every column.
const PAGE_W: usize = 82;

/// The widths of a row's columns: the title, the tempo bar.
const TITLE_W: usize = 26;
const BAR_W: usize = 14;

/// Below this width the row drops its keys column, then shortens.
const KEYS_FROM_W: usize = 76;

/// How tall a screen must be for the list to keep its breathing room and
/// its coaching line.
const ROOMY_H: u16 = 22;

/// [`drawn`] for a test, which has no mouse to keep a map for.
#[cfg(test)]
fn lines(area: Rect, room: &Room) -> Vec<Line<'static>> {
    drawn(area, room, &mut HitMap::default())
}

/// The list's lines for `area`, each drill's row a place a click picks.
pub(super) fn drawn(area: Rect, room: &Room, hits: &mut HitMap) -> Vec<Line<'static>> {
    let inks = Inks::new();
    let width = usize::from(area.width);
    let roomy = area.height >= ROOMY_H;
    let top = if roomy { 2 } else { 0 };
    let page_w = PAGE_W.min(width);
    let keys_col = width >= KEYS_FROM_W;
    // On a narrow screen the title and bar give way so the record stays.
    let (title_w, bar_w) = if width >= 64 { (TITLE_W, BAR_W) } else { (20, width.saturating_sub(40).clamp(4, BAR_W)) };

    let mut lines: Vec<Line<'static>> = vec![Line::from(vec![
        Span::styled("  fingers ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled("\u{00b7} technique drills, judged from your playing", theme::dim()),
    ])];
    if roomy {
        lines.push(Line::from(""));
    }

    for (i, family) in Family::ALL.iter().enumerate() {
        let here = room.cursor == i;
        let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
        let hands = room.hands_for(*family);
        let best = room.record_for(&exercise_id(*family, room.key(), hands));
        let mut spans = vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, style),
            Span::styled(format!("L{} ", family.level()), theme::dim()),
            Span::styled(
                format!("{:<w$}", phosphor_app::state::elide_right(family.title(), title_w), w = title_w),
                style,
            ),
            Span::raw(" "),
        ];
        spans.extend(tempo_bar(bar_w, family.start_bpm(), family.target_bpm(), None, best, &inks));
        let record = if best > 0 { format!(" \u{2669}{best:>3}") } else { "    \u{2014}".to_string() };
        spans.push(Span::styled(record, if best > 0 { theme::amber() } else { theme::dim() }));
        spans.push(Span::styled(format!("/{:<3}", family.target_bpm()), theme::dim()));
        if keys_col {
            spans.push(Span::raw("  "));
            spans.extend(keys_strip(room, *family, &inks));
        }
        hits.line(area, top + lines.len(), Target::Row(List::Drills, i));
        lines.push(Line::from(spans));
    }

    if roomy {
        lines.push(Line::from(""));
    }
    let family = room.family();
    let mut sel = vec![Span::raw("   ")];
    if family.keyed() {
        sel.push(Span::styled(format!("key {} \u{00b7} ", NOTE_NAMES[usize::from(room.key())]), theme::amber()));
    }
    if family.handed() {
        sel.push(Span::styled(format!("{} \u{00b7} ", room.hands.label()), theme::amber()));
    }
    sel.push(Span::styled(format!("\u{2669}={} ", room.start_bpm()), theme::amber()));
    sel.push(mode_pill(room.mode, &inks));
    sel.push(Span::styled(format!(" click {}", room.click.label()), theme::amber()));
    lines.push(Line::from(sel));
    if roomy {
        lines.push(Line::from(Span::styled(format!("   {}", family.coach()), theme::dim())));
        lines.push(Line::from(""));
        // Three short lines rather than two long ones, so each fits the
        // smallest screen whole.
        for hint in [
            "   j/k drill \u{00b7} < > key \u{00b7} h hands \u{00b7} w wait/flow",
            "   c click \u{00b7} [ ] tempo \u{00b7} enter start \u{00b7} esc leave",
            "   your controller sounds the selected track",
        ] {
            lines.push(Line::from(Span::styled(hint, theme::dim())));
        }
    } else {
        lines.push(Line::from(Span::styled("   enter start \u{00b7} j/k drill \u{00b7} < > key \u{00b7} w mode", theme::dim())));
    }
    centered(lines, area, page_w, top)
}

/// Twelve dots for a keyed drill, the keys in the order `<` `>` walk them,
/// filled where that key has a record and the key chosen now underlined;
/// a drill that cycles every key in itself says so instead.
fn keys_strip(room: &Room, family: Family, inks: &Inks) -> Vec<Span<'static>> {
    if !family.keyed() {
        return vec![Span::styled("all 12 keys", theme::dim())];
    }
    let hands = room.hands_for(family);
    KEY_CYCLE
        .iter()
        .map(|&key| {
            let done = room.record_for(&exercise_id(family, key, hands)) > 0;
            let mut style = Style::default().fg(if done { inks.right } else { theme::glow().knob_unlit });
            if key == room.key() {
                style = style.add_modifier(Modifier::UNDERLINED | Modifier::BOLD);
            }
            Span::styled(if done { "\u{25CF}" } else { "\u{25CB}" }, style)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_app::practice::progress::ExerciseRecord;

    /// The list keeps to the screen at every size, and at the smallest
    /// still shows every drill and the line that says how to start one.
    #[test]
    fn the_list_fits_any_screen() {
        let mut room = Room { open: true, ..Default::default() };
        room.progress.insert(exercise_id(Family::MajorScale, 5, room.hands), ExerciseRecord { clean_bpm: 90, clean_reps: 3, attempts: 4 });
        for (w, h) in [(60u16, 14u16), (70, 20), (80, 22), (160, 43), (1, 1)] {
            let lines = lines(Rect::new(0, 0, w, h), &room);
            assert!(lines.len() <= usize::from(h));
            for line in &lines {
                assert!(line.width() <= usize::from(w), "{} cells at {w}", line.width());
            }
        }
        let small: String = lines(Rect::new(0, 0, 60, 14), &room)
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>() + "\n")
            .collect();
        assert!(small.contains("enclosures"), "the last drill fell off: {small}");
        assert!(small.contains("enter start"), "{small}");
    }
}
