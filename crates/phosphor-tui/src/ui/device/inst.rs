//! The instrument's panel and its face, in the `[inst]` tab; and, in the
//! narrow column beside them, the index of the panel's sections.
//!
//! # Panel
//!
//! Every control at once, grouped the way the instrument's front panel
//! groups them — OSC, FILTER, ENV — with the pictures those controls shape
//! in a strip above, the one the cursor is changing lit. The groups pack
//! into columns down the pane, and when they do not all fit, a page of
//! them at a time, the cursor's always among them.
//!
//! # Face
//!
//! One group at a time as eight knobs under one big picture — the device
//! face every face device shares (see `super::face`).
//!
//! # Why the narrow column is an index
//!
//! The `[synth]` column beside this tab used to list the same controls the
//! tab draws, so a wide screen showed every knob twice side by side. While
//! this tab is open the column lists the sections instead, the cursor's
//! lit: the column becomes the way to jump about a big panel rather than a
//! second copy of it, and nothing moves on the screen to make it so.

use super::*;

use phosphor_app::device::sections::{section_of, Picture, Section};
use ratatui::buffer::Buffer;

use super::face::{Face, FaceKnob};
use super::inst_pictures::{self as pictures, Sound};
use super::modulation;
use crate::ui::hit::Handle;
use crate::ui::kit::meter::fader;
use crate::ui::kit::{put_char, put_str};

/// The narrowest column a section's box takes.
const BOX_W: u16 = 26;
/// A control's name, in cells: the panels all hold names to eight.
const NAME_W: u16 = 8;

/// The `[inst]` tab: the face where the instrument has one and the player
/// has not swapped it for the panel, the panel otherwise.
pub(in crate::ui) fn render(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let focused = nav.focused_pane == Pane::ClipView
        && nav.clip_view.focus == ClipViewFocus::PianoRoll
        && nav.clip_view.clip_tab == ClipTab::InstConfig;
    let Some(track) = nav.tracks.get(nav.track_cursor) else {
        frame.render_widget(Paragraph::new(Span::styled("  select a track", theme::dim())), area);
        return;
    };
    // The panel draws whatever is in the track's plugin slot. Normally that
    // is the track's own instrument; while source mode has the slot on loan
    // it is the instrument a pad is being recorded from, and the header
    // says so — see `NavState::panel`.
    let view = nav.panel();
    let instrument = view.as_ref().map(|v| v.instrument);
    let values: &[f32] = view.as_ref().map_or(&[], |v| v.params);
    let live = view.as_ref().and_then(|v| v.plugin);
    if let Some(reason) = instrument.and_then(InstrumentType::plugin).and_then(|id| crate::ui::missing_reason(id, live)) {
        frame.render_widget(Paragraph::new(crate::ui::missing_lines(&reason, w)), area);
        return;
    }
    let names = phosphor_app::param_names::panel_names(instrument);
    let count = values.len().min(names.len());
    let Some(instrument) = instrument.filter(|_| count > 0) else {
        frame.render_widget(Paragraph::new(Span::styled("  this track has no instrument on it", theme::dim())), area);
        return;
    };
    let ctx = Ctx {
        nav,
        instrument,
        values: &values[..count],
        names: &names,
        sections: nav.panel_sections(),
        cursor: nav.clip_view.synth_param_cursor.min(count - 1),
        bank: params::bank_row(Some(instrument), &values[..count]),
        on_bank: nav.on_bank_row(),
        focused,
        ink: super::ink(track),
        onto: modulation::onto_each(nav),
    };
    if nav.face_here().is_some() {
        face(frame, area, &ctx, track, hits);
    } else {
        panel(frame, area, &ctx, track, hits);
    }
}

