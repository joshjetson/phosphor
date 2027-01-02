//! A list to choose one thing from, drawn in place of the rows that opened
//! it: an external synth's MIDI port, the setup card's input and output
//! devices. The cursor's line is lit, the one in force is marked, and one
//! that is not plugged in is red — listed, so it is not lost. As many lines
//! as the room holds, scrolled to keep the cursor in view, and the keys on
//! the line under them.

use ratatui::style::Style;
use ratatui::text::{Line, Span};

use crate::theme;
use phosphor_app::state::elide_right;

/// One line of the list.
pub(crate) struct Choice {
    pub(crate) text: String,
    /// The one in force now.
    pub(crate) current: bool,
    /// Plugged in now; red when not.
    pub(crate) present: bool,
    /// Listed but not for choosing here: drawn dim.
    pub(crate) dim: bool,
}

/// Which of `count` choices a list of `room` lines shows, its cursor on
/// `cursor`: scrolled to keep the cursor in view. The drawing and the
/// clicks laid over it both read it, so a click lands on the row drawn.
pub(crate) fn shown(count: usize, cursor: usize, room: usize) -> std::ops::Range<usize> {
    let first = cursor.saturating_sub(room.max(1) - 1);
    first..count.min(first + room.max(1))
}

/// The list's lines, `w` columns wide, at most `room` of them for the
/// choices, then a gap and the keys.
pub(crate) fn lines(choices: &[Choice], cursor: usize, (w, room): (usize, usize)) -> Vec<Line<'static>> {
    let room = room.max(1);
    let first = shown(choices.len(), cursor, room).start;
    let mut lines = Vec::with_capacity(room + 2);
    for (i, choice) in choices.iter().enumerate().skip(first).take(room) {
        let here = i == cursor;
        let style = if here {
            Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val())
        } else if !choice.present {
            Style::default().fg(theme::rec_active_val())
        } else if choice.dim {
            theme::dim()
        } else {
            theme::normal()
        };
        let mark = if choice.current { "\u{2022} " } else { "  " };
        lines.push(Line::from(vec![
            Span::styled(if here { "\u{25B8}" } else { " " }, theme::amber_bright()),
            Span::styled(mark, theme::amber_bright()),
            Span::styled(elide_right(&choice.text, w.saturating_sub(4)), style),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(elide_right("  j/k move \u{b7} enter pick \u{b7} esc back", w), theme::dim())));
    lines
}
