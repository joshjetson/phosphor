//! One strip of the mixer, top to bottom as a console's: the header, what
//! plays on it, EQ IN and the low cut, HIGH, MID with its frequency and
//! LOW, the sends (a return's pre/post switch in their place), the pan,
//! mute, solo and arm, and the fader on the ruler its stereo meter shares,
//! its level under it. The master's: its loudness where the EQ would be,
//! the mono check, mute, a wide meter with the limiter's reduction beside
//! it, and its fader.
//!
//! Each control is registered where it is drawn as the key it stands for
//! (see [`MixHit::Control`]); the cursor's is lit, and held it is drawn in
//! inverse, as a held knob on every panel is.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use phosphor_app::state::channel_eq::EqKnob;
use phosphor_app::state::mixer_view::MixControl;
use phosphor_app::state::TrackState;

use super::super::hit::{HitMap, MixHit, Target};
use super::super::kit::knob::{knob, KnobSize, Ring};
use super::super::kit::meter::{dbfs, fader_notch, fader_v, meter_v, peak_words, ruler_pos, ruler_row, send_bar, tall_color, Level, RULER_MARKS};
use super::super::kit::{put_char, put_str};
use super::Shape;
use crate::state::NavState;
use crate::theme;

/// Where each part of a strip stands, as rows of its area.
struct Rows {
    header: u16,
    device: Option<u16>,
    switches: u16,
    /// The EQ: three rings of three rows, or four text rows (H, M, f, L).
    eq: u16,
    sends: u16,
    pan: u16,
    buttons: u16,
    /// The meter's rows, the clip lights on the first.
    meter: (u16, u16),
    readout: u16,
}

impl Rows {
    fn of(area: Rect, shape: Shape) -> Self {
        let y = area.y;
        let tall = shape.tall;
        let device = tall.then_some(y + 1);
        let switches = y + 1 + u16::from(tall);
        let eq = switches + 1;
        let sends = eq + if tall { 9 } else { 4 };
        let pan = sends + shape.sends_rows;
        let buttons = pan + if tall { 3 } else { 1 };
        let readout = area.bottom().saturating_sub(1);
        let meter_top = buttons + 1;
        Self { header: y, device, switches, eq, sends, pan, buttons, meter: (meter_top, readout.saturating_sub(meter_top)), readout }
    }
}

/// What one strip's drawing needs to know.
struct Ctx<'a> {
    nav: &'a NavState,
    row: usize,
    track: &'a TrackState,
    tc: Color,
    /// The control the cursor is on, when it is on this strip, and whether
    /// it is held.
    cursor: Option<MixControl>,
    held: bool,
}

impl Ctx<'_> {
    /// How a control's words are drawn: lit under the cursor, inverse held.
    fn style(&self, control: MixControl, base: Style) -> Style {
        match self.cursor {
            Some(c) if c == control && self.held => {
                Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD)
            }
            Some(c) if c == control => theme::amber_bright().add_modifier(Modifier::BOLD),
            _ => base,
        }
    }

    /// Where `target` is now: its automation lane's value at the playhead
    /// (or its LFO's swing) — `base`, the setting, while the control is
    /// held, where the keys turn the setting.
    fn now(&self, target: phosphor_app::lfo::Target, base: f32, control: MixControl) -> f32 {
        let held = self.held && self.cursor == Some(control);
        crate::ui::lfo::Mark::strip_value(self.nav, self.track, target, base, held)
    }

    /// The mark an automated control wears beside its readout: red while
    /// its lane plays, amber while overridden.
    fn lane_mark(&self, target: phosphor_app::lfo::Target) -> Option<(char, Style)> {
        let lane = self.nav.automated(self.track, phosphor_app::envelope::Param::Control(target))?;
        // The panels' marks: `•` playing, hollow `◦` overridden.
        let (mark, colour) = if lane.overridden {
            ('\u{25E6}', theme::amber_val())
        } else {
            ('\u{2022}', theme::rec_active_val())
        };
        Some((mark, Style::default().fg(colour).bg(theme::bg_val())))
    }

    /// The colour a knob's ring is lit in: the selected knob's, the
    /// track's, or quiet while the EQ is out.
    fn ring(&self, control: MixControl) -> Color {
        if self.cursor == Some(control) {
            theme::glow().knob_lit
        } else if matches!(control, MixControl::Eq(_)) && (!self.track.eq.on || self.track.external_out().is_some()) {
            // Out, or on a hardware synth's strip, which has no sound here
            // to shape.
            theme::dim_val()
        } else {
            self.tc
        }
    }
}

