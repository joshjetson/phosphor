//! The drill's numbers as pictures: the rep as a strip, where each note
//! landed around the beat, the tempo ladder, the streak toward the next
//! step, and a rep's verdict in plain words.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use phosphor_app::practice::judge::{HitState, Judge, Mode, RepReport, Verdict, PERFECT_FRACTION, WINDOW_TIGHT_MS};
use phosphor_app::practice::Run;

use super::Inks;
use crate::theme;
use crate::ui::keyboard::Marks;
use crate::ui::kit::plot::Dots;

/// The evenness a listener hears as perfectly even, in percent: under it
/// the number is in its good zone.
const EVEN_PCT: f32 = 8.0;

/// A tempo bar from `floor` to `goal`: lit up to the record, a dot where
/// the drill is running now when it is running, the goal at the right end.
/// The lit part turns the in-time green once the record reaches the goal.
pub(super) fn tempo_bar(width: usize, floor: u32, goal: u32, now: Option<u32>, best: u32, inks: &Inks) -> Vec<Span<'static>> {
    if width < 2 {
        return Vec::new();
    }
    let at = |bpm: u32| {
        let t = (bpm.saturating_sub(floor)) as f32 / goal.saturating_sub(floor).max(1) as f32;
        (t.clamp(0.0, 1.0) * (width - 1) as f32).round() as usize
    };
    let lit = if best >= goal { inks.hit } else { inks.right };
    let best_at = (best > 0).then(|| at(best));
    let now_at = now.map(at);
    let mut marks = Marks::new(width);
    for i in 0..width {
        let (ch, fg) = if best_at.is_some_and(|b| i <= b) {
            ('\u{2501}', lit)
        } else {
            ('\u{2500}', theme::glow().knob_unlit)
        };
        marks.put(i, ch, Style::default().fg(fg));
    }
    match (now_at, best_at) {
        (Some(n), b) => {
            if let Some(b) = b.filter(|&b| b != n) {
                marks.put(b, '\u{2503}', Style::default().fg(lit).add_modifier(Modifier::BOLD));
            }
            marks.put(n, '\u{25CF}', Style::default().fg(theme::glow().beat).add_modifier(Modifier::BOLD));
        }
        (None, Some(b)) => marks.put(b, '\u{25CF}', Style::default().fg(lit).add_modifier(Modifier::BOLD)),
        (None, None) => {}
    }
    marks.line().spans
}

/// The rep so far, one cell a target — or, for a drill longer than the
/// width, one cell a run of targets coloured by the worst of them — with
/// the target the player is on marked in its hand's colour.
pub(super) fn rep_strip(judge: &Judge, focus: usize, width: usize, inks: &Inks) -> Line<'static> {
    let n = judge.targets().len();
    if n == 0 || width == 0 {
        return Line::from("");
    }
    let per = n.div_ceil(width);
    let mut marks = Marks::new(n.div_ceil(per));
    for cell in 0..n.div_ceil(per) {
        let span = cell * per..((cell + 1) * per).min(n);
        if span.contains(&focus) {
            let hand = judge.targets()[focus].hand;
            marks.put(cell, '\u{25C6}', Style::default().fg(inks.hand(hand)).add_modifier(Modifier::BOLD));
            continue;
        }
        // The worst of the run: a missed note, then early or late, then
        // good, then perfect; anything still to come leaves the cell open.
        let rank = |state: HitState| match state {
            HitState::Pending => None,
            HitState::Missed => Some(0),
            HitState::Hit(dev) => Some(match Verdict::of_hit(dev, judge.window_ms) {
                Verdict::Early(_) | Verdict::Late(_) => 1,
                Verdict::Good(_) => 2,
                _ => 3,
            }),
        };
        let worst = span.clone().map(|i| rank(judge.status(i))).collect::<Option<Vec<u8>>>().and_then(|r| {
            let at = span.clone().zip(r).min_by_key(|&(_, r)| r)?.0;
            inks.state(judge.status(at), judge.window_ms)
        });
        let (ch, style) = match worst {
            Some(colour) => ('\u{25A0}', Style::default().fg(colour)),
            None => ('\u{00B7}', theme::dim()),
        };
        marks.put(cell, ch, style);
    }
    marks.line()
}