/// What both views are drawn from.
struct Ctx<'a> {
    nav: &'a NavState,
    instrument: InstrumentType,
    values: &'a [f32],
    names: &'a phosphor_app::param_names::Names,
    sections: std::borrow::Cow<'static, [Section]>,
    cursor: usize,
    /// The bank row over a one-knob program control — the control, and the
    /// row's reading — and whether the cursor is on it.
    bank: Option<params::BankRow>,
    on_bank: bool,
    focused: bool,
    ink: Color,
    /// What the wavetable synth's matrix routes onto each control; empty
    /// on any other instrument.
    onto: Vec<phosphor_app::wavetable::routing::Onto>,
}

/// One row of a section's box: a control, or the bank row over one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Bank(usize),
    Control(usize),
}

impl Ctx<'_> {
    /// What the pictures draw: the layer is the cursor's section's, so a
    /// CS-80's Channel II pages draw Channel II.
    fn sound(&self) -> Sound<'_> {
        let layer = self.here().map_or(0, |at| self.sections[at].layer);
        Sound {
            instrument: self.instrument,
            params: self.values,
            sample_rate: f64::from(self.nav.sample_rate.max(8_000)),
            layer,
            curves: self.nav.wavetable_curves(),
            user: self.nav.wavetable_user_tables(),
            // Read only while motion is on: off, the reading is left stale.
            struck: self.nav.motion.level.on().then(|| self.nav.motion.sounding.struck_on(self.nav.track_cursor)).flatten(),
        }
    }

    fn name(&self, index: usize) -> String {
        params::control_name(self.names, Some(self.instrument), self.values, index)
    }

    /// A control's name in the panel's name column, with `∿` where an LFO
    /// moves it and `◆` where the matrix routes onto it.
    fn marked_name(&self, index: usize) -> String {
        let lfo = crate::ui::lfo::Mark::on_panel(self.nav, index);
        modulation::marked_name(self.onto.get(index), lfo, &self.name(index), usize::from(NAME_W))
    }

    /// Control `index` as the matrix moves it, where it does.
    fn swing(&self, index: usize) -> Option<crate::ui::kit::knob::Swing> {
        let value = self.values.get(index).copied()?;
        modulation::swing(self.nav, self.onto.get(index), index, value)
    }

    /// A control's reading: a selector's word or a knob's value.
    fn reading(&self, index: usize) -> String {
        params::selector_label(self.nav, Some(self.instrument), self.values, index).unwrap_or_else(|| {
            params::value_text(Some(self.instrument), self.values, index, self.nav.panel().and_then(|v| v.plugin))
        })
    }

    fn here(&self) -> Option<usize> {
        section_of(&self.sections, self.cursor)
    }

    /// A section's rows, top down: its controls, the bank row over the
    /// program control where there is one.
    fn rows(&self, section: Section) -> Vec<Row> {
        let bank = self.bank.as_ref().map(|b| b.program);
        (section.start..section.end)
            .flat_map(|i| (bank == Some(i)).then_some(Row::Bank(i)).into_iter().chain([Row::Control(i)]))
            .collect()
    }

    /// The row the cursor is on.
    fn cursor_row(&self) -> Row {
        if self.on_bank { Row::Bank(self.cursor) } else { Row::Control(self.cursor) }
    }

    /// The picture the cursor's section changes, and the envelope stage it
    /// is on.
    fn hot(&self) -> (Option<Picture>, Option<crate::ui::kit::pictures::Stage>) {
        let Some(section) = self.here().map(|i| self.sections[i]) else { return (None, None) };
        let stage = pictures::stage_of(section.len(), self.cursor - section.start);
        (section.picture, stage)
    }
}

// ── The panel ──