/// Strip `row` into `area`.
pub(super) fn render(buf: &mut Buffer, area: Rect, nav: &NavState, row: usize, shape: Shape, hits: &mut HitMap) {
    let Some(track) = nav.tracks.get(row) else { return };
    let selected = row == nav.track_cursor;
    let ctx = Ctx {
        nav,
        row,
        track,
        tc: theme::track_color(track.color_index),
        cursor: selected.then(|| nav.mix_control()),
        held: selected && nav.mixer.held,
    };
    let rows = Rows::of(area, shape);
    if rows.meter.1 < 2 {
        return;
    }
    header(buf, area, &ctx, rows.header, hits);
    if let Some(y) = rows.device {
        let words = phosphor_app::state::elide_right(&super::super::track_header::device_words(nav, row), usize::from(area.width));
        put_str(buf, area.x, y, &words, Style::default().fg(theme::dim_color(ctx.tc, 70)).bg(theme::bg_val()));
    }
    // A strip grown past its twelve columns centres its knobs and buttons:
    // the extra width goes to the fader, the meters and the send bars.
    let body = match area.width.checked_sub(super::WIDE.0) {
        Some(spare) if spare > 0 && shape.wide() => Rect { x: area.x + spare / 2, width: super::WIDE.0, ..area },
        _ => area,
    };
    if track.is_master() {
        master_top(buf, area, &ctx, &rows, shape);
    } else {
        switches(buf, body, &ctx, rows.switches, hits);
        eq(buf, body, &ctx, rows.eq, shape, hits);
        sends(buf, area, &ctx, rows.sends, shape, hits);
        pan(buf, body, &ctx, rows.pan, shape, hits);
    }
    buttons(buf, if track.is_master() { area } else { body }, &ctx, rows.buttons, hits);
    meter_block(buf, area, &ctx, &rows, shape, hits);
}

/// A control's place registered: a click there is that control's. The
/// control under the cursor is lit there for a window's glow, brighter
/// while held.
fn hit(hits: &mut HitMap, ctx: &Ctx, rect: Rect, control: MixControl) {
    hits.add(rect, Target::Mixer(MixHit::Control(ctx.row, control)));
    if ctx.cursor == Some(control) {
        crate::pixels::light(rect, if ctx.held { crate::pixels::HELD } else { crate::pixels::FOCUS });
    }
}

/// The header: the strip's number (a return's letter, the master's M) and
/// its name, on the track's colour — solid where the cursor is.
fn header(buf: &mut Buffer, area: Rect, ctx: &Ctx, y: u16, hits: &mut HitMap) {
    let selected = ctx.cursor.is_some();
    let ground = if selected { ctx.tc } else { theme::clip_tint(ctx.tc, 28) };
    let style = Style::default().fg(theme::ink_on(ground)).bg(ground).add_modifier(Modifier::BOLD);
    let tag = ctx.nav.row_tag(ctx.row);
    let name = ctx.nav.strip_name(ctx.row);
    let room = usize::from(area.width).saturating_sub(tag.chars().count() + 1);
    let text = format!("{tag} {}", phosphor_app::state::elide_right(&name, room));
    for x in area.x..area.right() {
        put_char(buf, x, y, ' ', style);
    }
    put_str(buf, area.x, y, &text, style);
    // A track in a group wears the group's colour at its edge.
    if let Some(group) = ctx.nav.group_row(ctx.row).filter(|&g| g != ctx.row) {
        let gc = theme::track_color(ctx.nav.tracks[group].color_index);
        put_char(buf, area.x.saturating_sub(1), y, '\u{258C}', Style::default().fg(gc).bg(theme::bg_val()));
    }
    hits.add(Rect::new(area.x, y, area.width, 1), Target::Mixer(MixHit::Strip(ctx.row)));
}

/// A switch's word: lit as the tracks pane lights a cell that is on.
fn switch_style(on: bool, tc: Color) -> Style {
    if on { super::super::track_header::cell(true, false, tc) } else { theme::dim() }
}