/// What the verdict colours mean, named once: the colours follow the theme,
/// so the screen says which is which rather than the words of a manual.
pub(super) fn legend(inks: &Inks) -> Line<'static> {
    let swatch = |c: Color| Span::styled("\u{25A0}", Style::default().fg(c));
    let word = |w: &'static str| Span::styled(w, theme::muted());
    Line::from(vec![
        swatch(inks.hit),
        word(" on time  "),
        swatch(inks.good),
        word(" near  "),
        swatch(inks.off),
        word(" early or late  "),
        swatch(inks.wrong),
        word(" wrong or missed"),
    ])
}

/// Where each hit landed around the beat: a braille field `rows` tall,
/// early to the left, late to the right, each hit a short tick stacked on
/// the ones before it at the same place — so a cluster to one side is the
/// bias and its width the spread. The newest hit is brightest; a rep that
/// is over (`fresh` false) is drawn quieter until the next one starts.
pub(super) fn scatter(judge: &Judge, width: usize, rows: usize, fresh: bool, inks: &Inks) -> Vec<Line<'static>> {
    if width < 3 || rows == 0 {
        return Vec::new();
    }
    let mut dots = Dots::new(width, rows);
    let (dw, dh) = (dots.dw(), dots.dh());
    let mut stacked = vec![0usize; dw];
    let window = judge.window_ms.max(1.0);
    let newest = (0..judge.targets().len()).rev().find(|&i| matches!(judge.status(i), HitState::Hit(_)));
    for i in 0..judge.targets().len() {
        let HitState::Hit(dev) = judge.status(i) else { continue };
        let x = (((dev / window).clamp(-1.0, 1.0) + 1.0) / 2.0 * (dw - 1) as f32).round() as usize;
        // Each hit a tick two dots tall: one dot alone is too small to find
        // at a glance.
        let height = stacked[x];
        stacked[x] += 2;
        let mut ink = inks.verdict(Verdict::of_hit(dev, window));
        if !fresh {
            ink = theme::blend(theme::bg_val(), ink, 55);
        }
        let strength = if Some(i) == newest && fresh { 2 } else { 1 };
        let style = if strength == 2 { Style::default().fg(ink).add_modifier(Modifier::BOLD) } else { Style::default().fg(ink) };
        for up in 0..2 {
            dots.set(x as i32, dh.saturating_sub(1 + height + up) as i32, style, strength);
        }
    }
    // The beat itself runs down the middle wherever no hit covers it.
    let centre = width / 2;
    (0..rows)
        .map(|cy| {
            let mut marks = Marks::new(width);
            for cx in 0..width {
                match dots.cell(cx, cy) {
                    Some((ch, style)) => marks.put(cx, ch, style),
                    None if cx == centre => marks.put(cx, '\u{2506}', theme::dim()),
                    None => {}
                }
            }
            marks.line()
        })
        .collect()
}

/// The scale under the timing field: early and late at its ends, the
/// perfect zone around the beat marked in the in-time green.
pub(super) fn scatter_axis(width: usize, window_ms: f32, inks: &Inks) -> Line<'static> {
    let mut marks = Marks::new(width);
    if width < 3 {
        return marks.line();
    }
    let centre = width / 2;
    // The perfect zone, the judge's own share of the window each side.
    let zone = ((width as f32 / 2.0) * PERFECT_FRACTION).round() as usize;
    for i in 0..width {
        let inside = i + zone >= centre && i <= centre + zone;
        let (ch, fg) = if inside { ('\u{2501}', inks.hit) } else { ('\u{2500}', theme::glow().knob_unlit) };
        marks.put(i, ch, Style::default().fg(fg));
    }
    marks.put(centre, '\u{253C}', Style::default().fg(inks.hit));
    let ms = format!("{window_ms:.0}ms");
    marks.text(0, &format!("\u{25C2} early {ms}"), Style::default().fg(inks.off));
    let late = format!("{ms} late \u{25B8}");
    marks.text(width.saturating_sub(late.chars().count()), &late, Style::default().fg(inks.off));
    marks.line()
}

