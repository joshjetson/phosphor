//! A running drill: what to play, where on the keys, how it went.
//!
//! Top to bottom, the order the eye works: the drill and its mode; the
//! moment — the verdict on the note just played, or between reps how the
//! last one went; the lane of targets; the keyboard with the fingering on
//! the keys and a dot under every key down; the hands; then the pictures —
//! the rep as a strip, where the notes landed around the beat, the numbers,
//! the streak and the tempo ladder.
//!
//! A screen too short for all of it keeps what playing needs — the drill,
//! the moment, the lane, the keys — and drops the rest from the bottom up.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use phosphor_app::practice::judge::{HitState, Mode};
use phosphor_app::practice::{Hand, Room, Run};

use super::gauges;
use super::hands::hand_diagrams;
use super::{centered, keyboard_range, lane_focus, mode_pill, note_label, wanted_now, Inks};
use crate::theme;
use crate::ui::keyboard::{white_index, KeyPaint, Marks, Shape};

/// How many targets the lane always shows, and how wide each one is.
const LANE_CELLS: usize = 16;
const CELL_W: usize = 5;

/// The keyboard's height on a tall screen, and the fewest rows it is drawn
/// in.
const KEYS_TALL: usize = 7;
const KEYS_SHORT: usize = 3;

/// The screen height from which the drill gets everything — hands, strip,
/// ladder, hints — and not only what playing needs.
const ROOMY_H: u16 = 34;

pub(super) fn lines(area: Rect, room: &Room) -> Vec<Line<'static>> {
    let Some(run) = &room.run else { return Vec::new() };
    let inks = Inks::new();
    let roomy = area.height >= ROOMY_H;
    let width = usize::from(area.width);
    let targets = run.judge.targets();
    let focus = lane_focus(run);
    let bpm = room.start_bpm();

    // The keyboard: the drill's whole range when it fits, else a window
    // around the keys asked for now. On a short screen it takes the rows
    // the rest leaves: header, moment, two lane rows, a gap, the dots, a
    // gap, the tally — and in flow the timing field and its scale.
    let fixed = 8 + if run.judge.mode == Mode::Flow { 2 } else { 0 };
    let rows = if roomy { KEYS_TALL } else { usize::from(area.height).saturating_sub(fixed).clamp(KEYS_SHORT, 5) };
    let shape = Shape::grand(rows);
    let (klo, khi) = keyboard_range(targets);
    let kbd_w = shape.width_of(white_index(klo, khi) + 1).min(width);
    let cells = (width.saturating_sub(4) / CELL_W).clamp(1, LANE_CELLS);
    let page_w = kbd_w.max(cells * CELL_W + 2).min(width);
    let wanted = wanted_now(run, focus);
    let (from, to) = wanted.iter().fold((u8::MAX, 0u8), |(a, b), &(n, _, _)| (a.min(n), b.max(n)));
    let (from, to) = if wanted.is_empty() { (klo, khi) } else { (from, to) };
    let lo = shape.window_lo(klo, khi, kbd_w, from, to);

    let mut out: Vec<Line<'static>> = Vec::new();
    out.push(header(run, room, bpm, roomy, &inks));
    if roomy {
        out.push(Line::from(Span::styled(format!("  {}", room.family().coach()), theme::dim())));
        out.push(Line::from(""));
    }
    out.push(moment(run, bpm, &inks));
    out.extend(lane(run, focus, cells, &inks));
    out.push(Line::from(""));
    // The keyboard is centred on the page on its own: a narrow drill on a
    // wide page sits under the lane's middle rather than at its left.
    let indent = " ".repeat(page_w.saturating_sub(kbd_w) / 2);
    for line in keys(shape, lo, khi, kbd_w, run, &wanted, &inks) {
        out.push(indented(&indent, line));
    }
    out.push(indented(&indent, press_dots(shape, lo, kbd_w, run)));
    if roomy {
        out.extend(hand_diagrams(run, focus, page_w, &inks));
    }
    out.push(Line::from(""));

    // The pictures.
    let fresh = run.judge.started();
    let shown = if fresh { &run.judge } else { run.previous.as_ref().unwrap_or(&run.judge) };
    let pic_w = page_w.saturating_sub(4);
    if roomy {
        out.push(labelled("rep", gauges::rep_strip(&run.judge, focus, pic_w.saturating_sub(4), &inks)));
        out.push(labelled("", gauges::legend(&inks)));
    }
    if run.judge.mode == Mode::Flow {
        for line in gauges::scatter(shown, pic_w, if roomy { 2 } else { 1 }, fresh, &inks) {
            out.push(indented("  ", line));
        }
        out.push(indented("  ", gauges::scatter_axis(pic_w, shown.window_ms, &inks)));
    }
    let mut tally = gauges::streak(run, bpm, &inks);
    match (run.last_report, roomy) {
        (Some(r), true) => out.push(indented("  ", gauges::numbers(&r, run.judge.mode, &inks))),
        (Some(r), false) => {
            tally.spans.push(Span::styled("  ", theme::dim()));
            tally.spans.extend(gauges::numbers(&r, run.judge.mode, &inks).spans);
        }
        // Held open, so the screen does not jump a line at the first rep.
        (None, true) => out.push(Line::from(Span::styled("  the numbers come after the first rep", theme::dim()))),
        (None, false) => {}
    }
    out.push(indented("  ", tally));
    if roomy {
        out.push(ladder(run, room, bpm, pic_w, &inks));
        out.push(Line::from(""));
        out.push(Line::from(Span::styled(
            "  enter/esc stop \u{00b7} [ ] tempo \u{00b7} w mode \u{00b7} c click \u{00b7} < > key",
            theme::dim(),
        )));
    }
    centered(out, area, page_w, usize::from(roomy))
}

