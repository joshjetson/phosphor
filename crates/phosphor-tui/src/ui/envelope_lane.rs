//! UI rendering: an automation lane row under its track — the control it
//! draws, in a header as wide as the track's, beside the curve on the
//! song's window.
//!
//! The curve is braille, two dots of time a cell and twelve of height over
//! the row's three rows, read off the same window the clips and the ruler
//! are, so a point sits under the beat it is on. Each point is a `●` on
//! the line; the lane's cursor, while the lane has the keys, is a column
//! lit down the row. A lane with no points is a dim flat line at the
//! control's setting: not automation until a point is drawn. An overridden
//! lane — its control turned since — is drawn grey, its header saying
//! `off`, until Backspace (or the transport's `auto`) plays it again.

use phosphor_app::envelope::{self, Param};
use phosphor_app::lfo::Target as Control;

use super::kit::plot::{braille_bit, braille_char};
use super::lanes::{brace_shown, lane_view, playhead_column, span_columns};
use super::*;

/// The lane row for track `index`.
pub(super) fn render_lane_row(frame: &mut Frame, area: Rect, nav: &NavState, index: usize, snap: &TransportSnapshot, hits: &mut HitMap) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(header_width(area.width)), Constraint::Length(1), Constraint::Min(4)])
        .split(area);
    hits.add(cols[0], Target::EnvelopeHead(index));
    render_head(frame, cols[0], nav, index, snap);
    let sep: Vec<Line> = (0..area.height).map(|_| Line::from(Span::styled("\u{2502}", theme::border_style()))).collect();
    frame.render_widget(Paragraph::new(sep), cols[1]);
    hits.add(cols[2], Target::Envelope(index));
    render_curve(frame, cols[2], nav, index, snap);
}

/// What the lane under track `index` shows: its shown lane's control and
/// points, whether it is overridden, and the control's setting as a place
/// on its travel — the flat line a lane with no points draws.
struct Shown<'a> {
    param: Option<Param>,
    points: &'a [envelope::Point],
    overridden: bool,
    setting: Option<f32>,
}

impl<'a> Shown<'a> {
    fn of(track: &'a TrackState) -> Self {
        let index = track.automation.shown;
        let lane = track.automation.get(index);
        // A track with no lanes offers its fader, as the chooser opens on.
        let param = match lane {
            Some(_) => envelope::resolved(track, index),
            None => Some(envelope::FIRST_PARAM),
        };
        let overridden = lane.is_some_and(|l| l.overridden);
        Shown {
            param,
            points: lane.map_or(&[], |l| l.points.as_slice()),
            overridden,
            setting: param.and_then(|p| envelope::setting_position(track, p)),
        }
    }

    /// The place on the travel at `tick`.
    fn at(&self, tick: i64) -> Option<f32> {
        envelope::position_at(self.points, tick as f64).or(self.setting)
    }

    /// Whether a knob is being recorded into this lane now: drawn in
    /// record's red while it is.
    fn writing(&self, nav: &NavState, track: &TrackState) -> bool {
        track.mixer_id.zip(self.param).is_some_and(|(id, param)| nav.automation.record.writes(id, param))
    }
}

