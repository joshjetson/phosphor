//! The pictures a panel draws beside its knobs: an envelope, a filter's
//! response, a compressor's transfer curve and the gain it has been taking
//! off, and an LFO's shape.
//!
//! Each is computed from the same arithmetic the sound is — the synth's
//! envelope and ladder in closed form, the compressor's static curve, the
//! LFO's own shape function — the way the EQ's curve is drawn from the EQ's
//! design. A picture that is a sketch of the sound rather than the sound is
//! one a player learns to stop believing. Each draws into any rectangle, so
//! a panel's small picture and a device page's big one are the same code.

use phosphor_core::modulation::Shape;
use phosphor_dsp::fx::compressor::{static_output_of, PARAM_THRESHOLD_DB};
use phosphor_dsp::synth::{ladder_response_db, EnvShape};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use super::plot::{hz_at, hz_frac, plot, sample, Dots};
use super::{put_char, put_str};
use crate::theme::{self, blend, lighten};

/// A vertical rule down `area` at column `x`, under whatever is drawn later.
fn rule(buf: &mut Buffer, area: Rect, x: u16, ch: char, fg: Color) {
    for y in area.top()..area.bottom() {
        put_char(buf, x, y, ch, Style::default().fg(fg).bg(theme::bg_val()));
    }
}

/// A bright dot on a curve: where a held voice, the live input or the LFO
/// is right now.
fn marker(buf: &mut Buffer, area: Rect, x_frac: f64, y_frac: f64) {
    let x = area.x + (x_frac.clamp(0.0, 1.0) * f64::from(area.width.saturating_sub(1))).round() as u16;
    let y = area.y + ((1.0 - y_frac.clamp(0.0, 1.0)) * f64::from(area.height.saturating_sub(1))).round() as u16;
    if buf.area.contains((x, y).into()) {
        let c = &mut buf[(x, y)];
        c.set_char('\u{25CF}').set_fg(theme::playhead_fg());
        c.modifier.insert(Modifier::BOLD);
    }
}

/// Labelled gridlines at fractions of the height (0 at the bottom).
fn grid(buf: &mut Buffer, area: Rect, label_w: u16, rows: &[(f64, &str)]) {
    for (f, label) in rows {
        let y = area.y + ((1.0 - f) * f64::from(area.height.saturating_sub(1))).round() as u16;
        for x in area.x + label_w..area.right() {
            put_char(buf, x, y, '\u{2508}', Style::default().fg(theme::grid_minor()).bg(theme::bg_val()));
        }
        put_str(buf, area.x, y, label, theme::dim());
    }
}

/// Room for a picture: a plot needs a few cells each way to mean anything.
fn too_small(area: Rect, w: u16, h: u16) -> bool {
    area.width < w || area.height < h
}

// ── Envelope ──

/// The stages, for picking one out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
}

/// An envelope to time scale, with a stretch of held key in the middle so
/// the sustain has somewhere to be. `hot` is the stage under the cursor,
/// drawn in the accent; `live` is how far through the drawing a held voice
/// is, 0..1, marked on the curve.
pub(crate) fn envelope(buf: &mut Buffer, area: Rect, shape: &EnvShape, ink: Color, hot: Option<Stage>, live: Option<f64>) {
    if too_small(area, 8, 3) {
        return;
    }
    let plot_area = Rect { height: area.height - 1, ..area };
    let timed = shape.attack + shape.decay + shape.release;
    let hold = (timed * 0.25).max(0.05);
    let gate = shape.attack + shape.decay + hold;
    let total = gate + shape.release;
    let bounds = [0.0, shape.attack, shape.attack + shape.decay, gate, total].map(|t| t / total);
    // Headroom over the peak, so the top of the attack is not the frame.
    let level = |x: f64| Some(shape.level(gate, x * total) * 0.92);
    let glow = blend(theme::bg_val(), ink, 35);
    let ys = plot(buf, plot_area, &level, Style::default().fg(ink), Some(glow));
    let accent = theme::glow().accent;
    if let Some(stage) = hot {
        let i = stage as usize;
        let (a, b) = (bounds[i], bounds[i + 1]);
        let span = (ys.len().max(2) - 1) as f64;
        let only: Vec<Option<f32>> =
            ys.iter().enumerate().map(|(x, y)| y.filter(|_| (a..=b).contains(&(x as f64 / span)))).collect();
        let mut dots = Dots::new(usize::from(plot_area.width), usize::from(plot_area.height));
        dots.curve(&only, Style::default().fg(accent).add_modifier(Modifier::BOLD), 2);
        dots.blit(buf, plot_area.x, plot_area.y);
    }
    for (i, name) in ["A", "D", "S", "R"].iter().enumerate() {
        let x = area.x + ((bounds[i] + bounds[i + 1]) / 2.0 * f64::from(area.width)) as u16;
        let lit = hot.is_some_and(|s| s as usize == i);
        put_str(buf, x.min(area.right() - 1), area.bottom() - 1, name, if lit { Style::default().fg(accent).bg(theme::bg_val()) } else { theme::dim() });
    }
    if let Some(t) = live {
        marker(buf, plot_area, t, level(t).unwrap_or(0.0));
    }
}

