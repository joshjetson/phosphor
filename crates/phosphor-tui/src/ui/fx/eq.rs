//! The eight-band parametric: its panel, its face, and its curve.
//!
//! # The curve
//!
//! Drawn from the EQ's own closed-form response rather than from anything
//! this file knows about filters: [`eq_from_natural_params`] builds the same
//! design the audio thread is running — at the same sample rate, which is
//! why the rate is threaded all the way here — and is asked for one point
//! per dot column. What is drawn is therefore what is heard, including every
//! matched-design correction that a hand-rolled bell drawing would have
//! missed. It takes every row the pane can spare, so a tall terminal gets a
//! tall curve.
//!
//! # One set of keys at every width
//!
//! `j`/`k` walk the bands, `h`/`l` move the band's frequency and `H`/`L` its
//! gain, whatever the width: the panel draws the bands as one strip of chips
//! however wide it is, so there is no second layout for the keys to follow.
//! Enter holds the band and opens its other controls — type, Q, slope, on —
//! for `j`/`k` to pick and `h`/`l` to turn.
//!
//! Numbers first, curve second: the curve is what the panel gives up first
//! when the pane is short, because a player can mix off the numbers and
//! cannot mix off a picture with no numbers under it.

use super::*;

use phosphor_app::fx::eq_from_natural_params;
use phosphor_dsp::fx::eq::{natural_param, q_to_octaves, BandType, ParametricEq, Slope, PARAM_COUNT};

use crate::ui::device::face::{self, Face, FaceKnob};
use crate::ui::hit::{Handle, Pull};
use crate::ui::kit::pictures::signal::Behind;
use crate::ui::kit::plot::{hz_at, hz_frac, plot, Dots};

/// Decibels the curve spans, above and below unity.
const CURVE_DB: f64 = 18.0;
/// Rows the curve needs before it is worth drawing at all.
const CURVE_MIN_ROWS: usize = 5;
/// How far from flat the selected band has to be before its own trace is
/// drawn over the composite. Below this it is doing nothing there, and
/// lighting the flat line either side of a bell picks out nothing at all.
const SOLO_FLOOR_DB: f64 = 0.25;

/// The control names, in the EQ's own order.
pub(crate) const CONTROL_NAMES: [&str; FxView::CONTROLS] = ["type", "freq", "gain", "q", "slope", "on"];

/// The controls of one band, as text, and whether each one does anything on
/// this band type.
///
/// The greying is the band type's own answer — [`BandType::uses_gain`] and
/// friends — so a control that reads as inert here is inert in the filter
/// too, and the key handler refuses to move it for the same reason.
struct BandCells {
    text: [String; FxView::CONTROLS],
    live: [bool; FxView::CONTROLS],
}

fn band_cells(params: &[f32], band: usize) -> BandCells {
    let at = |control: usize| params.get(band * FxView::CONTROLS + control).copied().unwrap_or(0.0);
    let ty = BandType::from_index(at(0) as usize);
    let on = at(5) >= 0.5;
    BandCells {
        text: [
            ty.short_name().to_string(),
            hz_label(at(1)),
            if ty.uses_gain() { format!("{:+.1}", at(2)) } else { "\u{2014}".into() },
            if ty.uses_q() { format!("{:.2}", at(3)) } else { "\u{2014}".into() },
            if ty.uses_slope() { format!("{:.0}", at(4)) } else { "\u{2014}".into() },
            if on { "\u{25CF}".into() } else { "\u{00b7}".into() },
        ],
        live: [true, true, ty.uses_gain(), ty.uses_q(), ty.uses_slope(), true],
    }
}

fn trim_of(params: &[f32]) -> f32 {
    params.get(PARAM_COUNT - 1).copied().unwrap_or(0.0)
}

