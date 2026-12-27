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
use super::super::kit::meter::{dbfs, fader_v, meter_v, peak_words, ruler_pos, ruler_row, send_bar, Level, RULER_MARKS};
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

    /// The colour a knob's ring is lit in: the selected knob's, the
    /// track's, or quiet while the EQ is out.
    fn ring(&self, control: MixControl) -> Color {
        if self.cursor == Some(control) {
            theme::glow().knob_lit
        } else if matches!(control, MixControl::Eq(_)) && !self.track.eq.on {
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
    if track.is_master() {
        master_top(buf, area, &ctx, &rows, shape);
    } else {
        switches(buf, area, &ctx, rows.switches, hits);
        eq(buf, area, &ctx, rows.eq, shape, hits);
        sends(buf, area, &ctx, rows.sends, shape, hits);
        pan(buf, area, &ctx, rows.pan, shape, hits);
    }
    buttons(buf, area, &ctx, rows.buttons, hits);
    meter_block(buf, area, &ctx, &rows, shape, hits);
}

/// A control's place registered: a click there is that control's.
fn hit(hits: &mut HitMap, ctx: &Ctx, rect: Rect, control: MixControl) {
    hits.add(rect, Target::Mixer(MixHit::Control(ctx.row, control)));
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
    let quiet = if eq.on { theme::normal() } else { theme::dim() };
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
    let bar_w = if wide { 6 } else { 3 };
    let shown: Vec<usize> = if usize::from(shape.sends_rows) >= returns {
        (0..returns).collect()
    } else {
        // Folded: the one the cursor is on, else the first.
        let at = match ctx.cursor {
            Some(MixControl::Send(place)) => place,
            _ => 0,
        };
        (0..returns).skip(at).take(1).collect()
    };
    for (i, place) in shown.into_iter().enumerate() {
        let Some(slot) = ctx.nav.return_at_place(place) else { continue };
        let top = y + i as u16;
        let letter = phosphor_app::state::returns::place_letter(place);
        let gain = ctx.track.send(slot);
        let percent = phosphor_app::sends::percent(gain);
        let amount = if gain > 0.0 { format!("{:>3}", percent.round() as i32) } else { "  \u{00b7}".to_string() };
        let control = MixControl::Send(place);
        let bar_style = Style::default().fg(if gain > 0.0 { ctx.tc } else { theme::dim_val() }).bg(theme::bg_val());
        let mut x = area.x;
        put_char(buf, x, top, letter, ctx.style(control, theme::muted()));
        x += 1 + u16::from(wide);
        put_str(buf, x, top, &send_bar(percent / 100.0, bar_w, None), bar_style);
        x += bar_w as u16 + u16::from(wide);
        put_str(buf, x, top, &amount, ctx.style(control, if gain > 0.0 { theme::normal() } else { theme::dim() }));
        hit(hits, ctx, Rect::new(area.x, top, area.width, 1), control);
    }
}

/// The pan: a bipolar ring, or its words.
fn pan(buf: &mut Buffer, area: Rect, ctx: &Ctx, y: u16, shape: Shape, hits: &mut HitMap) {
    let pan = ctx.track.pan;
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
        (MixControl::Mute, "M", cell(track.muted, focus(MixControl::Mute), ctx.tc)),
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
    let wide = shape.wide();
    // Columns: the ruler's marks, the fader, the two meters (and the GR).
    let (labels, fader_x, fader_w, meter_w) = match (wide, master) {
        (true, false) => (true, 3, 3, 2),
        (true, true) => (true, 3, 3, 3),
        (false, false) => (false, 0, 2, 1),
        (false, true) => (false, 0, 2, 2),
    };
    let left = area.x + fader_x + fader_w + 1;
    let right = left + meter_w + 1;
    let held = ctx.nav.meters.at(ctx.row);
    let (l, r) = ctx.track.vu_levels();
    let clip = Style::default().fg(theme::glow().clip).bg(bg).add_modifier(Modifier::BOLD);
    // The clip lights take a row of their own where there is room; on a
    // short meter the lit one takes the meter's top cell instead.
    let lights = h >= 6;
    let (mtop, mh) = if lights { (top + 1, h - 1) } else { (top, h) };
    for (x, linear) in [(left, l), (right, r)] {
        let level = Level { db: dbfs(linear), peak_db: dbfs(held.tick()), clipped: held.clipped };
        meter_v(buf, (x, mtop), (meter_w, mh), level, bg);
        for i in 0..meter_w {
            if held.clipped {
                put_char(buf, x + i, top, '\u{25CF}', clip);
            } else if lights {
                put_char(buf, x + i, top, '\u{00b7}', theme::dim());
            }
        }
    }
    // The fader, on the same ruler.
    let pos = phosphor_dsp::meter::db_of(ctx.track.volume).map_or(0.0, ruler_pos);
    // Every cap in the theme's plain ink; the one under the cursor lit, so
    // the hand finds the fader it is on across a row of them.
    let fader_style = ctx.style(MixControl::Fader, Style::default().fg(theme::normal_val()));
    let cap = fader_style.bg.filter(|_| ctx.held && ctx.cursor == Some(MixControl::Fader)).unwrap_or(fader_style.fg.unwrap_or(ctx.tc));
    let rail = if ctx.track.muted { theme::dim_val() } else { theme::dim_color(ctx.tc, 85) };
    fader_v(buf, (area.x + fader_x, mtop), (fader_w, mh), pos, (rail, cap), bg);
    hit(hits, ctx, Rect::new(area.x + fader_x, mtop, fader_w, mh), MixControl::Fader);
    if labels {
        let mut last: Option<u16> = None;
        for mark in RULER_MARKS {
            let y = mtop + ruler_row(ruler_pos(mark), mh);
            if last.is_some_and(|l| y <= l) || y >= top + h {
                continue;
            }
            last = Some(y);
            let words = if mark > 0.0 { format!("{mark:+.0}") } else { format!("{mark:.0}") };
            let style = if mark == 0.0 { theme::normal().add_modifier(Modifier::BOLD) } else { theme::dim() };
            put_str(buf, area.x + 3 - words.chars().count() as u16, y, &words, style);
        }
    }
    // The master's limiter: what it takes off, growing down from the top.
    if master {
        let (reduction, _) = ctx.nav.limiter_gr.get();
        let gr_x = right + meter_w + u16::from(wide);
        let cells = super::super::meters::gr_cells(reduction, usize::from(mh)) as u16;
        for i in 0..mh {
            let (ch, style) = if i < cells { ('\u{2588}', theme::amber()) } else { ('\u{00b7}', theme::dim()) };
            put_char(buf, gr_x, mtop + i, ch, style);
        }
        if lights {
            put_str(buf, gr_x, top, "\u{25BC}", if cells > 0 { theme::amber() } else { theme::dim() });
        }
    }
    // The level under the fader, and the loudest since play beside it.
    let words = phosphor_app::format::fader_db(ctx.track.volume);
    put_str(buf, area.x, rows.readout, &words, ctx.style(MixControl::Fader, theme::normal()));
    hit(hits, ctx, Rect::new(area.x, rows.readout, words.chars().count() as u16, 1), MixControl::Fader);
    if wide {
        let peak = peak_words(held.max);
        let hot = dbfs(held.max) >= 0.0;
        let style = if hot { clip } else { theme::dim() };
        put_str(buf, area.right().saturating_sub(4), rows.readout, &peak, style);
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
    put_str(buf, area.x, rows.switches, if shape.tall { "LUFS \u{00b7} GR" } else { "LUFS" }, theme::dim());
    for (i, (label, value, bold)) in lines.into_iter().take(room).enumerate() {
        let style = if bold { theme::normal().add_modifier(Modifier::BOLD) } else { theme::normal() };
        put_str(buf, area.x, y + i as u16, label, theme::dim());
        put_str(buf, area.x + 3, y + i as u16, &value, style);
    }
}