fn indented(indent: &str, mut line: Line<'static>) -> Line<'static> {
    line.spans.insert(0, Span::raw(indent.to_string()));
    line
}

fn labelled(label: &str, line: Line<'static>) -> Line<'static> {
    let mut spans = vec![Span::styled(format!("  {label:<4}"), theme::muted())];
    spans.extend(line.spans);
    Line::from(spans)
}

/// The drill, its mode as a pill, the tempo and the record.
fn header(run: &Run, room: &Room, bpm: u32, roomy: bool, inks: &Inks) -> Line<'static> {
    let best = room.record_for(&run.exercise.id);
    let mut spans = vec![
        Span::styled(format!("  {}", run.exercise.title), theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(
            if room.family().handed() { format!(" \u{00b7} {}  ", room.hands.label()) } else { "  ".to_string() },
            theme::amber(),
        ),
        mode_pill(run.judge.mode, inks),
        Span::styled(format!("  \u{2669}={bpm}"), theme::bright().add_modifier(Modifier::BOLD)),
    ];
    spans.push(Span::styled(
        if best > 0 { format!("  best \u{2669}={best}") } else { "  no record yet".to_string() },
        theme::muted(),
    ));
    if roomy {
        spans.push(Span::styled(format!("  rep {}  click {}", run.rep, room.click.label()), theme::muted()));
    }
    Line::from(spans)
}

/// The one line that answers "how did that go": the last note's verdict
/// while a rep is under way, how the last rep went between reps, and what
/// to do before the first.
fn moment(run: &Run, bpm: u32, inks: &Inks) -> Line<'static> {
    let mut spans = vec![Span::raw("  ")];
    if !run.judge.started() && run.last_report.is_some() {
        spans.extend(gauges::rep_banner(run, bpm, inks).spans);
    } else if run.judge.started() {
        match run.judge.mode {
            Mode::Flow => {
                if let Some(word) = run.judge.last_verdict.and_then(|v| gauges::verdict_word(v, inks)) {
                    spans.push(word);
                }
            }
            Mode::Wait => {
                let done = (0..run.judge.targets().len()).filter(|&i| matches!(run.judge.status(i), HitState::Hit(_))).count();
                spans.push(Span::styled(format!("note {} of {}", done + 1, run.judge.targets().len()), Style::default().fg(inks.hit)));
                spans.push(Span::styled(" \u{00b7} time waits for you", theme::dim()));
            }
        }
    } else {
        spans.push(Span::styled(
            match run.judge.mode {
                Mode::Wait => "play the lit keys \u{2014} time waits for you",
                Mode::Flow => "four beats in, then play on the beat",
            },
            theme::normal(),
        ));
    }
    Line::from(spans)
}

/// The lane, `cells` targets wide: fingers above, notes below, the played
/// ones in their verdict's colour, the one to play now underlined.
fn lane(run: &Run, focus: usize, cells: usize, inks: &Inks) -> Vec<Line<'static>> {
    let targets = run.judge.targets();
    let lo = focus.saturating_sub((cells / 5).min(3));
    let hi = (lo + cells).min(targets.len());
    let mut fingers = vec![Span::raw("  ")];
    let mut names = vec![Span::raw("  ")];
    for (i, t) in targets.iter().enumerate().take(hi).skip(lo) {
        let style = match inks.state(run.judge.status(i), run.judge.window_ms) {
            Some(c) => Style::default().fg(c),
            None if i == focus => Style::default()
                .fg(inks.hand(t.hand))
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            None if t.hand == Hand::Left => Style::default().fg(theme::blend(theme::bg_val(), inks.left, 70)),
            None => theme::normal(),
        };
        let finger = if t.finger > 0 { t.finger.to_string() } else { "\u{00b7}".into() };
        fingers.push(Span::styled(format!("{finger:^w$}", w = CELL_W), style));
        names.push(Span::styled(format!("{:^w$}", note_label(t.note), w = CELL_W), style));
    }
    // Padded to its fixed width, so the end of an exercise does not narrow
    // the page.
    let pad = " ".repeat((cells - (hi - lo)) * CELL_W);
    fingers.push(Span::raw(pad.clone()));
    names.push(Span::raw(pad));
    vec![Line::from(fingers), Line::from(names)]
}

