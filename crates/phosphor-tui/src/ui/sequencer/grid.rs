//! The step grid's face: how much of the pattern fits, the header that says
//! what the machine is doing, the lane strip, the ruler with its running
//! light, the lanes themselves, and the line that coaches an empty pattern.

use super::*;

/// Put text into a pre-allocated row of cells.
fn write_text(row: &mut [(char, Style)], x: usize, text: &str, style: Style) {
    for (offset, ch) in text.chars().enumerate() {
        if let Some(cell) = row.get_mut(x + offset) {
            *cell = (ch, style);
        }
    }
}

/// The geometry of one page of the step grid.
///
/// A step is a *button*, not a character: three columns of it, two of them
/// solid, with a gap every fourth step so the beats group the way they do on
/// the front panel of the machine this is imitating. Two columns per step is
/// the narrow fallback; below that the grid is paged rather than shrunk,
/// because a step you cannot see is better than sixteen you cannot read.
#[derive(Debug, Clone, Copy)]
pub(super) struct Geometry {
    /// Columns per step, including the space that separates it from the next.
    pub(super) cell: usize,
    /// The first step of the page on the screen.
    pub(super) first: usize,
    /// How many steps are on it.
    pub(super) count: usize,
    /// How many pages the pattern is.
    pub(super) pages: usize,
}

impl Geometry {
    /// The x of a step's cell, or `None` when it is on another page.
    pub(super) fn x_of(&self, step: usize) -> Option<usize> {
        if step < self.first || step >= self.first + self.count {
            return None;
        }
        let offset = step - self.first;
        Some(LABEL_W + offset * self.cell + offset / BEAT * BEAT_GAP)
    }

    /// The columns one page needs.
    pub(super) fn width(cell: usize, count: usize) -> usize {
        LABEL_W + count * cell + count.saturating_sub(1) / BEAT * BEAT_GAP
    }
}

/// Steps to a beat, which is what the gaps in the row count out.
const BEAT: usize = 4;

/// The gap between beats, in columns.
const BEAT_GAP: usize = 1;

/// A page of steps, at most sixteen.
const PAGE: usize = 16;

/// Work out how much of the pattern fits, and which part of it to show.
///
/// Everything is tried at full size first: sixteen steps of three columns
/// each is fifty-five, which is exactly what an eighty-column terminal has
/// left after the instrument panel. Only when the whole pattern will not fit
/// at either size does it page, and then the page is the one the cursor is
/// standing on.
pub(super) fn geometry(seq: &Seq) -> Geometry {
    let steps = seq.steps().max(1);
    for cell in [3usize, 2] {
        if Geometry::width(cell, steps) <= seq.width {
            return Geometry { cell, first: 0, count: steps, pages: 1 };
        }
    }

    // Paged. The page is a bar of sixteen where that fits, and whatever does
    // fit on a terminal too narrow even for that — the steps stay the size
    // they are and the page gets shorter, rather than the other way round.
    let cell = if Geometry::width(3, PAGE.min(steps)) <= seq.width { 3 } else { 2 };
    let mut per_page = PAGE.min(steps);
    while per_page > 1 && Geometry::width(cell, per_page) > seq.width {
        per_page -= 1;
    }
    let pages = steps.div_ceil(per_page);
    let page = (seq.state.step_cursor() / per_page).min(pages - 1);
    let first = page * per_page;
    Geometry { cell, first, count: per_page.min(steps - first), pages }
}

/// The top line: what the machine is doing, in words.
///
/// A step sequencer that does not say whether it is running is a machine with
/// no transport lights on it, and "press play and nothing happened" is the
/// first thing that goes wrong for someone who has not used this one before.
pub(super) fn header_line(seq: &Seq) -> Line<'static> {
    let state = seq.state;
    let mut spans: Vec<Span> = Vec::new();

    match seq.playhead {
        Some(step) => spans.push(Span::styled(
            format!(" \u{25B6} step {} of {} ", step + 1, seq.steps()),
            theme::amber_bright().add_modifier(Modifier::BOLD),
        )),
        None if state.is_playing() => spans.push(Span::styled(
            " \u{25A0} stopped \u{2014} t or SPC p plays ",
            theme::normal(),
        )),
        None => spans.push(Span::styled(
            " \u{25A0} muted \u{2014} t plays this pattern ",
            theme::muted(),
        )),
    }

    spans.push(Span::styled(" slot ", theme::dim()));
    spans.push(Span::styled(
        format!("{} ", slot_letter(state.selected_slot())),
        theme::amber().add_modifier(Modifier::BOLD),
    ));
    if let Some(child) = seq.child {
        spans.push(Span::styled(format!("\u{00B7} {} ", child.label()), theme::muted()));
    }

    let live = state.live_slot();
    if state.is_playing() && live != state.selected_slot() {
        spans.push(Span::styled(format!("(playing {}) ", slot_letter(live)), theme::muted()));
    }

    // The countdown. The same arithmetic the audio thread will do, on the
    // same inputs, so it is what will happen rather than a guess at it.
    if let Some((slot, steps)) = seq.countdown {
        // "in 0 steps" is what the arithmetic says when the transport is
        // sitting exactly on the boundary, and it is not what a player wants
        // read out to them.
        let when = if steps <= 0 {
            "next".to_string()
        } else {
            format!("in {} step{}", steps, if steps == 1 { "" } else { "s" })
        };
        spans.push(Span::styled(
            format!("\u{2192} {} {when} ", slot_letter(slot)),
            theme::amber_bright().add_modifier(Modifier::BOLD),
        ));
    } else if state.is_chained() {
        spans.push(Span::styled("chained ", theme::muted()));
    }

    // A number half typed. Sixteen steps need two digits, so `1` has to wait
    // to see whether it is going to become `12`, and a key that has been
    // pressed and appears to have done nothing is worth showing.
    if !seq.view.digits.is_empty() {
        spans.push(Span::styled(
            format!(
                "{} {}_ ",
                if seq.band() == SeqBand::Slots { "slot" } else { "step" },
                seq.view.digits,
            ),
            theme::amber_bright(),
        ));
    }

    if state.is_step_recording() {
        spans.push(Span::styled(
            "\u{25CF} rec ",
            Style::default().fg(theme::rec_active_val()).add_modifier(Modifier::BOLD),
        ));
    }

    // The doubled-part warning, where it is looked at rather than only on the
    // track row: a pattern running under clips of its own bounce.
    if state.is_playing() && seq.clips > 0 {
        spans.push(Span::styled(
            format!("\u{203C} {} clip{} too ", seq.clips, if seq.clips == 1 { "" } else { "s" }),
            theme::amber_bright(),
        ));
    }

    Line::from(spans)
}