fn panel(frame: &mut Frame, area: Rect, ctx: &Ctx, track: &TrackState, hits: &mut HitMap) {
    let h = area.height;
    // A sampler in a plugin slot with no pads behind it is a sequencer's
    // child: its two globals are real, and the kit lives on a track of its
    // own. A drum rack playing the player's own kit says what its knobs no
    // longer shape, and a Juno-106 patch voiced for unison or an octave
    // says so.
    let mut notes: Vec<Line> = Vec::new();
    if ctx.instrument == InstrumentType::Sampler && track.sampler.is_none() {
        notes.push(Line::from(Span::styled(
            "  the sampler needs its own track for pads \u{00b7} these two are all this one has",
            theme::muted(),
        )));
    }
    if let Some(note) = params::user_kit_note(ctx.nav) {
        notes.push(Line::from(Span::styled(note, theme::muted())));
    }
    if let Some(note) = params::patch_note(ctx.nav) {
        notes.push(Line::from(Span::styled(note, theme::muted())));
    }
    let top = 1 + notes.len() as u16;
    let strip = strip_rows(ctx, area);
    // The wavetable synth's source chips, a row under the pictures.
    let chips = u16::from(ctx.nav.wavetable_panel().is_some() && area.height >= 8);
    let boxes = Rect { y: area.y + top + strip + chips, height: area.height.saturating_sub(top + strip + chips), ..area };
    let pages = pack(&ctx.sections, boxes.width, boxes.height);
    let page = ctx.here().and_then(|s| pages.iter().position(|p| p.iter().any(|b| b.section == s))).unwrap_or(0);
    let mut lines = vec![header(ctx, track, page, pages.len())];
    lines.extend(notes);
    let lines: Vec<Line> = lines.into_iter().map(|l| fit_line(l, usize::from(area.width))).collect();
    frame.render_widget(Paragraph::new(lines), Rect { height: top.min(h), ..area });
    let buf = frame.buffer_mut();
    if strip > 0 {
        picture_strip(buf, Rect { y: area.y + top, height: strip, ..area }, ctx, hits);
    }
    if chips > 0 {
        modulation::chip_strip(buf, Rect { y: area.y + top + strip, height: 1, ..area }, ctx.nav, ctx.focused, hits);
    }
    if let Some(list) = pages.get(page) {
        draw_page(buf, boxes, ctx, list, hits);
    }
}

/// Rows the picture strip takes: none on an instrument without pictures or
/// a pane too short to spare them, a third of the pane otherwise.
fn strip_rows(ctx: &Ctx, area: Rect) -> u16 {
    if phosphor_app::device::pictures::pictures(ctx.instrument, 0).is_none() || area.height < 18 || area.width < 48 {
        return 0;
    }
    (area.height / 3).clamp(6, 14)
}

/// The line over the panel: whose controls these are, and which page.
///
/// In source mode it says *why* they are somebody else's — "source for pad
/// C4" — because the alternative is a player finding a DX7's controls on a
/// track called `smplr` with nothing on the screen to explain it.
fn header(ctx: &Ctx, track: &TrackState, page: usize, pages: usize) -> Line<'static> {
    let style = if ctx.focused {
        theme::amber_bright().add_modifier(Modifier::BOLD)
    } else {
        theme::normal().add_modifier(Modifier::BOLD)
    };
    let mut spans = vec![Span::styled(format!(" {} ", ctx.instrument.label()), style)];
    if let Some(mode) = ctx.nav.panel_source() {
        spans.push(Span::styled(
            format!("\u{00B7} source for pad {} ", phosphor_app::sampler::SamplerState::pad_label(mode.pad)),
            theme::amber(),
        ));
    }
    spans.push(Span::styled(format!("\u{00B7} {} controls ", ctx.values.len()), theme::dim()));
    if pages > 1 {
        spans.push(Span::styled(format!("\u{00B7} page {}/{pages} ", page + 1), theme::muted()));
    }
    spans.push(Span::styled(format!("\u{00B7} {} ", track.name.to_lowercase()), theme::dim()));
    if ctx.nav.clip_view.synth_locked && ctx.focused {
        spans.push(Span::styled("\u{00B7} held ", theme::amber_bright()));
    }
    // The routings onto the knob under the cursor, on a wavetable synth.
    if let Some(words) = modulation::summary(ctx.nav).filter(|_| ctx.focused) {
        spans.push(Span::styled(format!("\u{00B7} \u{25c6} {words} "), theme::muted()));
    }
    Line::from(spans)
}