/// The header: the control's name and the lane's place among the track's
/// lanes, the value where the playhead is (or the cursor, while the lane
/// has the keys), and the lane's keys.
fn render_head(frame: &mut Frame, area: Rect, nav: &NavState, index: usize, snap: &TransportSnapshot) {
    let Some(track) = nav.tracks.get(index) else { return };
    let w = usize::from(area.width);
    let tc = theme::track_color(track.color_index);
    let here = nav.focused_pane == Pane::Tracks && nav.track_cursor == index && nav.cursor_on_lane();
    let shown = Shown::of(track);
    let lanes = track.automation.len();
    let name = match (track.automation.shown_lane(), shown.param) {
        (Some(lane), None) => format!("{} gone", envelope::name(track, lane.param)),
        (_, param) => envelope::name(track, param.unwrap_or(envelope::FIRST_PARAM)),
    };
    let count = if lanes > 1 { format!(" {}/{lanes}", track.automation.shown + 1) } else { String::new() };
    let mark = if here { "\u{25B8}" } else { " " };
    let room = w.saturating_sub(count.chars().count() + 1);
    let title = format!("{mark}{}", phosphor_app::state::elide_right(&name, room));
    let title_style = if here { theme::btn_style(false, true, tc) } else { Style::default().fg(tc).bg(theme::bg_val()) };
    let missing = track.automation.shown_lane().is_some() && shown.param.is_none();
    let title_style = if missing { super::missing_style() } else { title_style };

    let tick = if nav.lane_has_keys() && here { nav.automation.cursor } else { snap.position_ticks };
    let value = if shown.overridden {
        Span::styled(" off \u{00b7} \u{232B} plays", theme::amber())
    } else if shown.points.is_empty() {
        Span::styled(" not drawn", theme::dim())
    } else {
        let reading = shown
            .param
            .zip(shown.at(tick))
            .and_then(|(p, at)| Some(readout(nav, track, p, envelope::value_of(track, p, at)?)))
            .unwrap_or_default();
        let ink = if shown.writing(nav, track) { Style::default().fg(theme::rec_active_val()) } else { theme::normal() };
        Span::styled(format!(" {reading}"), ink)
    };
    let keys = if w >= 20 { " c pick \u{00b7} [ ] lane" } else { " c [ ]" };
    let lines = vec![
        Line::from(vec![Span::styled(title, title_style), Span::styled(count, theme::dim())]),
        Line::from(value),
        Line::from(Span::styled(keys, theme::dim())),
    ];
    let lines: Vec<Line> = lines.into_iter().take(usize::from(area.height)).map(|l| fit_line(l, w)).collect();
    frame.render_widget(Paragraph::new(lines).style(theme::bg()), area);
}