/// Every lane on one line, for the terminal that has no room to give each of
/// them a row of their own.
///
/// The rows are the lane list when they fit. This is what stands in for them
/// when they do not: which sounds the kit has, which one is being written,
/// and which of them have anything on them at all.
pub(super) fn lane_strip(seq: &Seq) -> Line<'static> {
    let state = seq.state;
    let current = state.lane_cursor();
    // "sound" on a kit, where a lane is a drum voice; "voice" on a melodic
    // pattern, where a lane is one of eight notes that can sound at once.
    let mut spans: Vec<Span> =
        vec![Span::styled(if seq.is_kit() { " sound " } else { " voice " }, theme::dim())];

    for index in 0..LANES {
        let lane = &state.pattern().lanes[index];
        let label = lane_label(state, seq.kit, index);
        let selected = index == current;
        let used = lane.steps.iter().any(|s| s.on);

        let style = if selected && seq.focused {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else if lane.soloed {
            Style::default().fg(theme::solo_active_fg()).bg(theme::bg_val())
        } else if lane.muted || !state.pattern().lane_audible(index) {
            theme::dim()
        } else if used {
            Style::default().fg(seq.colour).bg(theme::bg_val())
        } else {
            theme::muted()
        };
        spans.push(Span::styled(
            if selected { format!("[{label}]") } else { format!(" {label} ") },
            style,
        ));
    }
    Line::from(spans)
}

/// The step numbers over the grid, and the running light in the same column
/// as the lanes below it.
pub(super) fn ruler_line(seq: &Seq, geometry: Geometry) -> Line<'static> {
    let mut row = vec![(' ', theme::bg()); seq.width];
    let cursor = seq.state.step_cursor();

    if geometry.pages > 1 {
        let page = geometry.first / geometry.count.max(1) + 1;
        write_text(&mut row, 0, &format!("{page}/{}", geometry.pages), theme::dim());
    }

    for offset in 0..geometry.count {
        let step = geometry.first + offset;
        let Some(x) = geometry.x_of(step) else { continue };
        let beat = step % BEAT == 0;
        let lit = seq.playhead == Some(step);
        let style = if lit {
            light()
        } else if step == cursor && seq.on(SeqBand::Grid) {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else if beat {
            theme::normal().add_modifier(Modifier::BOLD)
        } else {
            theme::dim()
        };
        // The light takes the whole cell first, so the number sits inside a
        // lit block rather than beside one.
        if lit {
            for column in x..x + geometry.cell {
                if let Some(cell) = row.get_mut(column) {
                    *cell = (' ', light());
                }
            }
        }
        // Right-aligned in the solid columns of the cell, so the number sits
        // over the button rather than beside it.
        let text = format!("{:>w$}", step + 1, w = geometry.cell.saturating_sub(1).max(1));
        write_text(&mut row, x, &text, style);
    }
    grid_to_lines(vec![row]).remove(0)
}

/// The running light: the column the pattern is on, inverted.
///
/// Every cell in it, on every lane and on the ruler above them, so the light
/// reads as one bar sweeping across the machine rather than as eight separate
/// marks. This is the thing a step sequencer is recognised by from across a
/// room, and the reason it is the theme's brightest colour on its darkest.
fn light() -> Style {
    Style::default()
        .fg(theme::bg_val())
        .bg(theme::playhead_fg())
        .add_modifier(Modifier::BOLD)
}