/// The pictures over the boxes: the envelope, the filter and the LFO, side
/// by side, the one the cursor's section changes lit — on the organ, the
/// drawbars of the set the cursor is in (the upper manual's playing set
/// elsewhere), which are its sound. Their handles and drawbars drag, as
/// the face's do: the strip never pages, so each stays where it is drawn.
fn picture_strip(buf: &mut Buffer, area: Rect, ctx: &Ctx, hits: &mut HitMap) {
    if ctx.instrument == InstrumentType::B3 {
        use phosphor_dsp::organ::Set;
        let playing = if Set::UpperB.in_use(ctx.values) { Set::UpperB } else { Set::UpperA };
        let set = Set::of(ctx.cursor).unwrap_or(playing);
        let lit = Set::of(ctx.cursor) == Some(set);
        title_rule(buf, area, &format!("{}  {}", set.name(), set.registration(ctx.values)), lit && ctx.focused);
        let inner = Rect { y: area.y + 1, height: area.height - 1, width: area.width.min(set.bars() as u16 * 4), ..area };
        let selected = ctx.cursor.checked_sub(set.first()).filter(|&i| i < set.bars());
        super::organ_face::bars(buf, inner, ctx.values, set, selected, ctx.focused, Some(hits));
        return;
    }
    let (hot, stage) = ctx.hot();
    let env = if hot == Some(Picture::AmpEnv) { Picture::AmpEnv } else { Picture::FilterEnv };
    let w = area.width;
    let widths = [w * 35 / 100, w * 40 / 100, w - w * 35 / 100 - w * 40 / 100];
    let mut x = area.x;
    for (kind, width) in [env, Picture::Filter, Picture::Lfo].into_iter().zip(widths) {
        let cell = Rect { x, width: width.saturating_sub(1), ..area };
        let lit = hot == Some(kind);
        let handles = framed_picture(buf, cell, ctx, kind, lit, stage);
        crate::ui::hit::handles(hits, cell, &handles);
        x += width;
    }
}

/// A picture under a title rule — `─ FILTER  1.9k Hz ──` — lit when hot.
/// Answers its handles, for a caller that lets them drag.
fn framed_picture(buf: &mut Buffer, area: Rect, ctx: &Ctx, kind: Picture, hot: bool, stage: Option<crate::ui::kit::pictures::Stage>) -> Vec<((u16, u16), Handle)> {
    if area.width < 6 || area.height < 3 {
        return Vec::new();
    }
    title_rule(buf, area, &pictures::caption(ctx.sound(), kind), hot);
    let inner = Rect { y: area.y + 1, height: area.height - 1, ..area };
    pictures::draw(buf, inner, ctx.sound(), kind, ctx.ink, hot, stage)
}

/// A rule across the top row of `area` with a title in it — `─ FILTER ──`
/// — in the accent when lit. What every box and picture on the panel is
/// headed by.
fn title_rule(buf: &mut Buffer, area: Rect, title: &str, lit: bool) {
    let accent = Style::default().fg(theme::glow().accent).bg(theme::bg_val());
    for x in area.x..area.right() {
        put_char(buf, x, area.y, '\u{2500}', if lit { accent } else { theme::border_style() });
    }
    let mut words = 0;
    if !title.is_empty() {
        let room = usize::from(area.width).saturating_sub(4);
        let style = if lit { accent.add_modifier(Modifier::BOLD) } else { theme::muted() };
        let shown = format!(" {} ", phosphor_app::state::elide_right(title, room));
        words = shown.chars().count() as u16;
        put_str(buf, area.x + 1, area.y, &shown, style);
    }
    let row = Rect { height: 1, ..area };
    crate::pixels::add(buf, row, crate::pixels::Takes::Marks(&['\u{2500}']), |pen| {
        crate::ui::kit::pictures::smooth::header(pen, row, area.x + 1 + words, if lit { theme::glow().accent } else { theme::border_style().fg.unwrap_or(theme::dim_val()) });
    });
}

/// Where a section's box goes on its page: its column, and how far down it
/// starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placed {
    section: usize,
    column: u16,
    y: u16,
}

