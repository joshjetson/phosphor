//! The effects' pictures: the compressor's transfer curve and the gain it
//! has been taking off, the tape's hysteresis loop, the delay's repeats, and
//! the reverb's decay.

use phosphor_dsp::fx::compressor::{static_output_of, PARAM_THRESHOLD_DB};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::super::plot::{plot, sample, Dots};
use super::super::put_str;
use super::{curve_cell, grid, labelled, marker, rule, smooth_fx, too_small};
use crate::pixels::{self, Takes};
use crate::theme::{self, blend, lighten};

// ── Compressor ──

/// The transfer curve's window, both axes, in dB.
const COMP_LOW_DB: f64 = -60.0;
const COMP_HIGH_DB: f64 = 6.0;

/// Input across and output up, −60 to +6 dB: the 1:1 line dotted, the
/// threshold ruled, the curve from the compressor's own parameters, and
/// the live input as a dot riding it — makeup as heard, none from the
/// automatic while another track is the key. Answers the cell where the
/// threshold's rule meets the curve, the knee a hand takes hold of, on a
/// picture big enough to be labelled.
pub(crate) fn transfer(buf: &mut Buffer, area: Rect, params: &[f32], input_db: Option<f32>, ink: Color, hot: bool, keyed: bool) -> Option<(u16, u16)> {
    if too_small(area, 4, 1) {
        return None;
    }
    let words = labelled(area);
    let threshold_db = params.get(PARAM_THRESHOLD_DB).copied().unwrap_or(0.0);
    const LABEL: u16 = 4;
    let rows = if words { Rect { height: area.height - 1, ..area } } else { area };
    let plot_area = if words { Rect { x: area.x + LABEL, width: area.width - LABEL, ..rows } } else { rows };
    let frac = |db: f64| (db - COMP_LOW_DB) / (COMP_HIGH_DB - COMP_LOW_DB);
    let db_at = |x: f64| COMP_LOW_DB + (COMP_HIGH_DB - COMP_LOW_DB) * x;
    let accent = theme::glow().accent;
    if words {
        grid(buf, rows, LABEL, &[(frac(0.0), "  0"), (frac(-20.0), "-20"), (frac(-40.0), "-40")]);
        let tx = plot_area.x + (frac(f64::from(threshold_db)).clamp(0.0, 1.0) * f64::from(plot_area.width - 1)) as u16;
        rule(buf, plot_area, tx, '\u{2506}', if hot { blend(theme::bg_val(), accent, 75) } else { lighten(theme::bg_val(), 16) });
        // Unity, every third dot: what the curve leaves when nothing is done.
        let mut unity = Dots::new(usize::from(plot_area.width), usize::from(plot_area.height));
        let ys = sample(unity.dw(), unity.dh(), &|x| Some(frac(db_at(x))));
        for (x, y) in ys.iter().enumerate().filter(|(i, _)| i % 3 == 0) {
            if let Some(y) = y {
                unity.set(x as i32, y.round() as i32, Style::default().fg(lighten(theme::bg_val(), 34)), 1);
            }
        }
        unity.blit(buf, plot_area.x, plot_area.y);
    }
    let curve = |x: f64| Some(frac(static_output_of(params, db_at(x), keyed)));
    let line = if hot { accent } else { ink };
    plot(buf, plot_area, &curve, Style::default().fg(line), words.then(|| blend(theme::bg_val(), ink, 30)));
    let live = input_db.filter(|db| db.is_finite() && f64::from(*db) >= COMP_LOW_DB).map(|input| {
        (frac(f64::from(input)), frac(static_output_of(params, f64::from(input), keyed)))
    });
    if let Some((x, y)) = live {
        marker(buf, plot_area, x, y);
    }
    pixels::add(buf, plot_area, Takes::Plot, |pen| {
        let levels = [frac(0.0), frac(-20.0), frac(-40.0)];
        let threshold = words.then(|| frac(f64::from(threshold_db)).clamp(0.0, 1.0));
        let levels: &[f64] = if words { &levels } else { &[] };
        smooth_fx::transfer(pen, &smooth_fx::Transfer { plot: plot_area, levels, threshold, curve: &curve, live, line, hot });
    });
    if !words {
        return None;
    }
    put_str(buf, plot_area.x, area.bottom() - 1, "in -60", theme::dim());
    let right = "0 dB";
    let at = plot_area.x + plot_area.width.saturating_sub(right.len() as u16 + 4);
    put_str(buf, at, area.bottom() - 1, right, theme::dim());
    // On the threshold's rule, as it was drawn.
    let knee = frac(f64::from(threshold_db)).clamp(0.0, 1.0);
    let (_, y) = curve_cell(plot_area, knee, curve(knee).unwrap_or(0.0));
    Some((plot_area.x + (knee * f64::from(plot_area.width - 1)) as u16, y))
}