// ── Filter ──

/// The window a filter is drawn in, in decibels.
const FILTER_TOP_DB: f64 = 18.0;
const FILTER_BOTTOM_DB: f64 = -36.0;

/// The ladder's response across 20 Hz to 20 kHz, the corner marked; `hot`
/// when a filter control is the one being turned.
pub(crate) fn filter(buf: &mut Buffer, area: Rect, corner_hz: f64, resonance: f64, sample_rate: f64, ink: Color, hot: bool) {
    if too_small(area, 12, 4) {
        return;
    }
    const LABEL: u16 = 4;
    let rows = Rect { height: area.height - 1, ..area };
    let plot_area = Rect { x: area.x + LABEL, width: area.width - LABEL, ..rows };
    let frac = |db: f64| (db - FILTER_BOTTOM_DB) / (FILTER_TOP_DB - FILTER_BOTTOM_DB);
    grid(buf, rows, LABEL, &[(frac(12.0), "+12"), (frac(0.0), "  0"), (frac(-24.0), "-24")]);
    let accent = theme::glow().accent;
    if let Some(t) = hz_frac(corner_hz) {
        let x = plot_area.x + (t * f64::from(plot_area.width - 1)) as u16;
        rule(buf, plot_area, x, '\u{2502}', if hot { blend(theme::bg_val(), accent, 70) } else { lighten(theme::bg_val(), 14) });
    }
    let line = if hot { accent } else { ink };
    let response = |x: f64| Some(frac(ladder_response_db(hz_at(x), corner_hz, resonance, sample_rate)));
    plot(buf, plot_area, &response, Style::default().fg(line), Some(blend(theme::bg_val(), line, 40)));
    decade_ticks(buf, plot_area, area.bottom() - 1);
}

/// 100, 1k and 10k under a frequency axis.
fn decade_ticks(buf: &mut Buffer, plot_area: Rect, y: u16) {
    for (hz, label) in [(100.0, "100"), (1_000.0, "1k"), (10_000.0, "10k")] {
        if let Some(t) = hz_frac(hz) {
            put_str(buf, plot_area.x + (t * f64::from(plot_area.width - 1)) as u16, y, label, theme::dim());
        }
    }
}

// ── Compressor ──

/// The transfer curve's window, both axes, in dB.
const COMP_LOW_DB: f64 = -60.0;
const COMP_HIGH_DB: f64 = 6.0;

/// Input across and output up, −60 to +6 dB: the 1:1 line dotted, the
/// threshold ruled, the curve from the compressor's own parameters, and
/// the live input as a dot riding it.
pub(crate) fn transfer(buf: &mut Buffer, area: Rect, params: &[f32], input_db: Option<f32>, ink: Color, hot: bool) {
    if too_small(area, 12, 4) {
        return;
    }
    let threshold_db = params.get(PARAM_THRESHOLD_DB).copied().unwrap_or(0.0);
    const LABEL: u16 = 4;
    let rows = Rect { height: area.height - 1, ..area };
    let plot_area = Rect { x: area.x + LABEL, width: area.width - LABEL, ..rows };
    let frac = |db: f64| (db - COMP_LOW_DB) / (COMP_HIGH_DB - COMP_LOW_DB);
    let db_at = |x: f64| COMP_LOW_DB + (COMP_HIGH_DB - COMP_LOW_DB) * x;
    grid(buf, rows, LABEL, &[(frac(0.0), "  0"), (frac(-20.0), "-20"), (frac(-40.0), "-40")]);
    let accent = theme::glow().accent;
    let tx = plot_area.x + (frac(f64::from(threshold_db)).clamp(0.0, 1.0) * f64::from(plot_area.width - 1)) as u16;
    rule(buf, plot_area, tx, '\u{2506}', if hot { blend(theme::bg_val(), accent, 75) } else { lighten(theme::bg_val(), 16) });
    // Unity, every third dot: what the curve leaves when nothing is done.
    let mut unity = Dots::new(usize::from(plot_area.width), usize::from(plot_area.height));
    let ys = sample(unity.dw(), unity.dh(), &|x| Some(frac(db_at(x))));
    let dotted: Vec<Option<f32>> = ys.iter().enumerate().map(|(i, y)| y.filter(|_| i % 3 == 0)).collect();
    for (x, y) in dotted.iter().enumerate() {
        if let Some(y) = y {
            unity.set(x as i32, y.round() as i32, Style::default().fg(lighten(theme::bg_val(), 34)), 1);
        }
    }
    unity.blit(buf, plot_area.x, plot_area.y);
    let curve = |x: f64| Some(frac(static_output_of(params, db_at(x))));
    plot(buf, plot_area, &curve, Style::default().fg(if hot { accent } else { ink }), Some(blend(theme::bg_val(), ink, 30)));
    if let Some(input) = input_db.filter(|db| db.is_finite()) {
        let x = frac(f64::from(input));
        marker(buf, plot_area, x, frac(static_output_of(params, f64::from(input))));
    }
    put_str(buf, plot_area.x, area.bottom() - 1, "in -60", theme::dim());
}