/// EQ IN and the low cut.
fn switches(buf: &mut Buffer, area: Rect, ctx: &Ctx, y: u16, hits: &mut HitMap) {
    let eq = ctx.track.eq;
    let gap = if area.width >= 12 { 3 } else { 1 };
    let items = [(MixControl::EqIn, "EQ", eq.on), (MixControl::LowCut, "LC", eq.low_cut)];
    let mut x = area.x;
    for (control, word, on) in items {
        put_str(buf, x, y, word, ctx.style(control, switch_style(on, ctx.tc)));
        hit(hits, ctx, Rect::new(x, y, 2, 1), control);
        x += 2 + gap;
    }
}

/// HIGH, MID with its frequency, LOW: braille rings on a tall strip, a
/// row of words each on a short one.
fn eq(buf: &mut Buffer, area: Rect, ctx: &Ctx, y: u16, shape: Shape, hits: &mut HitMap) {
    let eq = ctx.track.eq;
    let value = |knob: EqKnob, base: Style| ctx.style(MixControl::Eq(knob), base);
    let quiet = if eq.on && ctx.track.external_out().is_none() { theme::normal() } else { theme::dim() };
    if shape.tall {
        let info = [(EqKnob::High, "12k"), (EqKnob::Mid, ""), (EqKnob::Low, "80")];
        for (i, (knob, corner)) in info.into_iter().enumerate() {
            let top = y + 3 * i as u16;
            ring(buf, ctx, (area.x, top), MixControl::Eq(knob), knob.fraction(&eq), knob.bipolar(), &knob.words(&eq), hits);
            put_str(buf, area.x + 7, top, knob.label(), value(knob, theme::muted()));
            hit(hits, ctx, Rect::new(area.x + 7, top, 4, 1), MixControl::Eq(knob));
            if knob == EqKnob::Mid {
                let words = EqKnob::Freq.words(&eq);
                put_str(buf, area.x + 7, top + 1, &words, value(EqKnob::Freq, quiet));
                hit(hits, ctx, Rect::new(area.x + 7, top + 1, 5, 1), MixControl::Eq(EqKnob::Freq));
            } else {
                put_str(buf, area.x + 7, top + 1, corner, theme::dim());
            }
        }
        return;
    }
    for (i, knob) in EqKnob::ALL.into_iter().enumerate() {
        let top = y + i as u16;
        let words = format!("{} {:>4}", knob.initial(), knob.words(&eq));
        let moved = if knob.is_moved(&eq) && eq.on { theme::normal().add_modifier(Modifier::BOLD) } else { quiet };
        put_str(buf, area.x, top, &words, value(knob, moved));
        hit(hits, ctx, Rect::new(area.x, top, area.width, 1), MixControl::Eq(knob));
    }
}

/// A knob ring at `(x, y)` for `control`, its value written in its gap.
#[allow(clippy::too_many_arguments)] // one knob's whole description
fn ring(buf: &mut Buffer, ctx: &Ctx, (x, y): (u16, u16), control: MixControl, value: f32, bipolar: bool, text: &str, hits: &mut HitMap) {
    let lit = ctx.ring(control);
    knob(buf, x, y, &Ring { value, bipolar, lit, text, size: KnobSize::Small, swing: None });
    if ctx.held && ctx.cursor == Some(control) {
        // Held: the value in inverse, as a held knob reads on every panel.
        let w = text.chars().count() as u16;
        let tx = x + (6 / 2u16).saturating_sub(w / 2);
        put_str(buf, tx, y + 2, text, ctx.style(control, theme::normal()));
    }
    hit(hits, ctx, Rect::new(x, y, 6, 3), control);
}

