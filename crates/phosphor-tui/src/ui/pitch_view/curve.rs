//! The take's pitch through its notes: as it was sung, a faint trace — the
//! ghost a moved note leaves behind — and as it sings now, bright over the
//! blobs. Braille in the terminal, four dots a semitone; smooth lines in a
//! window, the pitch sung now glowing.

use phosphor_app::retune::TakeNotes;
use phosphor_dsp::retune::{midi_of, Analysis};

use super::Plot;
use crate::pixels::{Ink, Shape, Takes, GAP};
use crate::ui::kit::plot::Dots;
use crate::ui::*;

/// Dots down a row.
const DOTS_PER_ROW: f64 = 4.0;

/// Each dot column's pitch as sung and as it sings now, MIDI numbers.
fn traces(plot: &Plot, notes: &TakeNotes, heard: &Analysis, columns: usize) -> (Vec<Option<f64>>, Vec<Option<f64>>) {
    let mut sung = Vec::with_capacity(columns);
    let mut now = Vec::with_capacity(columns);
    // The notes run in order, so the note a column is in is found by
    // walking on from the last column's.
    let mut at = 0usize;
    for c in 0..columns {
        let frame = plot.frame_at((c as f64 + 0.5) / 2.0);
        let m = heard.contour.hz_at(frame).map(midi_of);
        while at + 1 < notes.notes.len() && notes.notes[at].end as f64 <= frame {
            at += 1;
        }
        let inside = notes.notes.get(at).filter(|n| (n.start as f64..n.end as f64).contains(&frame));
        sung.push(m);
        now.push(match (m, inside) {
            (Some(m), Some(n)) => Some(n.pitch() + n.drift * (m - n.centre)),
            (m, _) => m,
        });
    }
    (sung, now)
}

/// Both traces over the grid, the one sung now in `ink`.
pub(super) fn draw(buf: &mut ratatui::buffer::Buffer, plot: &Plot, notes: &TakeNotes, heard: &Analysis, ink: Color) {
    let (w, h) = (usize::from(plot.rect.width), plot.rows);
    let mut dots = Dots::new(w, h);
    let (sung, now) = traces(plot, notes, heard, dots.dw());
    let y_of = |m: f64| (plot.depth(m) * DOTS_PER_ROW - 0.5) as f32;
    let trace = |ms: &[Option<f64>]| -> Vec<Option<f32>> { ms.iter().map(|m| m.map(y_of)).collect() };
    dots.curve(&trace(&sung), theme::muted(), 1);
    dots.curve(&trace(&now), theme::bright(), 2);
    dots.blit(buf, plot.rect.x, plot.rect.y);
    smooth(buf, plot, &sung, &now, ink);
}

/// The same two lines in full resolution, for a window.
fn smooth(buf: &ratatui::buffer::Buffer, plot: &Plot, sung: &[Option<f64>], now: &[Option<f64>], ink: Color) {
    let area = Rect { height: plot.rows as u16, ..plot.rect };
    crate::pixels::add(buf, area, Takes::Braille, |pen| {
        let at = crate::ui::kit::pictures::smooth::span(area);
        let heights = |ms: &[Option<f64>]| -> Vec<f32> {
            ms.iter().map(|m| m.map_or(GAP, |m| (plot.depth(m) / plot.rows as f64).clamp(0.0, 1.0) as f32)).collect()
        };
        let faint = pen.points(heights(sung));
        pen.shape(Shape::Curve { at, points: faint, width: 1.2, ink: Ink::faded(theme::muted().fg.unwrap_or(ink), 170) });
        let bright = pen.points(heights(now));
        pen.shape(Shape::Curve { at, points: bright, width: 6.0, ink: Ink::faded(ink, 60) });
        pen.shape(Shape::Curve { at, points: bright, width: 2.0, ink: Ink::solid(theme::bright_val()) });
    });
}