/// The line that always survives: what the band under the cursor is doing,
/// spelled out — and which of its spans are numbers a drag turns: the
/// band's shape, frequency, gain, Q and slope, or the trim.
fn eq_readout(params: &[f32], view: &FxView, slot_index: usize) -> (Line<'static>, Vec<(usize, Control)>) {
    let mut spans = vec![
        Span::styled(" eq ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
    ];
    let mut numbers = Vec::new();
    if view.band >= FxView::TRIM {
        spans.push(Span::styled("\u{00b7} output trim ", theme::muted()));
        numbers.push((spans.len(), Control::EqParam(FxView::TRIM, 0)));
        spans.push(Span::styled(format!("{:+.1} dB", trim_of(params)), theme::normal()));
        return (Line::from(spans), numbers);
    }
    let band = view.band;
    let at = |control: usize| params.get(band * FxView::CONTROLS + control).copied().unwrap_or(0.0);
    let ty = BandType::from_index(at(0) as usize);
    let on = at(5) >= 0.5;
    spans.push(Span::styled(format!("\u{00b7} band {} ", band + 1), theme::muted()));
    // The type in words: "hpf" is a label for a chip, not a name anyone
    // knows a high-pass by.
    let lit = if on { theme::normal().add_modifier(Modifier::BOLD) } else { theme::dim() };
    let mut number = |spans: &mut Vec<Span<'static>>, control: usize, text: String, style: Style| {
        numbers.push((spans.len(), Control::EqParam(band, control)));
        spans.push(Span::styled(text, style));
    };
    number(&mut spans, 0, format!("{} ", ty.name()), lit);
    number(&mut spans, FxView::FREQ, format!("{} ", hz_label(at(1))), lit);
    if ty.uses_gain() {
        number(&mut spans, FxView::GAIN, format!("{:+.1} dB ", at(2)), theme::normal());
    }
    if ty.uses_q() {
        // Q means nothing to most people and octaves mean something to
        // everyone who has ever swept one.
        number(&mut spans, FxView::Q, format!("Q {:.2} ({:.1} oct) ", at(3), q_to_octaves(f64::from(at(3)))), theme::muted());
    }
    if ty.uses_slope() {
        number(&mut spans, 4, format!("{:.0} dB/oct ", at(4)), theme::muted());
    }
    if !ty.uses_gain() {
        // Said where the gain would be, so a player looking for it learns
        // why there is none rather than pressing a key that does nothing.
        spans.push(Span::styled("\u{00b7} no gain ", theme::dim()));
    }
    if !on {
        spans.push(Span::styled("\u{00b7} OFF \u{2014} o or any turn switches it on", theme::amber()));
    }
    (Line::from(spans), numbers)
}