/// The sends: a row a return, the return's letter, a bar and the amount —
/// or, folded on a short screen, the send under the cursor (or the first).
/// A return has its pre/post switch here instead.
fn sends(buf: &mut Buffer, area: Rect, ctx: &Ctx, y: u16, shape: Shape, hits: &mut HitMap) {
    if ctx.track.return_slot().is_some() {
        let words = if ctx.track.pre_fader { "pre" } else { "post" };
        put_str(buf, area.x, y, words, ctx.style(MixControl::PrePost, switch_style(ctx.track.pre_fader, ctx.tc)));
        hit(hits, ctx, Rect::new(area.x, y, 4, 1), MixControl::PrePost);
        return;
    }
    let returns = ctx.nav.return_count();
    let wide = shape.wide();
    // The bar takes what the letter and the amount leave.
    let bar_w = usize::from(area.width).saturating_sub(if wide { 6 } else { 4 });
    // Folded on a short screen: the one the cursor is on, else the first.
    let (from, count) = if usize::from(shape.sends_rows) >= returns {
        (0, returns)
    } else {
        (match ctx.cursor { Some(MixControl::Send(place)) => place, _ => 0 }, 1)
    };
    for (i, place) in (from..returns).take(count).enumerate() {
        let Some(slot) = ctx.nav.return_at_place(place) else { continue };
        let top = y + i as u16;
        let letter = phosphor_app::state::returns::place_letter(place);
        let control = MixControl::Send(place);
        let gain = ctx.now(phosphor_app::lfo::Target::Send(slot), ctx.track.send(slot), control);
        hit(hits, ctx, Rect::new(area.x, top, area.width, 1), control);
        // A closed send is its letter alone, faint: only an open one draws
        // a bar and an amount, so a desk of closed sends reads as quiet.
        if gain <= 0.0 {
            put_char(buf, area.x, top, letter, ctx.style(control, theme::dim()));
            continue;
        }
        let percent = phosphor_app::sends::percent(gain);
        put_char(buf, area.x, top, letter, ctx.style(control, theme::muted()));
        let bar_x = area.x + 1 + u16::from(wide);
        put_str(buf, bar_x, top, &send_bar(percent / 100.0, bar_w, None), Style::default().fg(ctx.tc).bg(theme::bg_val()));
        let amount = format!("{:>3}", percent.round() as i32);
        put_str(buf, area.right().saturating_sub(3), top, &amount, ctx.style(control, theme::normal()));
    }
}

/// The pan: a bipolar ring, or its words.
fn pan(buf: &mut Buffer, area: Rect, ctx: &Ctx, y: u16, shape: Shape, hits: &mut HitMap) {
    use phosphor_app::lfo::Target as Strip;
    let pan = ctx.now(Strip::Pan, ctx.track.pan, MixControl::Pan);
    if let Some((mark, style)) = ctx.lane_mark(Strip::Pan) {
        put_char(buf, area.right().saturating_sub(1), y, mark, style);
    }
    if shape.tall {
        let words = phosphor_app::format::pan_label(pan);
        ring(buf, ctx, (area.x, y), MixControl::Pan, (pan + 1.0) / 2.0, true, &words, hits);
        put_str(buf, area.x + 7, y, "PAN", ctx.style(MixControl::Pan, theme::muted()));
        hit(hits, ctx, Rect::new(area.x + 7, y, 3, 1), MixControl::Pan);
        return;
    }
    let words = format!("P {}", phosphor_app::format::pan_cell(pan));
    let moved = if pan.abs() > 0.001 { theme::normal() } else { theme::dim() };
    put_str(buf, area.x, y, &words, ctx.style(MixControl::Pan, moved));
    hit(hits, ctx, Rect::new(area.x, y, area.width, 1), MixControl::Pan);
}

/// Mute, solo and arm — those the strip has — spaced across it; the
/// master's mute and mono check.
fn buttons(buf: &mut Buffer, area: Rect, ctx: &Ctx, y: u16, hits: &mut HitMap) {
    use super::super::track_header::{arm_style, cell, solo_style};
    let track = ctx.track;
    let returns = ctx.nav.return_count();
    let step = if area.width >= 12 { 4 } else { 2 };
    let mut x = area.x + u16::from(area.width >= 12);
    let focus = |c: MixControl| ctx.cursor == Some(c);
    let cells = [
        (MixControl::Mute, "M", cell(ctx.nav.shows_muted(track), focus(MixControl::Mute), ctx.tc)),
        (MixControl::Solo, "S", solo_style(track.soloed, focus(MixControl::Solo), ctx.tc)),
        (MixControl::Arm, "\u{25CF}", if focus(MixControl::Arm) { cell(false, true, ctx.tc).fg(arm_style(track).fg.unwrap_or(theme::dim_val())) } else { arm_style(track) }),
        (MixControl::Mono, "MONO", if focus(MixControl::Mono) { cell(ctx.nav.master.mono, true, ctx.tc) } else { switch_style(ctx.nav.master.mono, ctx.tc) }),
    ];
    for (control, word, style) in cells {
        if !track.has_mix_control(control, returns) {
            continue;
        }
        let style = if ctx.held && focus(control) { ctx.style(control, style) } else { style };
        put_str(buf, x, y, word, style);
        let w = word.chars().count() as u16;
        hit(hits, ctx, Rect::new(x, y, w, 1), control);
        x += w.max(1) + step - 1;
    }
}