/// Pack sections into pages of columns over an area `width` by `height`:
/// each column filled top down, a section that does not fit starting the
/// next column, a page ending when the columns run out. A box is its name's
/// rule and a row a control. Every page holds at least one section, so a
/// section taller than the pane gets a page of its own and scrolls inside
/// it. The drawing places boxes from this and from nothing else, so what is
/// drawn is what was packed.
fn pack(sections: &[Section], width: u16, height: u16) -> Vec<Vec<Placed>> {
    let columns = (width / BOX_W).max(1);
    let mut pages: Vec<Vec<Placed>> = Vec::new();
    let mut page: Vec<Placed> = Vec::new();
    let (mut column, mut used) = (0u16, 0u16);
    for (section, s) in sections.iter().enumerate() {
        let tall = s.len() as u16 + 1;
        if used > 0 && used + tall > height {
            column += 1;
            used = 0;
        }
        if column >= columns {
            pages.push(std::mem::take(&mut page));
            column = 0;
        }
        page.push(Placed { section, column, y: used });
        used += tall;
    }
    if !page.is_empty() {
        pages.push(page);
    }
    pages
}

/// A page's sections, where the packing put them.
fn draw_page(buf: &mut Buffer, area: Rect, ctx: &Ctx, page: &[Placed], hits: &mut HitMap) {
    if area.height < 2 || area.width < 12 {
        return;
    }
    let col_w = area.width / (area.width / BOX_W).max(1);
    for placed in page {
        let section = ctx.sections[placed.section];
        let rows = (section.len() as u16 + 1).min(area.height.saturating_sub(placed.y));
        let r = Rect::new(area.x + placed.column * col_w, area.y + placed.y, col_w.saturating_sub(1), rows);
        draw_box(buf, r, ctx, section, hits);
    }
}

/// One section: its name on a rule, then a row a control. A box cut short
/// by the pane scrolls to keep the cursor in it. The box that holds a
/// one-knob program control carries the bank on its rule — the row over
/// the patch, at no cost of a row, so a panel that fitted a page still
/// does.
fn draw_box(buf: &mut Buffer, area: Rect, ctx: &Ctx, section: Section, hits: &mut HitMap) {
    let here = section.contains(ctx.cursor);
    title_rule(buf, area, section.name, here && ctx.focused);
    if let Some(program) = ctx.bank.as_ref().map(|b| b.program).filter(|&program| section.contains(program)) {
        let rule = Rect { height: 1, ..area };
        bank_on_rule(buf, rule, ctx, program);
        hits.add(rule, Target::Control(Control::Bank(program)));
    }
    let rows = usize::from(area.height.saturating_sub(1));
    let first = if here { (ctx.cursor - section.start + 1).saturating_sub(rows) } else { 0 };
    for (row, index) in (section.start..section.end).skip(first).take(rows).enumerate() {
        let r = Rect::new(area.x, area.y + 1 + row as u16, area.width, 1);
        control_row(buf, r, ctx, index);
        hits.add(r, Target::Control(Control::Inst(index)));
    }
}

/// The bank on a section's rule, at its right end — ` bank A1 of 16 ` —
/// lit, and held, as a control's row is when the cursor is on it.
fn bank_on_rule(buf: &mut Buffer, rule: Rect, ctx: &Ctx, program: usize) {
    let selected = ctx.on_bank && program == ctx.cursor && ctx.focused;
    let held = selected && ctx.nav.clip_view.synth_locked;
    // The room on the rule past its name, the word "bank", the spaces round
    // it and the arrows a held control wears.
    let room = usize::from(rule.width).saturating_sub(4 + params::BANK_ROW_NAME.len() + 3 + 2 * usize::from(held));
    let reading = ctx.bank.as_ref().map_or(String::new(), |b| b.reading(room));
    let reading = if held { format!("\u{2190}{reading}\u{2192}") } else { reading };
    let text = format!(" {} {reading} ", params::BANK_ROW_NAME);
    let width = text.chars().count() as u16;
    if rule.width < width + 4 {
        return;
    }
    let bg = if selected { theme::lighten(theme::bg_val(), 10) } else { theme::bg_val() };
    put_str(buf, rule.right().saturating_sub(width + 1), rule.y, &text, reading_style(selected, held, bg));
}

