//! The voice's pitch over the last seconds against the notes it may land
//! on: the notes as lines across — the chord's tones in the Wingman's
//! colour, the note being corrected to brighter — the pitch sung as a dim
//! trace and the pitch put out as a bright one over it. The view follows
//! the voice up and down; the names of the notes stand at the left where
//! there is room.
//!
//! In the terminal it is braille; in a window the same lines and traces
//! are drawn smooth, the corrected pitch glowing. The window draws what
//! the cells draw and no more: the same span, the same notes, the same
//! view.

use super::*;

use phosphor_app::fx::tune::lit_notes;
use phosphor_core::fx::{PitchHop, PITCH_HISTORY};
use phosphor_midi::note::NOTE_NAMES;

use crate::pixels::{Ink, Shape, Takes};
use crate::ui::kit::plot::Dots;
use crate::ui::kit::put_str;

/// The span drawn, in hops: 2.5 seconds at Tune's 2.67 ms hop.
const SPAN: usize = 937;
/// The gutter the note names take, where the picture is wide enough.
const GUTTER: u16 = 4;

/// What the picture shows, worked out once for the cells and the window.
struct View {
    /// Each dot column's pitch sung and pitch put out, as MIDI numbers.
    sung: Vec<Option<f64>>,
    out: Vec<Option<f64>>,
    /// The lowest note the view shows, and how many semitones it spans.
    low: f64,
    span: f64,
    /// The notes lit, the chord's among them, the note corrected to.
    allowed: u16,
    chord: u16,
    target: Option<u8>,
}

impl View {
    /// How high pitch `m` stands in the view, 0 at the bottom, 1 at the top.
    fn height(&self, m: f64) -> f64 {
        (m - self.low) / self.span
    }
}

/// The last `SPAN` hops, spread over `columns` dot columns: each column
/// the mean of the voiced hops in it.
fn columns(history: &[PitchHop], columns: usize) -> (Vec<Option<f64>>, Vec<Option<f64>>) {
    let mut sung = vec![None; columns];
    let mut out = vec![None; columns];
    if history.is_empty() || columns == 0 {
        return (sung, out);
    }
    // The newest at the right edge; an empty stretch at the left while the
    // history is short.
    let start = SPAN as isize - history.len() as isize;
    for c in 0..columns {
        let (from, to) = (c * SPAN / columns, ((c + 1) * SPAN / columns).max(c * SPAN / columns + 1));
        let mean = |pick: fn(&PitchHop) -> Option<f32>| {
            let (sum, n) = (from..to)
                .filter_map(|i| usize::try_from(i as isize - start).ok().and_then(|i| history.get(i)))
                .filter_map(pick)
                .fold((0.0, 0usize), |(s, n), v| (s + f64::from(v), n + 1));
            (n > 0).then(|| sum / n as f64)
        };
        sung[c] = mean(|h| h.input);
        out[c] = mean(|h| h.output);
    }
    (sung, out)
}

/// The view over a picture `dot_columns` across and `rows` high.
fn view(nav: &NavState, slot: &FxInstance, dot_columns: usize, rows: u16) -> View {
    let mut history = vec![PitchHop { input: None, output: None }; PITCH_HISTORY.min(SPAN)];
    let got = slot.pitch.as_ref().map_or(0, |m| m.history(&mut history));
    let (sung, out) = columns(&history[..got], dot_columns);
    let now = slot.pitch.as_ref().map(|m| m.now()).unwrap_or_default();
    // Centred on where the voice has been, or on the note it is being
    // corrected to, or on middle C's octave with nothing sung yet.
    let voiced: Vec<f64> = out.iter().flatten().copied().collect();
    let centre = if voiced.is_empty() { now.target.map_or(60.0, f64::from) } else { voiced.iter().sum::<f64>() / voiced.len() as f64 };
    // About a row and a half a semitone where there is room, so each
    // note's line stands clear of the next; an octave or so in a panel.
    let span = (f64::from(rows) * 0.7).clamp(6.0, 15.0);
    let song = lit_notes(&slot.params, &nav.chord_map, nav.playhead_ticks);
    // Played notes, while it plays to them, are the lines; nothing held
    // and the voice passing, there are none.
    let (allowed, chord) = match now.held {
        Some(held) if held != 0 => (held, 0),
        Some(_) if phosphor_dsp::fx::tune::no_note_of(&slot.params) == phosphor_dsp::fx::tune::NoNote::Pass => (0, 0),
        _ => (song.allowed, song.chord),
    };
    View { sung, out, low: centre.round() - span / 2.0, span, allowed, chord, target: now.target }
}