/// The rep's numbers, each green in its good zone and the off-beat colour
/// out of it: bias (rushing or dragging), spread, evenness. Wait mode has
/// no clock, so only the notes are counted.
pub(super) fn numbers(report: &RepReport, mode: Mode, inks: &Inks) -> Line<'static> {
    let zone = |good: bool| Style::default().fg(if good { inks.hit } else { inks.off });
    let mut spans = vec![Span::styled(
        format!("{}/{} notes", report.hit, report.total),
        zone(report.hit == report.total),
    )];
    if report.wrong > 0 {
        spans.push(Span::styled(format!(" \u{00b7} {} wrong", report.wrong), Style::default().fg(inks.wrong)));
    }
    if mode == Mode::Flow {
        let lean = if report.bias_ms < 0.0 { "rushing" } else { "dragging" };
        spans.push(Span::styled(" \u{00b7} bias ", theme::muted()));
        spans.push(Span::styled(format!("{:+.0}ms {lean}", report.bias_ms), zone(report.bias_ms.abs() <= WINDOW_TIGHT_MS)));
        spans.push(Span::styled(" \u{00b7} spread ", theme::muted()));
        spans.push(Span::styled(format!("{:.0}ms", report.spread_ms), zone(report.spread_ms <= WINDOW_TIGHT_MS)));
        if report.ioi_cv > 0.0 {
            spans.push(Span::styled(" \u{00b7} even ", theme::muted()));
            spans.push(Span::styled(format!("{:.1}%", report.ioi_cv), zone(report.ioi_cv < EVEN_PCT)));
        }
    }
    Line::from(spans)
}

/// Three pips toward the next tempo step, and the step they earn — or,
/// right after a rep that broke the streak, that it broke, while the
/// banner says why.
pub(super) fn streak(run: &Run, bpm: u32, inks: &Inks) -> Line<'static> {
    let pips: String = (0..3u32).map(|i| if i < run.streak { '\u{25CF}' } else { '\u{25CB}' }).collect();
    let mut spans = vec![Span::styled(pips, Style::default().fg(inks.hit).add_modifier(Modifier::BOLD))];
    // The reason itself is the banner's, above the keys; here only what
    // it cost.
    match run.last_report.filter(|r| !r.clean && run.streak == 0 && !run.judge.started()) {
        Some(_) => spans.push(Span::styled("  streak back to 0", Style::default().fg(inks.off))),
        None => spans.push(Span::styled(
            format!("  {} of 3 clean \u{2192} \u{2669}={}", run.streak, bpm + 5),
            theme::normal(),
        )),
    }
    Line::from(spans)
}

/// What kept a rep from being clean, in words, the first reason first.
fn why_not_clean(r: &RepReport, mode: Mode) -> String {
    let missed = r.total.saturating_sub(r.hit);
    if r.wrong > 0 {
        format!("{} wrong note{}", r.wrong, if r.wrong == 1 { "" } else { "s" })
    } else if missed > 0 {
        format!("{missed} note{} missed", if missed == 1 { "" } else { "s" })
    } else if mode == Mode::Flow && r.bias_ms.abs() > WINDOW_TIGHT_MS {
        format!("{} by {:.0}ms", if r.bias_ms < 0.0 { "rushed" } else { "dragged" }, r.bias_ms.abs())
    } else {
        format!("timing spread {:.0}ms", r.spread_ms)
    }
}

