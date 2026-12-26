//! A drawn LFO on the screen: its picture on the panel's strip, and the
//! editor `e` opens over the panel (`-- CURVE --`) — one cycle across the
//! box, the points on it, the cursor's lit, where the newest note is in the
//! cycle moving across.
//!
//! [`PlotMap`] is the one mapping between the plot's cells and a place and
//! level on the curve: the drawing places points by it and the mouse reads
//! clicks back through it, so what is clicked is what was drawn.

use phosphor_app::wavetable::curve_edit::GRIDS;
use phosphor_plugin::curve::Curve;
use ratatui::buffer::Buffer;

use super::*;
use crate::ui::kit::pictures as pic;
use crate::ui::kit::{put_char, put_str};

/// How high a level of 1 draws in the plot, as `pictures::wave` draws it:
/// a little short of the frame, so the peaks stay off it.
const PEAK: f64 = 0.46;

/// The plot's cells as a place along the cycle and a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlotMap(pub Rect);

impl PlotMap {
    /// The cell a point at place `x` and level `y` is drawn in.
    #[must_use]
    pub fn cell_of(self, x: f32, y: f32) -> (u16, u16) {
        let r = self.0;
        let col = r.x + (f64::from(x) * f64::from(r.width.saturating_sub(1))).round() as u16;
        let up = (0.5 + PEAK * f64::from(y)) * f64::from(r.height.saturating_sub(1));
        (col, r.bottom().saturating_sub(1).saturating_sub(up.round() as u16))
    }

    /// The place and level a cell stands for.
    #[must_use]
    pub fn place_of(self, col: u16, row: u16) -> (f32, f32) {
        let r = self.0;
        let x = f64::from(col.saturating_sub(r.x)) / f64::from(r.width.saturating_sub(1).max(1));
        let up = f64::from(r.bottom().saturating_sub(1).saturating_sub(row)) / f64::from(r.height.saturating_sub(1).max(1));
        (x.clamp(0.0, 1.0) as f32, ((up - 0.5) / PEAK).clamp(-1.0, 1.0) as f32)
    }

    /// How much of the cycle `cells` columns are: how close a click must
    /// land to pick a point up.
    #[must_use]
    pub fn reach(self, cells: u16) -> f32 {
        f32::from(cells) / f32::from(self.0.width.max(1))
    }
}

/// `cycles` cycles of `curve` as a picture, where the newest note is
/// marked when `now` is.
pub(crate) fn picture(buf: &mut Buffer, area: Rect, curve: &Curve, cycles: f64, ink: Color, now: Option<f64>) {
    pic::wave(buf, area, &|t| curve.level(t * cycles), ink, now.map(|t| t / cycles));
}

/// The editor over the panel, while `e` has it open.
pub(crate) fn render_editor(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let (Some(edit), Some(curve)) = (nav.curve_edit(), nav.curve_edit().and_then(|e| nav.lfo_curve(e.lfo))) else { return };
    let area = frame.area();
    let w = area.width.saturating_sub(4).min(100);
    let h = area.height.saturating_sub(4).min(16);
    if w < 20 || h < 6 {
        return;
    }
    let at = Rect::new(area.x + (area.width - w) / 2, area.y + 1, w, h);
    frame.render_widget(Clear, at);
    let custom = phosphor_dsp::wavetable::lfo::Shape::of(nav.wavetable_panel().unwrap_or(&[]), edit.lfo)
        == phosphor_dsp::wavetable::lfo::Shape::Custom;
    let snap = if edit.snap { format!("snap 1/{}", GRIDS[edit.grid]) } else { "snap off".into() };
    let title = format!(
        " lfo {} \u{00b7} {} \u{00b7} {} points \u{00b7} {snap} ",
        edit.lfo + 1,
        if custom { "custom" } else { "from its shape" },
        curve.points().len()
    );
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD))),
        at,
    );
    let plot = Rect::new(at.x + 2, at.y + 1, at.width.saturating_sub(4), at.height.saturating_sub(3));
    hits.cover(at, Target::Cover);
    hits.add(plot, Target::CurvePlot);
    let buf = frame.buffer_mut();
    let now = phase_now(nav, edit.lfo);
    picture(buf, plot, &curve, 1.0, theme::glow().accent, now);
    let map = PlotMap(plot);
    for (i, p) in curve.points().iter().enumerate() {
        let (col, row) = map.cell_of(p.x, p.y);
        let here = i == edit.point;
        let style = match (here, edit.held) {
            (true, true) => Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD),
            (true, false) => theme::amber_bright().add_modifier(Modifier::BOLD),
            (false, _) => theme::bright(),
        };
        put_char(buf, col, row, if here { '\u{25c9}' } else { '\u{25cf}' }, style);
    }
    let p = curve.points()[edit.point.min(curve.points().len() - 1)];
    let words = format!(
        "point {} \u{00b7} at {:.3} \u{00b7} level {:+.2} \u{00b7} bend {:+.2}",
        edit.point + 1,
        p.x,
        p.y,
        p.bend
    );
    put_str(buf, plot.x, at.bottom().saturating_sub(2), &phosphor_app::state::elide_right(&words, usize::from(plot.width)), theme::muted());
}

/// Where the newest note's LFO `l` is in its cycle, from the engine's tap.
pub(crate) fn phase_now(nav: &NavState, l: usize) -> Option<f64> {
    let id = nav.current_track()?.mixer_id?;
    nav.wavetable_engines.tap(id)?.push(phosphor_dsp::wavetable::lfo_phase_slot(l)).map(f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cell read back is the place it was drawn for, to within a cell,
    /// and the corners are the corners.
    #[test]
    fn a_cell_reads_back_as_its_place() {
        let f = PlotMap(Rect::new(10, 5, 41, 9));
        assert_eq!(f.cell_of(0.0, 0.0), (10, 9));
        assert_eq!(f.cell_of(1.0, 1.0).0, 50);
        for &(x, y) in &[(0.0f32, 0.0f32), (0.25, 0.8), (0.6, -0.5), (1.0, -1.0)] {
            let (col, row) = f.cell_of(x, y);
            let (bx, by) = f.place_of(col, row);
            assert!((bx - x).abs() <= 1.0 / 40.0 + 1e-6, "{x} came back {bx}");
            assert!((by - y).abs() <= 1.0 / (8.0 * PEAK as f32) + 1e-6, "{y} came back {by}");
        }
    }
}