/// A reading's style: held, on the cursor, or neither — a control's row
/// and the bank on a rule alike.
fn reading_style(selected: bool, held: bool, bg: Color) -> Style {
    if held {
        Style::default().fg(theme::playhead_fg()).bg(bg).add_modifier(Modifier::BOLD)
    } else if selected {
        Style::default().fg(theme::amber_bright_val()).bg(bg).add_modifier(Modifier::BOLD)
    } else {
        theme::bright().bg(bg)
    }
}

/// One control: `cutoff  ━━━━━●──── 1.9k`, or a selector's word in place of
/// the fader. The cursor's row is lit, and held it reads `←1.9k→`.
fn control_row(buf: &mut Buffer, area: Rect, ctx: &Ctx, index: usize) {
    let selected = index == ctx.cursor && !ctx.on_bank && ctx.focused;
    let held = selected && ctx.nav.clip_view.synth_locked;
    let bg = if selected { theme::lighten(theme::bg_val(), 10) } else { theme::bg_val() };
    for x in area.x..area.right() {
        put_char(buf, x, area.y, ' ', Style::default().bg(bg));
    }
    let mark = crate::ui::lfo::Mark::on_panel(ctx.nav, index);
    let name_style = if selected { Style::default().fg(theme::glow().accent).bg(bg).add_modifier(Modifier::BOLD) } else { theme::normal().bg(bg) };
    put_str(buf, area.x + 1, area.y, &ctx.marked_name(index), name_style);
    let reading = ctx.reading(index);
    let reading = if held { format!("\u{2190}{reading}\u{2192}") } else { reading };
    // A table the song names that could not be found reads in red.
    let value_style = if params::missing_table(ctx.nav, index) { crate::ui::missing_style().bg(bg) } else { reading_style(selected, held, bg) };
    let left = area.x + 1 + NAME_W + 1;
    let room = area.right().saturating_sub(left + 1);
    let is_selector = params::selector_label(ctx.nav, Some(ctx.instrument), ctx.values, index).is_some();
    let reading_w = (params::reading_width(usize::from(area.width)) as u16).max(if is_selector { room } else { 0 });
    let reading = params::fit_reading(&reading, usize::from(reading_w.min(room)));
    let reading_len = reading.chars().count() as u16;
    put_str(buf, area.right().saturating_sub(reading_len + 1), area.y, &reading, value_style);
    if !is_selector {
        let fader_w = room.saturating_sub(reading_w.max(reading_len) + 1).min(16);
        let value = ctx.values.get(index).copied().unwrap_or(0.0);
        let ink = if selected { theme::glow().accent } else { theme::blend(theme::bg_val(), ctx.ink, 80) };
        fader(buf, left, area.y, fader_w, value, ink, bg);
        let cell = |at: f32| left + (at.clamp(0.0, 1.0) * f32::from(fader_w.saturating_sub(1))).round() as u16;
        // The travel the matrix's routings can move it over, under the
        // rail in their source's colour.
        let reach = ctx.swing(index).filter(|_| fader_w > 1);
        if let Some(reach) = reach {
            for x in cell(reach.low)..=cell(reach.high) {
                if let Some(c) = buf.cell_mut((x, area.y)) {
                    c.set_fg(reach.colour);
                }
            }
        }
        // Where an LFO, or the newest note's modulation, has it now.
        if let Some(now) = mark.swing.or(reach.and_then(|r| r.live)).filter(|_| fader_w > 1) {
            put_char(buf, cell(now), area.y, '\u{2592}', Style::default().fg(theme::glow().accent).bg(bg));
        }
    }
}

// ── The face ──