/// The moment between reps: how the last one went, said once, big — and
/// the two moments worth a pill, a tempo step and a new best.
pub(super) fn rep_banner(run: &Run, bpm: u32, inks: &Inks) -> Line<'static> {
    let Some(r) = run.last_report else { return Line::from("") };
    let mut spans = Vec::new();
    if r.clean {
        spans.push(Span::styled(
            format!(" CLEAN \u{2713} {}/{} ", r.hit, r.total),
            Style::default().bg(inks.hit).fg(theme::key_ink()).add_modifier(Modifier::BOLD),
        ));
    } else {
        spans.push(Span::styled(
            format!("{}/{} \u{00b7} {}", r.hit, r.total, why_not_clean(&r, run.judge.mode)),
            Style::default().fg(inks.off).add_modifier(Modifier::BOLD),
        ));
    }
    if run.climbed {
        spans.push(Span::styled(format!("  +5 \u{2192} \u{2669}={bpm}"), Style::default().fg(theme::glow().beat).add_modifier(Modifier::BOLD)));
    }
    if run.new_best {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!(" NEW BEST \u{2669}={} ", bpm - if run.climbed { 5 } else { 0 }),
            Style::default().bg(theme::glow().beat).fg(theme::key_ink()).add_modifier(Modifier::BOLD),
        ));
    }
    Line::from(spans)
}

/// The verdict on the note just played, one word where the eye already is.
/// A wrong note gets no word: its key is red under the finger.
pub(super) fn verdict_word(v: Verdict, inks: &Inks) -> Option<Span<'static>> {
    let text = match v {
        Verdict::Perfect(_) => "PERFECT".to_string(),
        Verdict::Good(_) => "GOOD".to_string(),
        Verdict::Early(d) => format!("\u{25C2} EARLY {:.0}ms", d.abs()),
        Verdict::Late(d) => format!("LATE {d:.0}ms \u{25B8}"),
        Verdict::Wrong(_) => return None,
    };
    Some(Span::styled(text, Style::default().fg(inks.verdict(v)).add_modifier(Modifier::BOLD)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_app::practice::{build, Family, Hands};

    fn width(line: &Line) -> usize {
        line.spans.iter().map(|s| s.content.chars().count()).sum()
    }

    /// Every picture keeps to the width it is given, down to nothing.
    #[test]
    fn the_pictures_fit_their_width() {
        let ex = build(Family::MajorScale, 0, Hands::Right);
        let mut judge = Judge::new(ex.notes.clone(), Mode::Flow, 60, 90.0);
        judge.set_anchor(0);
        for (i, t) in ex.notes.iter().enumerate().take(6) {
            judge.note_on(t.note, (t.tick as u64 * 1_000_000 / 960) + (i as u64 * 9_000));
        }
        let inks = Inks::new();
        for w in [0usize, 1, 2, 3, 7, 40, 120] {
            assert!(width(&rep_strip(&judge, 6, w, &inks)) <= w.max(1));
            for line in scatter(&judge, w, 2, true, &inks) {
                assert_eq!(width(&line), w);
            }
            assert_eq!(width(&scatter_axis(w, 90.0, &inks)), w);
            assert_eq!(tempo_bar(w, 60, 120, Some(80), 90, &inks).iter().map(|s| s.content.chars().count()).sum::<usize>(), if w < 2 { 0 } else { w });
        }
    }

    /// A rep that is not clean says why, the wrong notes first.
    #[test]
    fn a_dirty_rep_says_why() {
        let r = RepReport { hit: 15, total: 16, wrong: 2, bias_ms: 0.0, spread_ms: 0.0, ioi_cv: 0.0, clean: false };
        assert_eq!(why_not_clean(&r, Mode::Flow), "2 wrong notes");
        let r = RepReport { wrong: 0, ..r };
        assert_eq!(why_not_clean(&r, Mode::Flow), "1 note missed");
        let r = RepReport { hit: 16, bias_ms: -60.0, ..r };
        assert_eq!(why_not_clean(&r, Mode::Flow), "rushed by 60ms");
    }
}
