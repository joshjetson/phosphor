//! UI rendering: the undo history behind Space+Z — every step, newest
//! first, the undone ones dimmed above now. Only the rows in the window are
//! looked up; see `phosphor_app::state::history`.

use std::time::Instant;

use phosphor_app::state::elide_right;
use phosphor_app::state::history::{self, Kind, Row};

use super::versions::{keys_line, list_card, list_rows};
use super::*;

/// Below this many columns the age column goes: the labels need the room.
const AGE_FROM_WIDTH: u16 = 70;

pub(super) fn render_history(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let stack = &nav.undo_stack;
    let show_age = frame.area().width >= AGE_FROM_WIDTH;
    let count = history::row_count(stack);
    let inner = list_card(frame, "history", 60, count + 3);
    let width = usize::from(inner.width);
    let rows = list_rows(inner);
    let cursor = nav.history.cursor(stack);
    let first = cursor.saturating_sub(rows.saturating_sub(1));
    let now = Instant::now();

    let mut lines: Vec<Line> =
        vec![Line::from(Span::styled(elide_right(&history::header(stack), width), theme::muted()))];
    for index in first..count.min(first + rows) {
        let Some(row) = history::row(stack, index) else { break };
        hits.line(inner, lines.len(), Target::Row(List::History, index));
        let age = match row {
            Row::Step { step, .. } => history::age_of(step, now),
            Row::Start { .. } => String::new(),
        };
        let (label, mark) = (history::label(row), history::mark(row));
        let right = if show_age { format!("{mark:>5} {age:>6}") } else { format!("{mark:>5}") };
        let label_width = width.saturating_sub(2 + right.chars().count() + 1);
        let text = format!("{:<label_width$} {right}", elide_right(label, label_width));
        let (style, indicator) = if index == cursor {
            (theme::amber_bright().add_modifier(Modifier::BOLD), "\u{25B6} ")
        } else if matches!(row, Row::Step { kind: Kind::Undone, .. }) {
            (theme::dim(), "  ")
        } else {
            (theme::normal(), "  ")
        };
        lines.push(Line::from(vec![Span::styled(indicator, style), Span::styled(text, style)]));
    }
    lines.push(Line::from(Span::styled("spc+u: saved versions", theme::dim())));
    lines.push(keys_line(&[("j/k", "move"), ("enter", "go there"), ("u/^R", "step"), ("esc", "close")]));
    frame.render_widget(Paragraph::new(lines), inner);
}