/// The meter block: the clip lights over a stereo meter, the fader on the
/// ruler they share (its marks at the left on a wide strip), the level
/// under it — and on the master the limiter's reduction beside it.
fn meter_block(buf: &mut Buffer, area: Rect, ctx: &Ctx, rows: &Rows, shape: Shape, hits: &mut HitMap) {
    let (top, h) = rows.meter;
    if h < 2 {
        return;
    }
    let bg = theme::bg_val();
    let master = ctx.track.is_master();
    let cols = MeterCols::of(area.width, shape.wide(), master);
    let (left, right) = (area.x + cols.left, area.x + cols.right);
    let meter_w = cols.meter_w;
    let held = ctx.nav.meters.at(ctx.row);
    let (l, r) = ctx.track.vu_levels();
    let clip = Style::default().fg(theme::glow().clip).bg(bg).add_modifier(Modifier::BOLD);
    // The clip lights take a row of their own where there is room — empty
    // until a clip — and on a short meter the lit one takes its top cell.
    let lights = h >= 6;
    let (mtop, mh) = if lights { (top + 1, h - 1) } else { (top, h) };
    for (x, linear) in [(left, l), (right, r)] {
        let level = Level { db: dbfs(linear), peak_db: dbfs(held.tick()), clipped: held.clipped };
        meter_v(buf, (x, mtop), (meter_w, mh), level, bg);
        if held.clipped {
            for i in 0..meter_w {
                put_char(buf, x + i, top, '\u{25CF}', clip);
            }
        }
    }
    // The fader, on the same ruler: a solid cap in ink — the strip's colour
    // under the cursor, inverse while held — over a rail tinted with it.
    let volume = ctx.now(phosphor_app::lfo::Target::Volume, ctx.track.volume, MixControl::Fader);
    let pos = phosphor_dsp::meter::db_of(volume).map_or(0.0, ruler_pos);
    let here = ctx.cursor == Some(MixControl::Fader);
    let cap = if here && ctx.held {
        theme::amber_bright_val()
    } else if here {
        ctx.tc
    } else {
        theme::bright_val()
    };
    let rail = if ctx.track.muted { theme::dim_val() } else { theme::dim_color(ctx.tc, 55) };
    let fader_x = area.x + cols.fader_x;
    let cap_y = fader_v(buf, (fader_x, mtop), (cols.fader_w, mh), pos, (rail, cap), bg);
    // The notch on the ruler beside the cap, pointing at it.
    fader_notch(buf, fader_x + cols.fader_w, cap_y, (mtop, mh), pos, cap, bg);
    hit(hits, ctx, Rect::new(fader_x, mtop, cols.fader_w, mh), MixControl::Fader);
    let labels = cols.fader_x >= 3;
    if labels {
        let mut last: Option<u16> = None;
        for mark in RULER_MARKS {
            let y = mtop + ruler_row(ruler_pos(mark), mh);
            if last.is_some_and(|l| y <= l) || y >= top + h {
                continue;
            }
            last = Some(y);
            let words = match mark as i32 {
                6 => "+6",
                0 => "0",
                -6 => "-6",
                -12 => "-12",
                -24 => "-24",
                _ => "-48",
            };
            let style = if mark == 0.0 { theme::normal().add_modifier(Modifier::BOLD) } else { theme::dim() };
            put_str(buf, area.x + 3 - words.len() as u16, y, words, style);
        }
    }
    // The master's limiter: what it takes off, growing down from the top.
    if let Some(gr_x) = cols.gr_x.map(|x| area.x + x) {
        let (reduction, _) = ctx.nav.limiter_gr.get();
        let cells = super::super::meters::gr_cells(reduction, usize::from(mh)) as u16;
        for i in 0..mh {
            let (ch, style) = if i < cells { ('\u{2588}', theme::amber()) } else { ('\u{2502}', Style::default().fg(theme::lighten(bg, 14))) };
            put_char(buf, gr_x, mtop + i, ch, style);
        }
        if lights && cells > 0 {
            put_char(buf, gr_x, top, '\u{25BC}', theme::amber());
        }
    }
    // The level under the fader, and the loudest since play beside it,
    // marked ▴ and in the colour the meter lit it — two numbers that can
    // never be taken for each other.
    let words = phosphor_app::format::fader_db(volume);
    put_str(buf, area.x, rows.readout, &words, ctx.style(MixControl::Fader, theme::normal().add_modifier(Modifier::BOLD)));
    hit(hits, ctx, Rect::new(area.x, rows.readout, words.chars().count() as u16, 1), MixControl::Fader);
    // An automated fader says so beside its level.
    if let Some((mark, style)) = ctx.lane_mark(phosphor_app::lfo::Target::Volume) {
        put_char(buf, area.x + words.chars().count() as u16, rows.readout, mark, style);
    }
    if shape.wide() && dbfs(held.max) > super::super::kit::meter::FLOOR_DB {
        let db = dbfs(held.max);
        let style = if db >= 0.0 { clip } else { Style::default().fg(tall_color(db)).bg(bg) };
        let peak = peak_words(held.max);
        let peak = peak.trim_start();
        let x = area.right().saturating_sub(peak.chars().count() as u16 + 1);
        put_char(buf, x, rows.readout, '\u{25B4}', style);
        put_str(buf, x + 1, rows.readout, peak, style);
    }
}

