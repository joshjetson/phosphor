//! Places drawn inside a picture or a line rather than as a whole cell:
//! a picture's handles, a readout's numbers, a card's stepped rows. Each
//! renderer says where it put them, as every other place is said (see the
//! map itself, `hit`).

use ratatui::layout::Rect;
use ratatui::text::Line;

use super::{Control, HitMap, List, Target};

/// A handle a picture draws on itself — a band's dot on the EQ's curve, a
/// filter's corner, an envelope's corners, a compressor's threshold — and
/// the controls a drag on it turns: one as the pointer goes across, one as
/// it goes up, both at once, as a dot is dragged in every plugin that draws
/// one. The wheel turns a third where there is one: an EQ band's Q.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Handle {
    pub(crate) across: Option<Pull>,
    pub(crate) up: Option<Pull>,
    pub(crate) wheel: Option<Control>,
}

/// One way a handle drags: the control it turns, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pull {
    pub(crate) control: Control,
    /// The handle stands where the control puts it on a scale that does not
    /// move — a frequency across an EQ's curve, a level up it — so the drag
    /// turns the control until the handle is under the pointer. Otherwise
    /// the picture redraws itself to fit as it changes (an envelope is drawn
    /// to its own length), and the drag turns it a key's step a cell.
    pub(crate) follows: bool,
    /// More is down or left: a compressor's ratio, whose line flattens as
    /// it grows.
    pub(crate) reversed: bool,
}

impl Pull {
    /// A pull that follows the pointer.
    pub(crate) const fn follow(control: Control) -> Self {
        Self { control, follows: true, reversed: false }
    }

    /// A pull a key's step a cell.
    pub(crate) const fn step(control: Control) -> Self {
        Self { control, follows: false, reversed: false }
    }
}

impl Handle {
    /// The control a click on the handle picks: the one it drags across,
    /// or else the one it drags up.
    pub(crate) fn first(self) -> Option<Control> {
        self.across.or(self.up).map(|p| p.control)
    }

    /// Every control the handle turns: across, up and on the wheel.
    pub(crate) fn controls(self) -> impl Iterator<Item = Control> {
        [self.across.map(|p| p.control), self.up.map(|p| p.control), self.wheel].into_iter().flatten()
    }
}

/// Register a picture's handles, each at its cell within `area`: the cells
/// either side of each first, then each cell itself over them, so a dot a
/// cell wide is not a needle to thread and two dots side by side still
/// each own their cell.
pub(crate) fn handles(hits: &mut HitMap, area: Rect, at: &[((u16, u16), Handle)]) {
    for &((x, y), handle) in at {
        hits.add(Rect::new(x.saturating_sub(1), y, 3, 1).intersection(area), Target::Handle(handle));
    }
    for &((x, y), handle) in at {
        hits.add(Rect::new(x, y, 1, 1).intersection(area), Target::Handle(handle));
    }
}

/// A handle drawn where a rule down a picture meets its curve — a filter's
/// corner — held anywhere on the rule too, `rows` of it: in a terminal the
/// rule is what shows, the dot only a window draws. The dot's own cell
/// comes last, so it is where the map finds the handle (see `handles`).
pub(crate) fn along_rule((x, y): (u16, u16), rows: std::ops::Range<u16>, handle: Handle) -> Vec<((u16, u16), Handle)> {
    rows.filter(|&row| row != y).map(|row| ((x, row), handle)).chain([((x, y), handle)]).collect()
}

/// The numbers of a readout line drawn from the left of `row`, each span
/// `controls` names a control it turns — `(span, control)` — where the
/// line put it: a number a drag turns, as on any DAW's panel.
pub(crate) fn spans(hits: &mut HitMap, row: Rect, line: &Line<'_>, controls: &[(usize, Control)]) {
    if controls.is_empty() {
        return;
    }
    let mut x = row.x;
    for (i, span) in line.spans.iter().enumerate() {
        let width = span.width() as u16;
        if let Some(&(_, control)) = controls.iter().find(|(at, _)| *at == i) {
            // The number without the space either side of it in the span.
            let text = span.content.as_ref();
            let lead = (text.len() - text.trim_start().len()) as u16;
            let body = text.trim().chars().count() as u16;
            hits.add(Rect::new(x.saturating_add(lead), row.y, body, 1).intersection(row), Target::Control(control));
        }
        x = x.saturating_add(width);
    }
}

/// A value drawn between a pair of arrows — `◂ WOBBLE ▸` — across
/// `start..end` of row `y`: the whole of it the control, picked, dragged and
/// typed as any; each arrow a step of it, as h and l.
pub(crate) fn stepper(hits: &mut HitMap, area: Rect, (start, end): (u16, u16), y: u16, control: Control) {
    hits.add(Rect::new(start, y, end.saturating_sub(start), 1).intersection(area), Target::Control(control));
    hits.add(Rect::new(start, y, 1, 1).intersection(area), Target::Nudge(control, false));
    hits.add(Rect::new(end.saturating_sub(1), y, 1, 1).intersection(area), Target::Nudge(control, true));
}

/// Rows `shown` of `list`, drawn a line each from line `first_line` of
/// `area`: each a click walks the cursor to, a double click is Enter on.
pub(crate) fn rows(hits: &mut HitMap, area: Rect, first_line: usize, shown: std::ops::Range<usize>, list: List) {
    for (k, row) in shown.enumerate() {
        hits.line(area, first_line + k, Target::Row(list, row));
    }
}

/// A card's rows of settings drawn from the top of `area`, each a line of
/// `lines`: a click on a row walks the cursor there as j/k do, a double
/// click is Enter on it, and on a row drawn `◀ value ▶` the arrows step it
/// as h and l.
pub(crate) fn stepped_rows(hits: &mut HitMap, area: Rect, lines: &[Line<'_>], list: List) {
    for (i, line) in lines.iter().enumerate() {
        hits.line(area, i, Target::Row(list, i));
        let mut x = area.x;
        for span in &line.spans {
            let width = span.width() as u16;
            let text = span.content.as_ref();
            if text.starts_with('\u{25c0}') && text.ends_with('\u{25b6}') {
                let y = area.y + i as u16;
                hits.add(Rect::new(x, y, 1, 1).intersection(area), Target::RowKey(list, i, 'h'));
                hits.add(Rect::new(x + width.saturating_sub(1), y, 1, 1).intersection(area), Target::RowKey(list, i, 'l'));
            }
            x = x.saturating_add(width);
        }
    }
}
