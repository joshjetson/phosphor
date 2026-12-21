//! The two hands under the keyboard: each finger a column that lights —
//! with its number — when the current target asks for it.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use phosphor_app::practice::{Hand, Run};

use super::{wanted_now, Inks};
use crate::theme;
use crate::theme::key_ink;

/// Finger column heights on a four-row hand: a hand seen palm-down, the
/// middle finger tallest, the thumb a low nub at the side.
const FINGER_ROWS: [usize; 5] = [1, 3, 4, 3, 2]; // thumb, index, middle, ring, pinky

/// How wide one hand is drawn: five fingers, four columns each.
const HAND_W: usize = 20;

/// The right hand reads thumb-first left to right; the left hand mirrors,
/// exactly as hands do.
pub(super) fn hand_diagrams(run: &Run, focus: usize, page_w: usize, inks: &Inks) -> Vec<Line<'static>> {
    let wanted = wanted_now(run, focus);
    let uses = |hand: Hand| run.judge.targets().iter().any(|t| t.hand == hand);
    let show_left = uses(Hand::Left);
    let show_right = uses(Hand::Right);
    let lit = |hand: Hand, finger: u8| wanted.iter().any(|&(_, f, h)| h == hand && f == finger);

    // One hand as a 4-row grid of 5 three-wide finger columns.
    let hand_rows = |hand: Hand| -> Vec<Vec<Span<'static>>> {
        let color = inks.hand(hand);
        // Finger order across the diagram: RH thumb→pinky, LH pinky→thumb.
        let order: [u8; 5] = match hand {
            Hand::Right => [1, 2, 3, 4, 5],
            Hand::Left => [5, 4, 3, 2, 1],
        };
        let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new(); 4];
        for (row, spans) in rows.iter_mut().enumerate() {
            for &finger in &order {
                let height = FINGER_ROWS[usize::from(finger) - 1];
                let visible = height >= 4 - row;
                let top = height == 4 - row;
                if !visible {
                    spans.push(Span::raw("    "));
                    continue;
                }
                let is_lit = lit(hand, finger);
                let text = match (top, is_lit) {
                    (true, _) => format!(" {finger} "),
                    // A lit column body reads as a solid bar.
                    (false, true) => " \u{2503} ".to_string(),
                    (false, false) => " \u{2502} ".to_string(),
                };
                let style = match (is_lit, top) {
                    (true, true) => Style::default().bg(color).fg(key_ink()).add_modifier(Modifier::BOLD),
                    (true, false) => Style::default().fg(color).add_modifier(Modifier::BOLD),
                    (false, _) => theme::dim(),
                };
                spans.push(Span::styled(text, style));
                spans.push(Span::raw(" "));
            }
        }
        rows
    };

    // Each hand is anchored to its own side of the page — the left hand
    // in the left half, the right hand in the right half — whether or not
    // the other one is drawn. A right hand sitting at the left margin
    // reads as the wrong hand at a glance, which is worse than no diagram.
    let lh_off = (page_w / 4).saturating_sub(HAND_W / 2);
    let rh_off = (page_w * 3 / 4).saturating_sub(HAND_W);
    let left = show_left.then(|| hand_rows(Hand::Left));
    let right = show_right.then(|| hand_rows(Hand::Right));
    let mut lines: Vec<Line<'static>> = Vec::new();
    for row in 0..4 {
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut col = 0usize;
        if let Some(l) = &left {
            spans.push(Span::raw(" ".repeat(lh_off)));
            col = lh_off + HAND_W;
            spans.extend(l[row].clone());
        }
        if let Some(r) = &right {
            spans.push(Span::raw(" ".repeat(rh_off.saturating_sub(col))));
            spans.extend(r[row].clone());
        }
        lines.push(Line::from(spans));
    }
    let mut label: Vec<Span<'static>> = Vec::new();
    let mut col = 0usize;
    if show_left {
        label.push(Span::raw(" ".repeat(lh_off)));
        label.push(Span::styled(format!("{:^20}", "left hand"), Style::default().fg(inks.left)));
        col = lh_off + HAND_W;
    }
    if show_right {
        label.push(Span::raw(" ".repeat(rh_off.saturating_sub(col))));
        label.push(Span::styled(format!("{:^20}", "right hand"), Style::default().fg(inks.right)));
    }
    lines.push(Line::from(label));
    lines
}
