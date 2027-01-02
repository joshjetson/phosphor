//! UI rendering: the `-- LFO --` panel, and an LFO's row in `[trk fx]`.
//!
//! The panel is a small box over the screen rather than a page of its own:
//! the player wants to see the control it moves while shaping it. It sits
//! at the top when the control is in the lower half (a panel, the chain)
//! and at the bottom when it is on the tracks, so the knob stays in view.

use phosphor_app::lfo::panel::{self as lfo_panel, Open, Row};
use phosphor_app::lfo::{self, Lfo};

use super::*;

/// The panel's width, at most; a narrow terminal gets what it has.
const PANEL_WIDTH: u16 = 40;

/// Below this many rows the panel leaves its key lines to the hint bar,
/// which says the same, so the box covers less of what it is shaping.
const ROOM_FOR_KEYS: u16 = 20;

/// Rows the LFO's wave takes in the panel, where there is room for it.
const WAVE_ROWS: u16 = 3;

pub(super) fn render_lfo_panel(frame: &mut Frame, nav: &NavState, open: Open, snap: &TransportSnapshot, hits: &mut HitMap) {
    let Some(track) = open.track(&nav.tracks).and_then(|at| nav.tracks.get(at)) else { return };
    let Some(lfo) = track.lfos.get(open.slot) else { return };
    let area = frame.area();
    let rows = Row::ALL.len() as u16;
    let keys = area.height >= ROOM_FOR_KEYS;
    // Header, the control's travel, the rows, the border — and the wave, a
    // blank and two lines of keys where there is room.
    let wave_rows = if keys { WAVE_ROWS } else { 0 };
    let mh = (rows + wave_rows + if keys { 7 } else { 4 }).min(area.height.saturating_sub(2));
    let mw = PANEL_WIDTH.min(area.width.saturating_sub(4));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = if nav.focused_pane == Pane::Tracks {
        area.height.saturating_sub(mh + 1)
    } else {
        1
    };
    let box_area = Rect::new(mx, my, mw, mh);
    clear(frame, box_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(" lfo ", theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, box_area);

    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));
    let width = inner.width as usize;
    let live = lfo::is_live(track, open.slot);
    let name = nav.lfo_name(track, lfo.target);
    let header_style = if live { theme::amber_bright().add_modifier(Modifier::BOLD) } else { missing_style() };
    let state = if !live {
        " \u{00b7} not playing"
    } else if lfo.muted {
        " \u{00b7} muted"
    } else {
        ""
    };
    let mut lines = vec![Line::from(vec![
        Span::styled(phosphor_app::state::elide_right(&format!("\u{223F} {name}"), width.saturating_sub(state.chars().count())), header_style),
        Span::styled(state, theme::dim()),
    ])];
    // The control's travel, filled to its setting, the swing on it: what is
    // being shaped, moving, wherever its own knob is on the screen.
    let setting = lfo::taper(track, lfo.target).ok().zip(lfo::base(track, lfo.target)).map(|(t, b)| t.position(b));
    if let Some(setting) = setting {
        let bar = super::params::bar(setting, width.saturating_sub(2).min(30), Mark::of(nav, track, lfo.target).swing);
        lines.push(Line::from(Span::styled(format!("  {bar}"), theme::muted())));
    }
    // Room for the wave, drawn after the words.
    let wave_at = inner.y + lines.len() as u16;
    for _ in 0..wave_rows {
        lines.push(Line::from(""));
    }
    for (i, row) in Row::ALL.into_iter().enumerate() {
        hits.line(inner, lines.len(), Target::Control(Control::Lfo(i)));
        let here = open.row == row;
        let value_style = if here && open.held {
            Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD)
        } else if here {
            theme::amber_bright()
        } else {
            theme::normal()
        };
        lines.push(Line::from(vec![
            Span::styled(if here { "\u{25B8} " } else { "  " }, theme::amber_bright()),
            Span::styled(format!("{:<6}", row.label()), if here { theme::amber_bright() } else { theme::muted() }),
            Span::styled(lfo_panel::reading(lfo, row), value_style),
        ]));
    }
    if keys {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            if open.held { "held \u{00b7} h/l turns \u{00b7} esc lets go" } else { "j/k pick \u{00b7} h/l turn \u{00b7} enter hold" },
            theme::dim(),
        )));
        lines.push(Line::from(Span::styled("m mute \u{00b7} d remove \u{00b7} y/p \u{00b7} esc", theme::dim())));
    }
    lines.truncate(inner.height as usize);
    frame.render_widget(Paragraph::new(lines), inner);
    crate::ui::kit::slider_px::sliders(frame.buffer_mut(), inner);
    if wave_rows > 0 && wave_at + wave_rows <= inner.bottom() {
        wave(frame.buffer_mut(), Rect::new(inner.x + 2, wave_at, inner.width.saturating_sub(4), wave_rows), lfo, snap);
    }
}