/// The response curve, in braille, `rows` tall with a row of decade ticks
/// under it.
///
/// One dot column per half-cell across a log frequency axis, and the drawing
/// is clipped rather than the data: a band pushed past ±18 dB flattens
/// against the top of the window and its number goes on reading what it is.
///
/// Also answers where each band's number landed — its column and row —
/// for the hit map: the number is the band's handle.
pub(super) fn curve_lines(params: &[f32], sample_rate: f64, view: &FxView, width: usize, rows: usize) -> (Vec<Line<'static>>, Handles) {
    const LABEL: usize = 5;
    let mut handles = Handles::default();
    let plot_w = width.saturating_sub(LABEL);
    if plot_w < 8 || rows < CURVE_MIN_ROWS {
        return (Vec::new(), handles);
    }
    let dots_x = plot_w * 2;
    let dots_y = rows * 4;

    // The whole EQ, and the band under the cursor on its own. Two designs
    // rather than one: the highlight is *that band's* contribution, which is
    // not something the composite curve can be asked for.
    let composite = eq_from_natural_params(params, sample_rate);
    let solo = (view.band < FxView::TRIM).then(|| then_solo(params, view.band, sample_rate)).flatten();

    let mut cells: Vec<Vec<(char, Style)>> = (0..rows).map(|_| vec![(' ', theme::bg()); width]).collect();

    // Gridlines first, so the curve draws over them; every six decibels
    // where the curve is tall enough to space them, every twelve where not.
    for &(db, label) in grid_marks(rows) {
        let Some(row) = db_row(db, rows) else { continue };
        let style = if db == 0.0 {
            Style::default().fg(theme::grid_major()).bg(theme::bg_val())
        } else {
            Style::default().fg(theme::grid_minor()).bg(theme::bg_val())
        };
        let label_style = if db == 0.0 { theme::muted() } else { theme::dim() };
        for (i, ch) in format!("{label} ").chars().enumerate().take(LABEL) {
            cells[row][i] = (ch, label_style);
        }
        for cell in cells[row].iter_mut().skip(LABEL) {
            *cell = (if db == 0.0 { '\u{00b7}' } else { '\u{2508}' }, style);
        }
    }

    // The band's own frequency, as a vertical cursor.
    if view.band < FxView::TRIM {
        let hz = f64::from(params.get(view.band * FxView::CONTROLS + 1).copied().unwrap_or(1000.0));
        if let Some(x) = hz_column(hz, plot_w) {
            for row in &mut cells {
                let cell = &mut row[LABEL + x];
                *cell = (if cell.0 == ' ' { '\u{2502}' } else { cell.0 }, Style::default().fg(theme::amber_val()).bg(theme::bg_val()));
            }
        }
    }

    // The curve, on the shared braille plot. The selected band's own trace
    // is drawn only where the band does something: a band is flat outside
    // its own region, and a highlight that followed it there would light
    // the whole curve and pick nothing out. It is the stronger ink, so it
    // wins the cells the two share. A notch's exact centre is minus
    // infinity, and is a gap rather than a dot.
    let heights = |eq: &ParametricEq, shows: &dyn Fn(f64) -> bool| -> Vec<Option<f32>> {
        (0..dots_x)
            .map(|dx| {
                let db = eq.response_db(curve_hz(dx, dots_x));
                (db.is_finite() && shows(db)).then(|| db_dot(db, dots_y) as f32)
            })
            .collect()
    };
    let mut dots = Dots::new(plot_w, rows);
    dots.curve(&heights(&composite, &|_| true), theme::normal(), 1);
    if let Some(solo) = solo.as_ref() {
        let lit = theme::amber_bright().add_modifier(Modifier::BOLD);
        dots.curve(&heights(solo, &|db| db.abs() > SOLO_FLOOR_DB), lit, 2);
    }
    for (row, line) in cells.iter_mut().enumerate() {
        for column in 0..plot_w {
            if let Some(cell) = dots.cell(column, row) {
                line[LABEL + column] = cell;
            }
        }
    }

    // Each band's number, on the curve at its own frequency, the way a
    // parametric's nodes sit on its curve. The selected band goes on last,
    // so a neighbour in the same cell never covers it. A band that is off
    // is drawn too, as a bare number with no key under it — it adds
    // nothing to the curve, so it sits on it — and is picked and dragged
    // like any other: an EQ whose off bands cannot be seen is an EQ whose
    // high-pass nobody finds.
    let order = (0..FxView::TRIM).filter(|&b| b != view.band).chain((view.band < FxView::TRIM).then_some(view.band));
    for band in order {
        let at = |control: usize| f64::from(params.get(band * FxView::CONTROLS + control).copied().unwrap_or(0.0));
        let on = at(5) >= 0.5;
        let hz = at(1);
        let Some(x) = hz_column(hz, plot_w) else { continue };
        let db = composite.response_db(hz);
        if !db.is_finite() {
            continue;
        }
        let row = db_dot(db, dots_y) / 4;
        let style = match (band == view.band, on) {
            (true, true) => Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD),
            (false, true) => Style::default().fg(theme::bg_val()).bg(theme::normal_val()),
            (true, false) => Style::default()
                .fg(theme::amber_bright_val())
                .bg(theme::bg_val())
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            (false, false) => Style::default().fg(theme::dim_val()).bg(theme::bg_val()),
        };
        cells[row][LABEL + x] = (char::from(b'1' + band as u8), style);
        handles[band] = Some((LABEL + x, row));
    }

    let mut lines = grid_to_lines(cells);

    // Decade ticks, under the plot.
    let mut ticks = vec![(' ', theme::bg()); width];
    for (hz, label) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1000.0, "1k"), (2000.0, "2k"), (5000.0, "5k"), (10_000.0, "10k")] {
        // The in-between marks only where the axis is wide enough for them
        // to stand apart.
        let decade = matches!(label, "100" | "1k" | "10k");
        if !decade && plot_w < 60 {
            continue;
        }
        if let Some(x) = hz_column(hz, plot_w) {
            for (i, ch) in label.chars().enumerate() {
                if let Some(cell) = ticks.get_mut(LABEL + x + i) {
                    *cell = (ch, theme::dim());
                }
            }
        }
    }
    lines.extend(grid_to_lines(vec![ticks]));
    (lines, handles)
}