/// The picture over `area`, at any size from a chain tile's row up.
pub(in crate::ui::fx) fn picture(buf: &mut Buffer, area: Rect, nav: &NavState, slot: &FxInstance, ink: Color) {
    if area.width < 8 || area.height == 0 {
        return;
    }
    let gutter = if area.width >= 24 && area.height >= 3 { GUTTER } else { 0 };
    let plot = Rect { x: area.x + gutter, width: area.width - gutter, ..area };
    let mut dots = Dots::new(usize::from(plot.width), usize::from(plot.height));
    let v = view(nav, slot, dots.dw(), plot.height);
    let top = (dots.dh() - 1) as f64;
    let y_of = |m: f64| ((1.0 - v.height(m)) * top) as f32;
    // The notes lit, every other dot, and their names in the gutter.
    let (first, last) = (v.low.ceil() as i32, (v.low + v.span).floor() as i32);
    let mut named_rows = Vec::new();
    for n in first..=last {
        let class = n.rem_euclid(12) as usize;
        let bit = 1u16 << class;
        if v.allowed & bit == 0 {
            continue;
        }
        let y = y_of(f64::from(n)).round() as i32;
        let chord = v.chord & bit != 0;
        let here = v.target.is_some_and(|t| i32::from(t) == n);
        let style = if here {
            theme::bright()
        } else if chord {
            Style::default().fg(theme::wingman_key())
        } else {
            theme::dim()
        };
        for x in (0..dots.dw() as i32).step_by(if here { 1 } else { 3 }) {
            dots.set(x, y, style, 1);
        }
        let row = area.y + (y / 4) as u16;
        if gutter > 0 && !named_rows.contains(&row) {
            named_rows.push(row);
            put_str(buf, area.x, row, &format!("{:<3}", NOTE_NAMES[class]), style);
        }
    }
    let trace = |ms: &[Option<f64>]| -> Vec<Option<f32>> { ms.iter().map(|m| m.map(y_of)).collect() };
    dots.curve(&trace(&v.sung), theme::muted(), 2);
    dots.curve(&trace(&v.out), Style::default().fg(ink), 3);
    dots.blit(buf, plot.x, plot.y);
    smooth(buf, plot, &v, ink);
}

/// The same picture in full resolution, for a window: the notes as fine
/// lines, the voice sung a faint trace, the voice put out a bright line
/// with a glow round it.
fn smooth(buf: &Buffer, plot: Rect, v: &View, ink: Color) {
    crate::pixels::add(buf, plot, Takes::Braille, |pen| {
        use crate::ui::kit::pictures::smooth::span;
        let at = span(plot);
        let (first, last) = (v.low.ceil() as i32, (v.low + v.span).floor() as i32);
        for n in first..=last {
            let bit = 1u16 << n.rem_euclid(12);
            if v.allowed & bit == 0 {
                continue;
            }
            let y = at[1] + (1.0 - v.height(f64::from(n)) as f32) * (at[3] - at[1]);
            let here = v.target.is_some_and(|t| i32::from(t) == n);
            let colour = if v.chord & bit != 0 { theme::wingman_key() } else { theme::dim_val() };
            let colour = if here { theme::bright_val() } else { colour };
            pen.shape(Shape::Line { at: [at[0], y, at[2], y], width: if here { 1.5 } else { 1.0 }, ink: Ink::faded(colour, if here { 230 } else { 140 }) });
        }
        let heights = |ms: &[Option<f64>]| -> Vec<f32> {
            ms.iter().map(|m| m.map_or(crate::pixels::GAP, |m| (1.0 - v.height(m).clamp(0.0, 1.0)) as f32)).collect()
        };
        let sung = pen.points(heights(&v.sung));
        pen.shape(Shape::Curve { at, points: sung, width: 1.2, ink: Ink::faded(theme::muted().fg.unwrap_or(ink), 170) });
        let out = pen.points(heights(&v.out));
        pen.shape(Shape::Curve { at, points: out, width: 6.0, ink: Ink::faded(ink, 60) });
        pen.shape(Shape::Curve { at, points: out, width: 2.0, ink: Ink::solid(ink) });
    });
}