/// Two cycles of the LFO's wave — turned over when its depth is — and,
/// while the song plays an LFO that follows it, where in its cycle it is.
/// A free-running LFO's place is the engine's clock's, which the screen
/// does not keep, so it has no dot.
fn wave(buf: &mut ratatui::buffer::Buffer, area: Rect, lfo: &Lfo, snap: &TransportSnapshot) {
    const CYCLES: f64 = 2.0;
    let sign = if lfo.depth < 0 { -1.0 } else { 1.0 };
    let start = f64::from(lfo.phase % 360) / 360.0;
    let level = |x: f64| {
        let at = start + x * CYCLES;
        sign * f64::from(lfo.shape.level(at.fract(), at.floor() as i64, lfo.seed))
    };
    let now = (snap.playing && lfo.sync).then(|| {
        let cycles = lfo.cycles(phosphor_core::modulation::When::Song { tick: snap.position_ticks as f64, seconds: 0.0 });
        (cycles - start).rem_euclid(1.0) / CYCLES
    });
    let ink = if lfo.muted { theme::dim_val() } else { theme::glow().accent };
    super::kit::pictures::wave(buf, area, &level, ink, now);
}

/// What an LFO or an automation lane adds to how its control is drawn: a
/// mark after its name — `•` drawn by a lane (`◦` while overridden), `∿`
/// swung by an LFO — and a `▒` on its bar where it is now.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Mark {
    pub carries: bool,
    /// A lane with points draws the control: `Some(overridden)`.
    pub lane: Option<bool>,
    /// The knob position the control is at now: where a playing lane has
    /// it at the playhead, or where the engine last put it for an LFO;
    /// `None` while neither moves it.
    pub swing: Option<f32>,
}

impl Mark {
    /// `target` on `track`, as its lane and the engine last moved it:
    /// nothing of an LFO waiting for another control — the instrument it
    /// was made on, swapped out. A scan of the track's eight LFO places
    /// and its lanes, per control drawn.
    pub fn of(nav: &NavState, track: &TrackState, target: phosphor_app::lfo::Target) -> Self {
        let lane = nav.automated(track, phosphor_app::envelope::Param::Control(target));
        let mut mark = Self { lane: lane.map(|l| l.overridden), swing: lane.and_then(|l| l.position), carries: false };
        let Some(slot) = track.lfos.slot_of(target) else { return mark };
        let Some(lfo) = track.lfos.get(slot) else { return mark };
        if lfo::resolved(track, slot) != Some(target) {
            return mark;
        }
        mark.carries = true;
        let swing = (!lfo.muted && lfo::is_live(track, slot))
            .then_some(track.handle.as_ref())
            .flatten()
            .and_then(|handle| handle.lfo.get(slot))
            .map(|at| f32::from_bits(at.load(std::sync::atomic::Ordering::Relaxed)))
            .filter(|at| !at.is_nan());
        mark.swing = mark.swing.or(swing);
        mark
    }

    /// A control of the panel the keys are on: none in source mode, whose
    /// panel is another instrument's for the moment.
    pub fn on_panel(nav: &NavState, param: usize) -> Self {
        match nav.current_track().filter(|_| nav.panel_source().is_none()) {
            Some(track) => Self::of(nav, track, phosphor_app::lfo::Target::Instrument(param)),
            None => Self::default(),
        }
    }

    /// A strip cell's value: where a lane or a swing has the control now,
    /// in the control's own units — or `base`, the setting, while the
    /// cursor is on the cell, where h and l turn the setting.
    pub fn strip_value(nav: &NavState, track: &TrackState, target: phosphor_app::lfo::Target, base: f32, focused: bool) -> f32 {
        let swing = Self::of(nav, track, target).swing.filter(|_| !focused);
        swing.zip(lfo::taper(track, target).ok()).map_or(base, |(at, taper)| taper.value(at))
    }

    /// `name` left-aligned in `width` cells, ending in its mark when a
    /// lane draws its control or an LFO swings it.
    pub fn name(self, name: &str, width: usize) -> String {
        let mark = match (self.lane, self.carries) {
            (Some(false), _) => '\u{2022}',
            (Some(true), _) => '\u{25E6}',
            (None, true) => '\u{223F}',
            (None, false) => return format!("{name:<width$}"),
        };
        let kept: String = name.chars().take(width.saturating_sub(1)).collect();
        format!("{:<width$}", format!("{kept}{mark}"))
    }
}

/// An LFO's row under the effects in `[trk fx]`: `∿ cutoff 1/1 ±25%`, red
/// when it is not playing, dim when muted.
pub(super) fn lfo_row(nav: &NavState, track: &TrackState, (slot, lfo): (usize, &Lfo), here: bool, width: usize) -> Line<'static> {
    let style = if !lfo::is_live(track, slot) {
        let red = missing_style();
        if here { red.add_modifier(Modifier::BOLD) } else { red }
    } else if here {
        theme::amber_bright().add_modifier(Modifier::BOLD)
    } else if lfo.muted {
        theme::dim()
    } else {
        theme::normal()
    };
    let text = format!(
        "\u{223F} {} {} {}",
        nav.lfo_name(track, lfo.target),
        lfo_panel::rate(lfo),
        if lfo.muted { "off".to_string() } else { lfo_panel::depth(lfo) }
    );
    Line::from(vec![
        Span::styled(if here { " \u{25B6} " } else { "   " }, style),
        Span::styled(phosphor_app::state::elide_right(&text, width.saturating_sub(3)), style),
    ])
}