/// The gridlines and their labels: every six decibels where the curve is
/// tall enough to space them, every twelve where not.
fn grid_marks(rows: usize) -> &'static [(f64, &'static str)] {
    if rows >= 12 {
        &[(12.0, "+12"), (6.0, " +6"), (0.0, "  0"), (-6.0, " -6"), (-12.0, "-12")]
    } else {
        &[(12.0, "+12"), (0.0, "  0"), (-12.0, "-12")]
    }
}

/// Where each band's number sits on the curve, column and row, if drawn.
pub(super) type Handles = [Option<(usize, usize)>; FxView::TRIM];

/// The frequency at a dot column, log-spaced across the window.
fn curve_hz(dot_x: usize, dots_x: usize) -> f64 {
    hz_at(dot_x as f64 / (dots_x.max(2) - 1) as f64)
}

/// Which cell column a frequency falls in, or `None` when it is outside the
/// window the curve draws.
fn hz_column(hz: f64, plot_w: usize) -> Option<usize> {
    let t = hz_frac(hz).filter(|_| plot_w > 0)?;
    Some(((t * (plot_w - 1) as f64).round() as usize).min(plot_w - 1))
}

/// The text row a gridline sits on.
fn db_row(db: f64, rows: usize) -> Option<usize> {
    let t = (CURVE_DB - db) / (2.0 * CURVE_DB);
    let dot = (t * (rows * 4 - 1) as f64).round() as usize;
    (dot < rows * 4).then_some(dot / 4)
}

/// The dot row a level sits on, of `dots_y` from the top. Clipped, not
/// clamped away: a band driven past the window flattens on the edge of the
/// drawing and its number keeps saying what it is.
fn db_dot(db: f64, dots_y: usize) -> usize {
    let t = ((CURVE_DB - db) / (2.0 * CURVE_DB)).clamp(0.0, 1.0);
    ((t * (dots_y - 1) as f64).round() as usize).min(dots_y - 1)
}

/// The selected band on its own, for the highlighted trace — every other band
/// switched off in a copy of the parameters.
fn then_solo(params: &[f32], band: usize, sample_rate: f64) -> Option<ParametricEq> {
    let mut solo: Vec<f32> = params.to_vec();
    solo.resize(PARAM_COUNT, 0.0);
    if solo[band * FxView::CONTROLS + 5] < 0.5 {
        return None;
    }
    for other in (0..FxView::TRIM).filter(|&o| o != band) {
        solo[other * FxView::CONTROLS + 5] = 0.0;
    }
    solo[PARAM_COUNT - 1] = 0.0;
    Some(eq_from_natural_params(&solo, sample_rate))
}