/// Where a strip's meter block puts its parts, in columns from the strip's
/// left: the ruler's marks (when there is a column for them), the fader,
/// the two meters and, on the master, the limiter's bar. A wider strip
/// spends its width on a wider fader and fatter meters, and what is left
/// between them.
struct MeterCols {
    fader_x: u16,
    fader_w: u16,
    left: u16,
    right: u16,
    meter_w: u16,
    gr_x: Option<u16>,
}

impl MeterCols {
    fn of(width: u16, wide: bool, master: bool) -> Self {
        let gr = u16::from(master);
        if !wide {
            // Seven or nine columns: the fader, then the meters, the
            // master's a column fatter, its GR at the edge.
            let meter_w = 1 + gr;
            let left = 3;
            let right = left + meter_w + 1;
            return Self { fader_x: 0, fader_w: 2, left, right, meter_w, gr_x: master.then(|| right + meter_w) };
        }
        let fader_w = if width >= 16 { 5 } else { 3 };
        // After the marks, the fader and the notch's column.
        let after = 3 + fader_w + 1;
        let room = width.saturating_sub(after + 2 * gr);
        let meter_w = (room.saturating_sub(1) / 2).clamp(2, 4);
        let spare = room.saturating_sub(2 * meter_w + 1);
        let left = after + spare / 2;
        let right = left + meter_w + 1 + spare % 2;
        Self { fader_x: 3, fader_w, left, right, meter_w, gr_x: master.then(|| right + meter_w + 1) }
    }
}

/// The master's top: its loudness, as a streaming service measures it,
/// where a strip has its EQ.
fn master_top(buf: &mut Buffer, area: Rect, ctx: &Ctx, rows: &Rows, shape: Shape) {
    use phosphor_app::master_meter::{lufs_words, Reading};
    let reading = ctx.nav.master.meter.as_ref().map_or(Reading::default(), |m| m.reading());
    let tp = reading.true_peak_db.map_or_else(|| "\u{2014}".to_string(), |db| format!("{db:.1}"));
    let (gr, _) = ctx.nav.limiter_gr.get();
    let lines = [
        ("S", lufs_words(reading.short_term), true),
        ("I", lufs_words(reading.integrated), false),
        ("M", lufs_words(reading.momentary), false),
        ("TP", tp, false),
        ("GR", super::super::meters::gr_readout(gr).trim().to_string(), false),
    ];
    let room = if shape.tall { 9 } else { 4 };
    let y = rows.eq;
    // A column of air after the master's rule, where the count of strips
    // scrolled off to the right stands: beside it, `2LUFS` read as one
    // word. The narrowest master still fits `TP -12.3` after it.
    let x = area.x + 1;
    put_str(buf, x, rows.switches, if shape.tall { "LUFS \u{00b7} GR" } else { "LUFS" }, theme::dim());
    for (i, (label, value, bold)) in lines.into_iter().take(room).enumerate() {
        let style = if bold { theme::normal().add_modifier(Modifier::BOLD) } else { theme::normal() };
        put_str(buf, x, y + i as u16, label, theme::dim());
        put_str(buf, x + 3, y + i as u16, &value, style);
    }
}