/// The grid itself: one row per lane, all of them at once.
///
/// This is the whole point of the view. A drum machine's face is its lanes
/// side by side — the kick against the hat against the snare — and one lane
/// at a time with the others hinted at is what this replaced: a player who
/// wrote one step saw three marks appear and could not tell which of them
/// they had asked for.
pub(super) fn grid_lines(seq: &Seq, geometry: Geometry) -> Vec<Line<'static>> {
    let state = seq.state;
    let pattern = state.pattern();
    let current = state.lane_cursor();
    let mut grid: Vec<Vec<(char, Style)>> = Vec::new();
    // The colours every step cell picks from, worked out once per draw
    // rather than once per cell.
    let (empty_step, silent_step, tie_tail) =
        (theme::grid_minor(), theme::dim_color(seq.colour, 40), theme::dim_color(seq.colour, 45));

    for &lane_index in seq.lane_rows().iter() {
        let lane = &pattern.lanes[lane_index];
        let here = lane_index == current;
        let audible = pattern.lane_audible(lane_index);
        let mut row = vec![(' ', theme::bg()); seq.width];

        // The row's own background, so the lane being written stands out from
        // the seven that are not.
        let row_bg = if here && seq.on(SeqBand::Grid) {
            theme::col_highlight_bg()
        } else {
            theme::bg_val()
        };
        for cell in row.iter_mut() {
            cell.1 = cell.1.bg(row_bg);
        }

        let label_style = if here && seq.focused {
            theme::amber_bright().add_modifier(Modifier::BOLD).bg(row_bg)
        } else if lane.soloed {
            Style::default().fg(theme::solo_active_fg()).bg(row_bg)
        } else if lane.muted || !audible {
            theme::dim().bg(row_bg)
        } else {
            Style::default().fg(theme::dim_color(seq.colour, 70)).bg(row_bg)
        };
        let mark = if here { '\u{25B8}' } else { ' ' };
        let state_mark = if lane.soloed {
            's'
        } else if lane.muted {
            'm'
        } else {
            ' '
        };
        write_text(
            &mut row,
            0,
            &format!("{mark}{:>2}{state_mark}", lane_label(state, seq.kit, lane_index)),
            label_style,
        );

        for offset in 0..geometry.count {
            let step = geometry.first + offset;
            let Some(x) = geometry.x_of(step) else { continue };
            let value = lane.steps[step];
            let cursor_here = here && step == state.step_cursor();

            // A step left to chance is drawn one shade lighter than it would
            // be — still its colour, so an accent stays an accent.
            let chancy = value.chance < phosphor_core::chance::ALWAYS;
            let (glyph, fg) = if value.on && value.accent {
                (if chancy { '\u{2593}' } else { '\u{2588}' }, theme::amber_bright_val())
            } else if value.on {
                (
                    if chancy { '\u{2592}' } else { '\u{2593}' },
                    if audible { seq.colour } else { silent_step },
                )
            } else {
                ('\u{2591}', empty_step)
            };
            let bg = if cursor_here {
                if seq.on(SeqBand::Grid) { theme::col_row_bg() } else { theme::col_highlight_bg() }
            } else {
                row_bg
            };
            let style = Style::default().fg(fg).bg(bg).add_modifier(
                if value.on { Modifier::BOLD } else { Modifier::empty() },
            );

            for column in 0..geometry.cell.saturating_sub(1) {
                if let Some(cell) = row.get_mut(x + column) {
                    *cell = (glyph, style);
                }
            }
            // The separator column carries a tie's tail, which is how "hold
            // this until the next hit" is read off the grid rather than out
            // of the step's panel.
            if let Some(cell) = row.get_mut(x + geometry.cell - 1) {
                let tie = value.on && value.gate == Step::TIE;
                *cell = (
                    if tie { '\u{2500}' } else { ' ' },
                    Style::default().fg(tie_tail).bg(bg),
                );
            }

            // ...and the light goes over everything, on every lane at once.
            if seq.playhead == Some(step) {
                for column in x..x + geometry.cell {
                    if let Some(cell) = row.get_mut(column) {
                        *cell = (cell.0, light());
                    }
                }
            }
        }
        grid.push(row);
    }
    grid_to_lines(grid)
}

/// What to press, for a pattern with nothing on it yet.
///
/// One quiet line, and only while the pattern is empty: the screen has to
/// answer "what do I do now" on its own, because the person reading it has
/// not been told and there is nothing else on the grid to look at.
pub(super) fn coaching_line(seq: &Seq) -> Line<'static> {
    // A kit's rows are sounds; a keyboard's are voices to layer a chord
    // across. Same key, and the word says which machine this is.
    let rows = if seq.is_kit() { "pick a sound" } else { "pick a row" };
    Line::from(vec![
        Span::styled(format!("{:>w$} ", "", w = LABEL_W), theme::bg()),
        Span::styled("n", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(" \u{2014} write a step   ", theme::muted()),
        Span::styled("j/k", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!(" \u{2014} {rows}   "), theme::muted()),
        Span::styled("enter", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(" \u{2014} edit it   ", theme::muted()),
        Span::styled("t", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(" \u{2014} play", theme::muted()),
    ])
}