/// The curve drawn into `area`, every row of it, the signal through the EQ
/// behind it while it plays — and each band's number a handle a click
/// picks and a drag moves, on the panel and the face alike.
fn curve(buf: &mut Buffer, area: Rect, (params, rate): (&[f32], f64), view: &FxView, behind: Option<Behind<'_>>, hits: &mut HitMap) {
    let (lines, handles) = curve_lines(params, rate, view, usize::from(area.width), usize::from(area.height.saturating_sub(1)));
    for (row, line) in lines.iter().enumerate() {
        buf.set_line(area.x, area.y + row as u16, line, area.width);
    }
    if !lines.is_empty() {
        if let Some(behind) = behind {
            crate::ui::kit::pictures::signal::tint(buf, plot_of(area), behind);
        }
        curve_picture(buf, area, (params, rate), view, &handles, behind);
    }
    let dots: Vec<((u16, u16), Handle)> = handles
        .iter()
        .enumerate()
        .filter_map(|(band, at)| {
            let (x, y) = (*at)?;
            Some(((area.x + x as u16, area.y + y as u16), dot(band, BandType::from_index(params.get(band * FxView::CONTROLS).copied().unwrap_or(0.0) as usize).uses_gain())))
        })
        .collect();
    crate::ui::hit::handles(hits, plot_of(area), &dots);
}

/// The handle of band `band`'s dot: across its frequency and up its gain,
/// each following the pointer on the curve's fixed scale — or, on a cut or
/// a pass, which have no gain, up its Q a step a row — and its Q on the
/// wheel. Drawn here and dragged by `mouse_handles`, so the two agree.
pub(crate) fn dot(band: usize, gain: bool) -> Handle {
    let up = if gain { Pull::follow(Control::EqParam(band, FxView::GAIN)) } else { Pull::step(Control::EqParam(band, FxView::Q)) };
    Handle { across: Some(Pull::follow(Control::EqParam(band, FxView::FREQ))), up: Some(up), wheel: Some(Control::EqParam(band, FxView::Q)) }
}

/// The plot inside a curve's `area`: right of the decibel labels, above
/// the frequency ticks.
fn plot_of(area: Rect) -> Rect {
    const LABEL: u16 = 5;
    Rect { x: area.x + LABEL, width: area.width.saturating_sub(LABEL), height: area.height.saturating_sub(1), ..area }
}

/// The curve's picture for a window, from the same designs, rows and
/// columns the cells were drawn from (see `eq_pixels`).
fn curve_picture(buf: &Buffer, area: Rect, (params, rate): (&[f32], f64), view: &FxView, handles: &Handles, behind: Option<Behind<'_>>) {
    let plot = plot_of(area);
    let rows = usize::from(plot.height);
    crate::pixels::add(buf, plot, crate::pixels::Takes::Plot, |pen| {
        let composite = eq_from_natural_params(params, rate);
        let solo = (view.band < FxView::TRIM).then(|| then_solo(params, view.band, rate)).flatten();
        let up = |db: f64| (db + CURVE_DB) / (2.0 * CURVE_DB);
        let whole = |x: f64| Some(composite.response_db(hz_at(x))).filter(|db| db.is_finite()).map(up);
        let solo_line = |x: f64| {
            let db = solo.as_ref()?.response_db(hz_at(x));
            (db.is_finite() && db.abs() > SOLO_FLOOR_DB).then(|| up(db))
        };
        let grid: Vec<(usize, bool)> = grid_marks(rows).iter().filter_map(|&(db, _)| Some((db_row(db, rows)?, db == 0.0))).collect();
        let cursor = (view.band < FxView::TRIM)
            .then(|| hz_frac(f64::from(params.get(view.band * FxView::CONTROLS + 1).copied().unwrap_or(1000.0))))
            .flatten();
        let on = |band: usize| params.get(band * FxView::CONTROLS + 5).copied().unwrap_or(0.0) >= 0.5;
        let cells: Vec<super::eq_pixels::Handle> = handles
            .iter()
            .enumerate()
            .filter_map(|(band, at)| {
                at.map(|(x, y)| super::eq_pixels::Handle {
                    x: area.x + x as u16,
                    y: area.y + y as u16,
                    selected: band == view.band,
                    on: on(band),
                })
            })
            .collect();
        let solo_ref: &dyn Fn(f64) -> Option<f64> = &solo_line;
        super::eq_pixels::picture(
            pen,
            &super::eq_pixels::EqPicture {
                plot,
                grid: &grid,
                cursor,
                unity: up(0.0),
                composite: &whole,
                solo: solo.is_some().then_some(solo_ref),
                handles: &cells,
                behind,
            },
        );
    });
}