/// The curve over the song's window.
fn render_curve(frame: &mut Frame, area: Rect, nav: &NavState, index: usize, snap: &TransportSnapshot) {
    let Some(track) = nav.tracks.get(index) else { return };
    let (w, h) = (usize::from(area.width), usize::from(area.height));
    if w == 0 || h == 0 {
        return;
    }
    let view = lane_view(nav, snap);
    let mut grid: Vec<Vec<(char, Style)>> = vec![vec![(' ', theme::bg()); w]; h];
    super::lanes::draw_gridlines(&mut grid, &view, &nav.tempo, w);
    if let Some(step) = nav.lane_grid.filter(|_| nav.clip_snap) {
        super::lanes::draw_chosen_grid(&mut grid, &view, &nav.tempo, step, w);
    }
    // The brace, while it is edited or looping: what `y` and `d` take.
    if brace_shown(nav) {
        if let Some((a, b)) = span_columns(&view, nav.loop_editor.start, nav.loop_editor.end, w) {
            for row in &mut grid {
                for cell in &mut row[a..b] {
                    cell.1 = cell.1.bg(theme::loop_band());
                }
            }
        }
    }
    let editing = nav.lane_has_keys() && nav.track_cursor == index;
    if editing {
        let x = view.column(nav.automation.cursor, w);
        if (0..w as i64).contains(&x) {
            for row in &mut grid {
                row[x as usize].1 = row[x as usize].1.bg(theme::col_row_bg());
            }
        }
    }

    let shown = Shown::of(track);
    let tc = theme::track_color(track.color_index);
    let ink = if shown.writing(nav, track) {
        theme::rec_active_val()
    } else if shown.points.is_empty() || shown.param.is_none() {
        theme::dim_val()
    } else if shown.overridden {
        theme::quiet_val()
    } else {
        tc
    };
    // The line: each half cell's place, joined to the one before it so a
    // jump is a stroke, not a gap.
    let levels = h * 4;
    let level_of = |at: f32| ((1.0 - at.clamp(0.0, 1.0)) * (levels - 1) as f32).round() as usize;
    let mut dots = vec![vec![0u8; w]; h];
    let mut last: Option<usize> = None;
    for half in 0..w * 2 {
        let Some(at) = shown.at(view.tick_at(half, w * 2)) else { break };
        let level = level_of(at);
        let (from, to) = last.map_or((level, level), |l| (l.min(level), l.max(level)));
        for dot in from..=to {
            dots[dot / 4][half / 2] |= braille_bit(dot % 4, half % 2 == 1);
        }
        last = Some(level);
    }
    for (r, row) in grid.iter_mut().enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            if dots[r][x] != 0 {
                *cell = (braille_char(dots[r][x]), Style::default().fg(ink).bg(cell.1.bg.unwrap_or(theme::bg_val())));
            }
        }
    }
    // The points, on the line, the held one bright.
    let held = editing.then_some(nav.automation.held).flatten();
    for (i, p) in shown.points.iter().enumerate() {
        let x = view.column(p.tick, w);
        if !(0..w as i64).contains(&x) {
            continue;
        }
        let r = (level_of(p.position) / 4).min(h - 1);
        let cell = &mut grid[r][x as usize];
        let bg = cell.1.bg.unwrap_or(theme::bg_val());
        let style = if held == Some(i) {
            Style::default().fg(theme::amber_bright_val()).bg(bg).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(ink).bg(bg).add_modifier(Modifier::BOLD)
        };
        *cell = ('\u{25CF}', style);
    }
    // The playhead runs down the lane where it is empty, and lights the
    // curve where it crosses it rather than breaking the line there.
    if let Some(px) = playhead_column(&view, snap, w) {
        for row in &mut grid {
            let cell = &mut row[px];
            let bg = cell.1.bg.unwrap_or(theme::bg_val());
            if cell.0 == '\u{25CF}' || super::kit::plot::is_braille(cell.0) {
                cell.1 = cell.1.fg(theme::amber_val()).add_modifier(Modifier::BOLD);
            } else {
                *cell = ('\u{2502}', Style::default().fg(theme::amber_val()).bg(bg));
            }
        }
    }
    frame.render_widget(Paragraph::new(super::cells::grid_to_lines(grid)), area);
}

/// What `value` of `param` on `track` reads as, in the control's own
/// words: `-6 dB`, `L40`, `muted`, `2.4k`, `35%`.
pub(crate) fn readout(nav: &NavState, track: &TrackState, param: Param, value: f32) -> String {
    use phosphor_app::format::{db_text, pan_label};
    match param {
        Param::Mute => (if value >= 0.5 { "muted" } else { "on" }).into(),
        Param::Control(Control::Volume | Control::Send(_)) => db_text(value),
        Param::Control(Control::Pan) => pan_label(value),
        Param::Control(Control::Instrument(control)) => {
            let mut params = track.synth_params.clone();
            if let Some(at) = params.get_mut(control) {
                *at = value;
            }
            let key = track.plugin.as_ref().and_then(|p| p.live);
            super::params::value_text(track.instrument_type, &params, control, key)
        }
        Param::Control(Control::Effect { slot, param: control }) => {
            let Some(fx) = track.fx_chain.get(slot) else { return super::fx::trim_number(value) };
            if let FxType::Plugin(id) = fx.fx_type {
                if let Some(p) = phosphor_app::plugins::layout(id).and_then(|l| l.params.get(control).cloned()) {
                    let key = fx.plugin.as_ref().and_then(|p| p.live);
                    return super::plugin_value_text(key, control, &p, f64::from(value));
                }
            }
            super::fx::row_reading(nav, fx, control, value).unwrap_or_else(|| {
                let unit = phosphor_app::fx::param_info(fx.fx_type, control).map_or("", |i| i.unit);
                format!("{} {unit}", super::fx::trim_number(value)).trim_end().to_string()
            })
        }
    }
}