/// The gain reduction of the last few seconds, oldest on the left, hanging
/// from the top: where the compressor has been working. `history` is the
/// reduction in dB (positive), oldest first, one entry per dot column, and
/// `span_db` is the depth of the window.
pub(crate) fn gr_history(buf: &mut Buffer, area: Rect, history: impl ExactSizeIterator<Item = f32>, span_db: f32) {
    if area.width == 0 || area.height == 0 || span_db <= 0.0 {
        return;
    }
    let g = theme::glow();
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    let (dw, dh) = (dots.dw(), dots.dh());
    // The newest reading at the right edge.
    let len = history.len();
    let skip = len.saturating_sub(dw);
    let from = dw.saturating_sub(len);
    // In a window, the depths again for the smooth picture; nothing kept
    // in a terminal.
    let mut depths = pixels::on().then(Vec::new);
    for (i, gr) in history.skip(skip).enumerate() {
        let depth = (gr.max(0.0) / span_db).min(1.0);
        if let Some(d) = depths.as_mut() {
            d.push(depth);
        }
        let ink = Style::default().fg(blend(g.meter_mid, g.meter_hot, (depth * 100.0) as u16));
        for y in 0..(depth * dh as f32).round() as i32 {
            dots.set((from + i) as i32, y, ink, 1);
        }
    }
    dots.blit(buf, area.x, area.y);
    if let Some(depths) = depths {
        pixels::add(buf, area, Takes::Plot, |pen| smooth_fx::gain_reduction(pen, area, &depths, dw));
    }
}

// ── Delay ──

/// Repeats past this far down are not drawn: a tap at −60 dB is gone.
const TAPS_FLOOR_DB: f64 = -60.0;

/// The delay's repeats: a bar at each multiple of the time, each one the
/// feedback quieter than the last, across `span` seconds. With `ping_pong`
/// the repeats alternate above and below the middle, left and right.
/// `feedback` is the fraction each repeat keeps (1.0 is unity).
pub(crate) fn taps(buf: &mut Buffer, area: Rect, time_s: f64, feedback: f64, ping_pong: bool, span_s: f64, ink: Color) {
    if too_small(area, 4, 1) || time_s <= 0.0 || span_s <= 0.0 {
        return;
    }
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    let (dw, dh) = (dots.dw() as f64, dots.dh() as i32);
    let mid = dh / 2;
    let style = Style::default().fg(ink);
    let mut level = 1.0f64;
    let mut n = 1;
    let mut bars = pixels::on().then(Vec::new);
    while f64::from(n) * time_s <= span_s {
        let db = 20.0 * level.max(1e-9).log10();
        if db < TAPS_FLOOR_DB {
            break;
        }
        let x = (f64::from(n) * time_s / span_s * (dw - 1.0)).round() as i32;
        let reach = (1.0 - db / TAPS_FLOOR_DB).clamp(0.0, 1.0);
        if let Some(bars) = bars.as_mut() {
            bars.push((f64::from(n) * time_s / span_s, reach));
        }
        if ping_pong {
            let len = (reach * f64::from(mid - 1)).round() as i32;
            for k in 0..=len {
                let y = if n % 2 == 1 { mid - 1 - k } else { mid + k };
                dots.set(x, y, style, 1);
            }
        } else {
            let len = (reach * f64::from(dh - 1)).round() as i32;
            for k in 0..=len {
                dots.set(x, dh - 1 - k, style, 1);
            }
        }
        level *= feedback.min(1.0);
        if feedback <= 0.0 {
            break;
        }
        n += 1;
    }
    // The dry hit at zero, so the gap before the first repeat reads as time.
    for y in 0..dh {
        dots.set(0, y, Style::default().fg(lighten(theme::bg_val(), 30)), 0);
    }
    dots.blit(buf, area.x, area.y);
    if let Some(bars) = bars {
        pixels::add(buf, area, Takes::Plot, |pen| smooth_fx::taps(pen, area, &bars, ping_pong, ink));
    }
}

// ── Tape ──

/// How far up and down the tape's loop is drawn, in units of full scale:
/// room over the top for a medium that comes back a little hot.
const LOOP_REACH: f64 = 1.25;

/// The loop a tape's medium traces, input across and output up, both
/// centred: `points` going round it, joined, so the width of the loop and
/// the bend at its ends are what drive, saturation and bias are doing.
pub(crate) fn hysteresis_loop(buf: &mut Buffer, area: Rect, points: &[(f64, f64)], ink: Color) {
    if too_small(area, 4, 1) || points.len() < 2 {
        return;
    }
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    let (dw, dh) = (dots.dw() as f64 - 1.0, dots.dh() as f64 - 1.0);
    let at = |&(input, output): &(f64, f64)| {
        let y = (output / LOOP_REACH).clamp(-1.0, 1.0);
        (((input + 1.0) / 2.0 * dw).round() as i32, ((1.0 - y) / 2.0 * dh).round() as i32)
    };
    let style = Style::default().fg(ink);
    for pair in points.windows(2) {
        dots.line(at(&pair[0]), at(&pair[1]), style, 1);
    }
    dots.blit(buf, area.x, area.y);
    pixels::add(buf, area, Takes::Plot, |pen| {
        let place = |&(input, output): &(f64, f64)| (((input + 1.0) / 2.0) as f32, ((1.0 + (output / LOOP_REACH).clamp(-1.0, 1.0)) / 2.0) as f32);
        let points: Vec<(f32, f32)> = points.iter().map(place).collect();
        smooth_fx::tape_loop(pen, area, &points, ink);
    });
}