/// The EQ's curve at a tile's size: the line alone.
pub(super) fn thumb(buf: &mut Buffer, area: Rect, params: &[f32], rate: f64, ink: Color) {
    let eq = eq_from_natural_params(params, rate);
    plot(buf, area, &|x| Some((eq.response_db(hz_at(x)) + CURVE_DB) / (2.0 * CURVE_DB)), Style::default().fg(ink), None);
}

/// The panel: the readout, the chain, the curve as tall as the pane
/// allows, and the band strip.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    let view = &nav.clip_view.fx;
    let focused = panel_focused(nav);
    let params = &slot.params;
    let rate = f64::from(nav.sample_rate.max(8_000));

    let (readout, numbers) = eq_readout(params, view, index);
    let readout = fit_line(readout, w);
    crate::ui::hit::spans(hits, Rect { height: 1, ..area }, &readout, &numbers);
    let mut top: Vec<Line> = vec![readout];
    if slot.bypass {
        top.push(Line::from(Span::styled("  bypassed \u{2014} b puts it back in the signal path", theme::dim())));
    }
    let top_rows = top.len() as u16;
    frame.render_widget(Paragraph::new(top), Rect { height: top_rows.min(area.height), ..area });
    let buf = frame.buffer_mut();
    let chain = crate::ui::device::chain::render(buf, Rect { y: area.y + top_rows, height: area.height.saturating_sub(top_rows), ..area }, nav, hits);
    let used = top_rows + chain;
    // The strip: the chips and the line under them.
    const STRIP: u16 = 2;
    let spare = area.height.saturating_sub(used + STRIP);
    if usize::from(spare) > CURVE_MIN_ROWS {
        let behind = super::signal::behind(nav, index);
        curve(buf, Rect { y: area.y + used, height: spare, ..area }, (params, rate), view, behind, hits);
    } else if let Some(behind) = super::signal::behind(nav, index).filter(|_| spare >= 2) {
        // Too short for the curve: the signal alone, under the chips.
        let rows = Rect { y: area.y + used + STRIP, height: spare, ..area };
        crate::ui::kit::pictures::signal::alone(buf, rows, behind);
    }
    let strip_y = area.y + used + if usize::from(spare) > CURVE_MIN_ROWS { spare } else { 0 };
    if usize::from(strip_y - area.y) < h {
        let (chips, bands) = band_chips(params, view, w, focused);
        buf.set_line(area.x, strip_y, &chips, area.width);
        // Each chip picks its band: the line is the lead-in, then a chip
        // and a gap a band.
        let mut x = area.x + chips.spans.first().map_or(0, |s| s.width() as u16);
        for (band, chip) in bands.zip(chips.spans.iter().skip(1).step_by(2)) {
            let width = chip.width() as u16;
            hits.add(Rect::new(x, strip_y, width, 1).intersection(area), Target::Control(Control::EqBand(band)));
            x += width + 1;
        }
    }
    if usize::from(strip_y + 1 - area.y) < h {
        let (detail, first) = band_detail(params, view, focused, w);
        let detail = fit_line(detail, w);
        buf.set_line(area.x, strip_y + 1, &detail, area.width);
        // A held band's controls, each its name and its value, where the
        // line put them: the lead-in, then a pair of spans a control.
        if view.locked && view.band < FxView::TRIM {
            let mut x = area.x + detail.spans.first().map_or(0, |s| s.width() as u16);
            for (control, pair) in detail.spans.get(1..).unwrap_or(&[]).chunks(2).enumerate() {
                let width = pair.iter().map(|s| s.width() as u16).sum();
                hits.add(Rect::new(x, strip_y + 1, width, 1).intersection(area), Target::Control(Control::EqHeld(first + control)));
                x += width;
            }
        }
    }
}