/// The gain reduction of the last few seconds, oldest on the left, hanging
/// from the top: where the compressor has been working. `history` is the
/// reduction in dB (positive), one entry per dot column, and `span_db` is the
/// depth of the window.
pub(crate) fn gr_history(buf: &mut Buffer, area: Rect, history: &[f32], span_db: f32) {
    if area.width == 0 || area.height == 0 || span_db <= 0.0 {
        return;
    }
    let g = theme::glow();
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    let (dw, dh) = (dots.dw(), dots.dh());
    // The newest reading at the right edge.
    let skip = history.len().saturating_sub(dw);
    let from = dw.saturating_sub(history.len());
    for (i, gr) in history.iter().skip(skip).enumerate() {
        let depth = (gr.max(0.0) / span_db).min(1.0);
        let ink = Style::default().fg(blend(g.meter_mid, g.meter_hot, (depth * 100.0) as u16));
        for y in 0..(depth * dh as f32).round() as i32 {
            dots.set((from + i) as i32, y, ink, 1);
        }
    }
    dots.blit(buf, area.x, area.y);
}

// ── LFO ──

/// `cycles` of an LFO's shape across the area, the middle ruled, and where
/// it is now (0..1 across the drawing) marked.
pub(crate) fn lfo(buf: &mut Buffer, area: Rect, shape: Shape, cycles: f64, seed: u32, ink: Color, now: Option<f64>) {
    if too_small(area, 6, 2) {
        return;
    }
    let mid = area.y + area.height / 2;
    for x in area.left()..area.right() {
        put_char(buf, x, mid, '\u{2508}', Style::default().fg(theme::grid_minor()).bg(theme::bg_val()));
    }
    let level = |x: f64| {
        let at = x * cycles;
        // The real shape, cycle number and all, so a sample-and-hold draws
        // the steps it will play. 0.46 keeps the peaks off the frame.
        Some(0.5 + 0.46 * f64::from(shape.level(at.fract(), at.floor() as i64, seed)))
    };
    plot(buf, area, &level, Style::default().fg(ink), None);
    if let Some(t) = now {
        marker(buf, area, t, level(t).unwrap_or(0.5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::compressor::default_natural_params;

    fn drawn(buf: &Buffer) -> usize {
        buf.content.iter().filter(|c| ('\u{2801}'..='\u{28FF}').contains(&c.symbol().chars().next().unwrap_or(' '))).count()
    }

    /// Every picture draws something at a panel's size and at a page's,
    /// and draws nothing — without a panic — where there is no room.
    #[test]
    fn every_picture_draws_and_survives_no_room() {
        let shape = EnvShape { attack: 0.05, decay: 0.3, sustain: 0.6, release: 0.5 };
        let params = default_natural_params();
        let ink = Color::Rgb(90, 160, 170);
        for area in [Rect::new(0, 0, 30, 6), Rect::new(0, 0, 80, 14), Rect::new(0, 0, 3, 1), Rect::new(0, 0, 0, 0)] {
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 14));
            envelope(&mut buf, area, &shape, ink, Some(Stage::Decay), Some(0.5));
            filter(&mut buf, area, 1_200.0, 0.6, 48_000.0, ink, true);
            transfer(&mut buf, area, &params, Some(-9.0), ink, false);
            gr_history(&mut buf, area, &[0.0, 2.0, 6.0, 12.0, 30.0], 12.0);
            lfo(&mut buf, area, Shape::SampleHold, 3.0, 7, ink, Some(0.3));
            if area.width >= 30 {
                assert!(drawn(&buf) > 0, "{area:?} drew nothing");
            }
        }
    }

    /// The filter's peak sits at its corner: with the resonance up, the
    /// highest dot is in the corner's column, not somewhere else.
    #[test]
    fn the_resonant_peak_is_at_the_corner() {
        let area = Rect::new(0, 0, 64, 12);
        let mut buf = Buffer::empty(area);
        let corner = 1_000.0;
        filter(&mut buf, area, corner, 0.8, 48_000.0, Color::Rgb(9, 9, 9), false);
        let braille = |x: u16, y: u16| buf[(x, y)].symbol().chars().next().is_some_and(|c| ('\u{2801}'..='\u{28FF}').contains(&c));
        let top = (0..area.height).find(|&y| (4..area.width).any(|x| braille(x, y))).unwrap();
        let xs: Vec<u16> = (4..area.width).filter(|&x| braille(x, top)).collect();
        let at = 4 + (hz_frac(corner).unwrap() * 59.0) as u16;
        assert!(xs.iter().any(|&x| x.abs_diff(at) <= 2), "peak at {xs:?}, corner at {at}");
    }
}