// ── Reverb ──

/// A reverb's decay, drawn as the shape its settings ask for rather than a
/// measurement of it: silence through the pre-delay, early reflections as
/// ticks as dense as the size makes them, then the level falling 60 dB over
/// the decay time — and the highs falling faster, where the damping takes
/// them. Labelled a sketch on the picture, because it is one.
pub(crate) fn decay_sketch(
    buf: &mut Buffer,
    area: Rect,
    predelay_s: f64,
    decay_s: f64,
    size: f64,
    high_decay_s: f64,
    ink: Color,
) {
    if too_small(area, 6, 1) || decay_s <= 0.0 {
        return;
    }
    let span = predelay_s + decay_s * 1.1;
    let level = |t: f64, rt60: f64| {
        if t < predelay_s {
            None
        } else {
            Some((1.0 - (t - predelay_s) / rt60.max(1e-3)).max(0.0))
        }
    };
    let words = labelled(area);
    let plot_area = if words { Rect { height: area.height - 1, ..area } } else { area };
    let highs = blend(theme::bg_val(), ink, 55);
    let high_level = |x: f64| level(x * span, high_decay_s).filter(|y| *y > 0.0);
    let main_level = |x: f64| level(x * span, decay_s);
    plot(buf, plot_area, &high_level, Style::default().fg(highs), None);
    plot(buf, plot_area, &main_level, Style::default().fg(ink), words.then(|| blend(theme::bg_val(), ink, 30)));
    // Early reflections: ticks along the start, closer together as the room
    // gets smaller.
    let mut dots = Dots::new(usize::from(plot_area.width), usize::from(plot_area.height));
    let dw = dots.dw() as f64;
    let start = predelay_s / span * dw;
    let gap = (2.0 + size.clamp(0.0, 1.0) * 6.0).max(1.0);
    let early: [f64; 6] = std::array::from_fn(|i| start + i as f64 * gap);
    for x in early {
        dots.set(x.round() as i32, (dots.dh() - 1) as i32, Style::default().fg(ink), 1);
        dots.set(x.round() as i32, (dots.dh() - 2) as i32, Style::default().fg(ink), 1);
    }
    dots.blit(buf, plot_area.x, plot_area.y);
    pixels::add(buf, plot_area, Takes::Plot, |pen| {
        let early = early.map(|x| x.round() / (dw - 1.0).max(1.0));
        smooth_fx::decay(pen, &smooth_fx::Decay { plot: plot_area, level: &main_level, highs: &high_level, early: &early, ink });
    });
    if words {
        put_str(buf, area.x, area.bottom() - 1, "sketch", theme::dim());
        let end = format!("{decay_s:.1} s");
        put_str(buf, area.right().saturating_sub(end.len() as u16), area.bottom() - 1, &end, theme::dim());
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::drawn;
    use super::*;
    use phosphor_dsp::fx::compressor::default_natural_params;

    /// Each draws at a panel's size and a tile's, and survives no room.
    #[test]
    fn every_effect_picture_draws_and_survives_no_room() {
        let params = default_natural_params();
        let ink = Color::Rgb(90, 160, 170);
        for area in [Rect::new(0, 0, 30, 6), Rect::new(0, 0, 80, 14), Rect::new(0, 0, 10, 2), Rect::new(0, 0, 3, 1), Rect::new(0, 0, 0, 0)] {
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 14));
            transfer(&mut buf, area, &params, Some(-9.0), ink, false, false);
            gr_history(&mut buf, area, [0.0, 2.0, 6.0, 12.0, 30.0].into_iter(), 12.0);
            taps(&mut buf, area, 0.3, 0.5, true, 2.0, ink);
            decay_sketch(&mut buf, area, 0.02, 2.0, 0.5, 1.2, ink);
            hysteresis_loop(&mut buf, area, &[(-1.0, -0.9), (0.0, 0.3), (1.0, 0.9), (0.0, -0.3), (-1.0, -0.9)], ink);
            if area.width >= 10 {
                assert!(drawn(&buf) > 0, "{area:?} drew nothing");
            }
        }
    }

    /// A repeat lands at each multiple of the delay time, and each is
    /// shorter than the last.
    #[test]
    fn the_repeats_fall_by_the_feedback() {
        let area = Rect::new(0, 0, 40, 4);
        let mut buf = Buffer::empty(area);
        taps(&mut buf, area, 0.5, 0.5, false, 2.0, Color::Rgb(9, 9, 9));
        let height = |x: u16| (0..4).filter(|&y| buf[(x, y)].symbol() != " ").count();
        let first = (((0.5 / 2.0) * 79.0f64).round() / 2.0) as u16;
        let second = (((1.0 / 2.0) * 79.0f64).round() / 2.0) as u16;
        assert!(height(first) > 0 && height(second) > 0);
        assert!(height(first) >= height(second));
    }
}