/// Every band as a chip — ` 5 B 3.2k ` — the cursor's lit, an off band dim,
/// and the trim last. Where they do not all fit, a window of them round
/// the cursor — which bands, answered with the line.
fn band_chips(params: &[f32], view: &FxView, width: usize, focused: bool) -> (Line<'static>, std::ops::Range<usize>) {
    let chip = |band: usize| -> (String, Style) {
        if band >= FxView::TRIM {
            return (format!(" trim {:+.1} ", trim_of(params)), theme::muted());
        }
        let cells = band_cells(params, band);
        let on = params.get(band * FxView::CONTROLS + 5).copied().unwrap_or(0.0) >= 0.5;
        let text = format!(" {} {} {} ", band + 1, cells.text[0], cells.text[1]);
        let tint = theme::track_color(band);
        let style = if on {
            Style::default().fg(theme::lighten(tint, 50)).bg(theme::blend(theme::bg_val(), tint, 25))
        } else {
            Style::default().fg(theme::dim_val()).bg(theme::lighten(theme::bg_val(), 4))
        };
        (text, style)
    };
    let lit = |style: Style, band: usize| {
        if band == view.band && focused {
            Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD)
        } else if band == view.band {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        }
    };
    let all: Vec<(String, Style)> = (0..=FxView::TRIM).map(chip).collect();
    let total: usize = all.iter().map(|(t, _)| t.chars().count() + 1).sum();
    // A window of chips round the cursor when they are too many for the
    // width: as many as fit, starting so the cursor's is among them.
    let (mut from, mut to) = (0, all.len());
    if total > width {
        from = view.band;
        to = view.band + 1;
        let fits = |a: usize, b: usize| all[a..b].iter().map(|(t, _)| t.chars().count() + 1).sum::<usize>() + 2 <= width;
        loop {
            let mut grew = false;
            if to < all.len() && fits(from, to + 1) {
                to += 1;
                grew = true;
            }
            if from > 0 && fits(from - 1, to) {
                from -= 1;
                grew = true;
            }
            if !grew {
                break;
            }
        }
    }
    let mut spans = vec![Span::styled(if from > 0 { "\u{2026}" } else { " " }, theme::dim())];
    for (band, (text, style)) in all.into_iter().enumerate().take(to).skip(from) {
        spans.push(Span::styled(text, lit(style, band)));
        spans.push(Span::styled(" ", theme::bg()));
    }
    if to <= FxView::TRIM {
        spans.push(Span::styled("\u{2026}", theme::dim()));
    }
    (Line::from(spans), from..to)
}

/// Under the chips: held, the band's six controls with the cursor's lit;
/// free, the keys. Where the held band's line is wider than `width` it
/// starts at a later control, so the cursor's is always on it — and
/// answers which control it starts at.
fn band_detail(params: &[f32], view: &FxView, focused: bool, width: usize) -> (Line<'static>, usize) {
    if view.band >= FxView::TRIM {
        let mut spans = vec![Span::styled(format!("  trim {:+.1} dB ", trim_of(params)), cell_style(true, view.locked, true, focused))];
        spans.push(Span::styled("  h/l turns it \u{00b7} j/k back to the bands", theme::dim()));
        return (Line::from(spans), 0);
    }
    if !view.locked {
        let line = Line::from(Span::styled(
            "  j/k band \u{00b7} h/l freq \u{00b7} o on/off \u{00b7} enter holds the band for the rest",
            theme::dim(),
        ));
        return (line, 0);
    }
    let cells = band_cells(params, view.band);
    let lead = format!("  band {} ", view.band + 1);
    let pair_w = |control: usize| CONTROL_NAMES[control].chars().count() + 2 + cells.text[control].chars().count();
    let cursor = view.control.min(FxView::CONTROLS - 1);
    let mut first = 0;
    while first < cursor && lead.chars().count() + (first..=cursor).map(pair_w).sum::<usize>() > width {
        first += 1;
    }
    let mut spans = vec![Span::styled(lead, theme::muted())];
    for (control, name) in CONTROL_NAMES.iter().enumerate().skip(first) {
        spans.push(Span::styled(format!(" {name} "), theme::dim()));
        spans.push(Span::styled(
            cells.text[control].clone(),
            cell_style(view.control == control, view.locked, cells.live[control], focused),
        ));
    }
    (Line::from(spans), first)
}