fn face(frame: &mut Frame, area: Rect, ctx: &Ctx, track: &TrackState, hits: &mut HitMap) {
    let chain = super::chain::render(frame.buffer_mut(), area, ctx.nav, hits);
    let mut rest = Rect { y: area.y + chain, height: area.height.saturating_sub(chain), ..area };
    // The CS-80's ribbon and keys take the bottom rows where there is room.
    if ctx.instrument == InstrumentType::Cs80 && super::cs80_strip::fits(rest.height) {
        rest.height -= super::cs80_strip::ROWS;
        let strip = Rect { y: rest.bottom(), height: super::cs80_strip::ROWS, ..rest };
        super::cs80_strip::draw(frame.buffer_mut(), strip, hits);
    }
    if ctx.instrument == InstrumentType::B3 {
        let name = |i: usize| ctx.name(i);
        let reading = |i: usize| ctx.reading(i);
        let organ = super::organ_face::Organ {
            title: format!("{} \u{00B7} {} \u{00B7} {}", ctx.instrument.label(), ctx.reading(0), track.name),
            params: ctx.values,
            cursor: ctx.cursor,
            focused: ctx.focused,
            name: &name,
            reading: &reading,
        };
        super::organ_face::draw(frame.buffer_mut(), rest, &organ, hits);
        return;
    }
    let Some(page) = ctx.here() else { return };
    let section = ctx.sections[page];
    let patch = ctx.reading(0);
    let title = format!("{} \u{00B7} {} \u{00B7} {}", ctx.instrument.label(), patch, track.name);
    // The page's knobs are its rows: the bank row's knob first where the
    // page holds the program control it turns.
    let rows = ctx.rows(section);
    let knobs: Vec<FaceKnob> = rows
        .iter()
        .map(|&row| match row {
            Row::Bank(_) => {
                let (bank, count) = phosphor_app::program_bank::bank_of(ctx.instrument, ctx.values).unwrap_or((0, 1));
                FaceKnob {
                    name: params::BANK_ROW_NAME.to_string(),
                    value: bank as f32 / (count.max(2) - 1) as f32,
                    bipolar: false,
                    text: phosphor_app::program_bank::bank_name(ctx.instrument, bank),
                    live: true,
                    swing: None,
                }
            }
            // `∿` after the name of a knob an LFO is moving, `◆` after one
            // the matrix routes onto, as on the panel.
            Row::Control(i) => FaceKnob {
                name: ctx.marked_name(i).trim_end().to_string(),
                value: ctx.values.get(i).copied().unwrap_or(0.0),
                bipolar: false,
                text: ctx.reading(i),
                live: true,
                swing: ctx.swing(i),
            },
        })
        .collect();
    let at = rows.iter().position(|&row| row == ctx.cursor_row()).unwrap_or(0);
    let (name, reading) = match ctx.cursor_row() {
        Row::Bank(_) => (params::BANK_ROW_NAME.to_string(), ctx.bank.as_ref().map_or(String::new(), |b| b.reading(usize::MAX))),
        Row::Control(i) => (ctx.name(i), ctx.reading(i)),
    };
    let readout = Line::from(vec![
        Span::styled(format!(" {name} "), theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(reading, theme::bright()),
        Span::styled(format!("  \u{00B7} {} {}/{}", section.name, at + 1, rows.len()), theme::dim()),
    ]);
    // The reading spelled out drags as its knob does.
    let reading_control = match ctx.cursor_row() {
        Row::Bank(program) => Control::Bank(program),
        Row::Control(i) => Control::Inst(i),
    };
    let (hot, stage) = ctx.hot();
    let picture = |buf: &mut Buffer, r: Rect, hits: &mut HitMap| face_picture(buf, r, ctx, (hot, stage), hits);
    let names: Vec<&str> = ctx.sections.iter().map(|s| s.name).collect();
    super::face::draw(
        frame.buffer_mut(),
        rest,
        &Face {
            title,
            pages: names,
            page,
            knobs,
            selected: Some(at),
            readout,
            ink: ctx.ink,
            picture: &picture,
            readout_controls: &[(1, reading_control)],
        },
        ctx.focused,
        hits,
        &|knob| match rows.get(knob) {
            Some(Row::Bank(program)) => Control::Bank(*program),
            Some(Row::Control(i)) => Control::Inst(*i),
            None => Control::Inst(section.start),
        },
    );
}

/// The face's picture: the one the page changes, big, with the filter (or,
/// on the filter's own page, the envelope that sweeps it) beside it. The
/// big one's handles drag: they are the page's own controls, so a drag
/// keeps the page — one on the picture beside would turn the face to that
/// picture's page under the hand.
fn face_picture(buf: &mut Buffer, area: Rect, ctx: &Ctx, (hot, stage): (Option<Picture>, Option<crate::ui::kit::pictures::Stage>), hits: &mut HitMap) {
    let main = hot.unwrap_or(Picture::Filter);
    let side = if main == Picture::Filter { Picture::FilterEnv } else { Picture::Filter };
    let big = if area.width < 48 { area } else { Rect { width: area.width * 2 / 3 - 1, ..area } };
    let handles = framed_picture(buf, big, ctx, main, hot.is_some(), stage);
    crate::ui::hit::handles(hits, big, &handles);
    if area.width >= 48 {
        let x = area.x + area.width * 2 / 3 + 1;
        framed_picture(buf, Rect { x, width: area.right() - x, ..area }, ctx, side, false, None);
    }
}

// ── The index ──

/// The narrow column's list of the panel's sections while the `[inst]` tab
/// shows the controls: the cursor's section lit, `j`/`k` jumping between
/// them.
pub(in crate::ui) fn render_index(frame: &mut Frame, area: Rect, nav: &NavState, focused: bool, hits: &mut HitMap) {
    let list = nav.panel_sections();
    let here = section_of(&list, nav.clip_view.synth_param_cursor);
    let rows = usize::from(area.height.saturating_sub(2));
    let first = here.map_or(0, |h| (h + 1).saturating_sub(rows));
    let mut lines = vec![Line::from(Span::styled("  sections", theme::dim()))];
    for (i, section) in list.iter().enumerate().skip(first).take(rows) {
        let lit = here == Some(i);
        let style = if lit && focused {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else if lit {
            theme::bright()
        } else {
            theme::normal()
        };
        let name = if section.name.is_empty() {
            format!("{}\u{2013}{}", section.start + 1, section.end)
        } else {
            section.name.to_string()
        };
        hits.line(area, lines.len(), Target::Row(List::Sections, i));
        lines.push(Line::from(vec![
            Span::styled(if lit { " \u{25B6} " } else { "   " }, style),
            Span::styled(format!("{name:<11}"), style),
            Span::styled(format!("{:>2}", section.len()), theme::dim()),
        ]));
    }
    if focused && lines.len() < usize::from(area.height) {
        lines.push(Line::from(Span::styled("  j/k jump \u{00b7} l the panel", theme::dim())));
    }
    lines.truncate(usize::from(area.height));
    frame.render_widget(Paragraph::new(lines), area);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packing keeps every section, in order, each on exactly one page, and
    /// a section taller than the pane still gets a page.
    #[test]
    fn packing_keeps_every_section_once() {
        let list = phosphor_app::device::sections::sections(InstrumentType::Teo5);
        for (w, h) in [(136, 12), (80, 9), (35, 8), (20, 3)] {
            let pages = pack(list, w, h);
            let flat: Vec<usize> = pages.iter().flat_map(|p| p.iter().map(|b| b.section)).collect();
            assert_eq!(flat, (0..list.len()).collect::<Vec<_>>(), "{w}x{h}");
            assert!(pages.iter().all(|p| !p.is_empty()), "{w}x{h} made an empty page");
            // Every box starts inside the pane, in a column the pane has.
            for b in pages.iter().flatten() {
                assert!(b.column < (w / BOX_W).max(1), "{w}x{h}: {b:?} is off the side");
                assert!(b.y == 0 || b.y + (list[b.section].len() as u16) < h + 1, "{w}x{h}: {b:?} runs off the bottom");
            }
        }
        assert_eq!(pack(&[], 100, 10).len(), 0);
    }
}