/// The keyboard: the keys asked for now in their hand's colour with the
/// finger on them; a key down goes the in-time green when it was asked
/// for, the wrong-note red when it was not.
fn keys(
    shape: Shape,
    lo: u8,
    hi: u8,
    width: usize,
    run: &Run,
    wanted: &[(u8, u8, Hand)],
    inks: &Inks,
) -> Vec<Line<'static>> {
    let targets = run.judge.targets();
    shape.draw(lo, hi, width, |note| {
        let down = run.down.contains(&note);
        match (wanted.iter().find(|(n, _, _)| *n == note), down) {
            (Some(_), true) => KeyPaint::lit(inks.hit),
            (Some(&(_, finger, hand)), false) => {
                let paint = KeyPaint::lit(inks.hand(hand));
                match char::from_digit(u32::from(finger), 10).filter(|_| finger > 0) {
                    Some(digit) => paint.with_glyph(digit, theme::key_ink()),
                    None => paint,
                }
            }
            (None, true) => {
                // A key down that nothing asks for now: red, unless the
                // judge has it as a hit already — a chord's keys come up
                // one by one after the lane moves on.
                let played = targets
                    .iter()
                    .enumerate()
                    .any(|(i, t)| t.note == note && matches!(run.judge.status(i), HitState::Hit(_)));
                KeyPaint::lit(if played { inks.hit } else { inks.wrong })
            }
            (None, false) => KeyPaint::plain(note),
        }
    })
}

/// A dot under every key down, in plain ink: the key's own colour already
/// says right or wrong.
fn press_dots(shape: Shape, lo: u8, width: usize, run: &Run) -> Line<'static> {
    let mut marks = Marks::new(width);
    for &n in run.down.iter().filter(|&&n| n >= lo) {
        marks.put(shape.column_of(lo, n), '\u{25CF}', theme::bright());
    }
    marks.line()
}

/// The tempo ladder: the drill's floor to its goal, lit to the record,
/// the dot where it runs now.
fn ladder(run: &Run, room: &Room, bpm: u32, width: usize, inks: &Inks) -> Line<'static> {
    let (floor, goal) = (run.exercise.start_bpm, run.exercise.target_bpm);
    let best = room.record_for(&run.exercise.id);
    let ends = format!("\u{2669}{floor} ");
    let goal_s = format!(" {goal} goal");
    let bar_w = width.saturating_sub(ends.chars().count() + goal_s.chars().count() + 2);
    let mut spans = vec![Span::styled(format!("  {ends}"), theme::muted())];
    spans.extend(gauges::tempo_bar(bar_w, floor, goal, Some(bpm), best, inks));
    spans.push(Span::styled(goal_s, theme::muted()));
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_app::practice::{Family, Hands};

    fn text(lines: &[Line]) -> String {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>() + "\n").collect()
    }

    /// Every drill, in either mode, played partway with a wrong note among
    /// the right ones, draws at every size from the smallest up without
    /// running past the screen: no line wider than the area, no more lines
    /// than its height.
    #[test]
    fn a_drill_fits_any_screen() {
        for mode in [Mode::Wait, Mode::Flow] {
            for cursor in 0..Family::ALL.len() {
                let mut room = Room { open: true, mode, cursor, hands: Hands::Together, ..Default::default() };
                room.start(0);
                let notes = room.run.as_ref().unwrap().exercise.notes.clone();
                for (i, n) in notes.iter().enumerate().take(5) {
                    let at = 4_000_000 + n.tick as u64 * 1000 + i as u64 * 20_000;
                    room.note_on(n.note + u8::from(i == 2), at);
                }
                for (w, h) in [(60u16, 14u16), (61, 15), (80, 22), (120, 33), (100, 34), (160, 43), (200, 60), (1, 1), (59, 8)] {
                    let lines = lines(Rect::new(0, 0, w, h), &room);
                    assert!(lines.len() <= usize::from(h), "{} lines in {h} rows", lines.len());
                    for line in &lines {
                        assert!(line.width() <= usize::from(w), "{} cells at {w}:\n{}", line.width(), text(&lines));
                    }
                }
            }
        }
    }

    /// The mode is named on the screen, as a pill, in both modes and at
    /// both ends of the size range.
    #[test]
    fn the_mode_is_named() {
        for (mode, word) in [(Mode::Wait, "WAIT"), (Mode::Flow, "FLOW")] {
            let mut room = Room { open: true, mode, ..Default::default() };
            room.start(0);
            assert!(text(&lines(Rect::new(0, 0, 160, 43), &room)).contains(word));
            assert!(text(&lines(Rect::new(0, 0, 60, 14), &room)).contains(word));
        }
    }
}