// ── The face ──

/// The EQ's eight knobs: which band, then its six controls, then the trim.
pub(crate) const FACE_KNOBS: [&str; 8] = ["band", "type", "freq", "gain", "q", "slope", "on", "trim"];

/// The EQ's face: the curve big, the band's controls as knobs.
pub(super) fn render_face(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, ink: Color, hits: &mut HitMap) {
    let view = &nav.clip_view.fx;
    let params = &slot.params;
    let rate = f64::from(nav.sample_rate.max(8_000));
    let band = view.band.min(FxView::TRIM - 1);
    let cells = band_cells(params, band);
    let at = |control: usize| params.get(band * FxView::CONTROLS + control).copied().unwrap_or(0.0);
    let ty = BandType::from_index(at(0) as usize);
    // Where a control's knob points, from its own published travel.
    let position = |index: usize, v: f32| natural_param(index).map_or((0.0, false), |p| natural_position(v, p.min, p.max));
    let slopes = Slope::choices_for(ty);
    let slope_at = slopes.iter().position(|s| f32::from(s.db_per_octave()) == at(4)).unwrap_or(0);
    let knob = |name: usize, (value, bipolar): (f32, bool), text: String, live: bool| FaceKnob {
        name: FACE_KNOBS[name].to_string(),
        value,
        bipolar,
        text,
        live,
        swing: None,
    };
    let control = |c: usize| band * FxView::CONTROLS + c;
    let knobs = vec![
        knob(0, (band as f32 / (FxView::TRIM - 1) as f32, false), (band + 1).to_string(), true),
        knob(1, (at(0) / (BandType::ALL.len() - 1) as f32, false), cells.text[0].clone(), true),
        knob(2, position(control(1), at(1)), cells.text[1].clone(), true),
        knob(3, position(control(2), at(2)), cells.text[2].clone(), cells.live[2]),
        knob(4, position(control(3), at(3)), cells.text[3].clone(), cells.live[3]),
        knob(5, (slope_at as f32 / slopes.len().saturating_sub(1).max(1) as f32, false), cells.text[4].clone(), cells.live[4]),
        knob(6, (at(5), false), if at(5) >= 0.5 { "on".into() } else { "off".into() }, true),
        knob(7, position(PARAM_COUNT - 1, trim_of(params)), format!("{:+.1}", trim_of(params)), true),
    ];
    let chain = crate::ui::device::chain::render(frame.buffer_mut(), area, nav, hits);
    let rest = Rect { y: area.y + chain, height: area.height.saturating_sub(chain), ..area };
    let (readout, numbers) = eq_readout(params, &FxView { band, ..view.clone() }, nav.clip_view.fx.slot.unwrap_or(0));
    // The face's curve is the panel's: its bands' dots drag, as the knobs
    // under it turn them.
    let behind = nav.clip_view.fx.slot.and_then(|slot| super::signal::behind(nav, slot));
    let picture = |buf: &mut Buffer, r: Rect, hits: &mut HitMap| curve(buf, r, (params, rate), &FxView { band, ..view.clone() }, behind, hits);
    face::draw(
        frame.buffer_mut(),
        rest,
        &Face {
            title: format!("EQ \u{00B7} 8 bands{}", if slot.bypass { " \u{00B7} bypassed" } else { "" }),
            pages: vec!["BANDS"],
            page: 0,
            knobs,
            selected: Some(view.face_knob.min(7)),
            readout,
            ink,
            picture: &picture,
            readout_controls: &numbers,
        },
        panel_focused(nav),
        hits,
        &Control::EqKnob,
    );
}
