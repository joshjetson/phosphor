//! Drawing an LFO's shape: `e` on an LFO page (`-- CURVE --`).
//!
//! h/l walk the points; Enter holds one, and then h/l move it along the
//! cycle — a grid step with snap on (1/8, 1/16, 1/32 of a cycle, `` ` ``
//! cycles them, `#` turns snap off for 1/128) — and j/k move it down and
//! up a sixteenth; `,` and `.` bend the segment that leaves it; `a` adds a
//! point midway to the next, `d` takes one away (as notes go, without
//! asking: u brings it back). Esc lets go, and Esc again leaves.
//!
//! An LFO on a factory shape is drawn from that shape's points
//! ([`Shape::as_curve`]); the first edit makes them its own and turns the
//! shape knob to custom, in the same undo step. A point keeps its place
//! between its neighbours, so the one the cursor is on stays the one being
//! moved. Every change is an undo step; a run of moves or bends of one
//! point coalesces into one.

use std::sync::Arc;

use phosphor_dsp::wavetable::lfo::Shape;
use phosphor_dsp::wavetable::panel::{lfo, lfo_param, LFOS};
use phosphor_plugin::curve::{Curve, Point, MAX_POINTS};

use super::gesture::{Mode, Step};
use crate::state::undo::{UndoGesture, UndoScope};
use crate::state::NavState;

/// The grids a held point moves on, in cycles' divisions.
pub const GRIDS: [usize; 3] = [8, 16, 32];

/// How far a point moves along the cycle with snap off.
const FINE: f32 = 1.0 / 128.0;

/// How far j/k move a point's level.
const LEVEL_STEP: f32 = 1.0 / 16.0;

/// How far `,` and `.` bend a segment.
const BEND_STEP: f32 = 0.05;

/// The editor, open on one LFO.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurveEdit {
    pub lfo: usize,
    /// The point the cursor is on.
    pub point: usize,
    /// h/l and j/k move the point, rather than walking.
    pub held: bool,
    pub snap: bool,
    /// Which of [`GRIDS`] snap moves on.
    pub grid: usize,
}

impl CurveEdit {
    /// How far one press of h/l moves a held point along the cycle.
    #[must_use]
    pub fn step(&self) -> f32 {
        if self.snap { 1.0 / GRIDS[self.grid] as f32 } else { FINE }
    }
}

impl NavState {
    /// The LFO whose page the wavetable panel's cursor is on.
    #[must_use]
    pub fn lfo_page_here(&self) -> Option<usize> {
        self.wavetable_panel()?;
        let cursor = self.clip_view.synth_param_cursor;
        (0..LFOS).find(|&l| (lfo_param(l, 0)..lfo_param(l, lfo::COUNT)).contains(&cursor))
    }

    /// `e`: draw the shape of the LFO whose page the cursor is on.
    pub fn open_curve(&mut self) -> Step {
        let Some(l) = self.lfo_page_here() else {
            return Step::say("e on an LFO page draws its shape");
        };
        self.wavetable_mod.mode = Mode::Curve(CurveEdit { lfo: l, point: 0, held: false, snap: true, grid: 1 });
        Step::say("drawing the LFO \u{00b7} h/l a point \u{00b7} enter holds it \u{00b7} a adds \u{00b7} d deletes \u{00b7} esc leaves")
    }

    /// The editor, while it is open.
    #[must_use]
    pub fn curve_edit(&self) -> Option<CurveEdit> {
        match self.wavetable_mod.mode {
            Mode::Curve(edit) => Some(edit),
            _ => None,
        }
    }

    fn curve_edit_mut(&mut self) -> Option<&mut CurveEdit> {
        match &mut self.wavetable_mod.mode {
            Mode::Curve(edit) => Some(edit),
            _ => None,
        }
    }

    /// LFO `l`'s shape as points, as it plays: its own drawn curve when it
    /// is custom, its factory shape's points otherwise.
    #[must_use]
    pub fn lfo_curve(&self, l: usize) -> Option<Curve> {
        let params = self.wavetable_panel()?;
        Some(match Shape::of(params, l) {
            Shape::Custom => self.wavetable_curves().map_or_else(Curve::default, |c| c[l]),
            shape => shape.as_curve(),
        })
    }

    /// The editor and the curve it is on.
    fn editing(&self) -> Option<(CurveEdit, Curve)> {
        let edit = self.curve_edit()?;
        Some((edit, self.lfo_curve(edit.lfo)?))
    }

    /// h/l with nothing held: the point before or after, round the cycle.
    pub fn walk_curve_point(&mut self, delta: i32) {
        let Some(count) = self.editing().map(|(_, c)| c.points().len()) else { return };
        if let Some(edit) = self.curve_edit_mut() {
            edit.point = (edit.point as i32 + delta).rem_euclid(count as i32) as usize;
        }
    }

    /// Enter: hold the point, or let it go.
    pub fn hold_curve_point(&mut self) {
        if let Some(edit) = self.curve_edit_mut() {
            edit.held = !edit.held;
        }
    }

    /// Let go of the point, held or not.
    pub fn let_go_curve_point(&mut self) {
        if let Some(edit) = self.curve_edit_mut() {
            edit.held = false;
        }
    }

    /// Esc: let go of a held point, or leave the editor.
    pub fn back_out_of_curve(&mut self) {
        match self.curve_edit_mut() {
            Some(edit) if edit.held => edit.held = false,
            Some(_) => self.wavetable_mod.mode = Mode::Off,
            None => {}
        }
    }

    /// `#`: snap on or off.
    pub fn toggle_curve_snap(&mut self) -> Step {
        let Some(edit) = self.curve_edit_mut() else { return Step::default() };
        edit.snap = !edit.snap;
        let snap = edit.snap;
        let grid = GRIDS[edit.grid];
        Step::say(if snap { format!("snap on \u{00b7} 1/{grid} of a cycle") } else { "snap off \u{00b7} 1/128 of a cycle".into() })
    }

    /// `` ` ``: the next grid.
    pub fn cycle_curve_grid(&mut self) -> Step {
        let Some(edit) = self.curve_edit_mut() else { return Step::default() };
        edit.grid = (edit.grid + 1) % GRIDS.len();
        edit.snap = true;
        Step::say(format!("grid 1/{} of a cycle", GRIDS[edit.grid]))
    }

    /// A held point moved `along` grid steps and `up` level steps.
    pub fn move_curve_point(&mut self, along: i32, up: i32) -> Step {
        let Some((edit, curve)) = self.editing() else { return Step::default() };
        let p = curve.points()[edit.point.min(curve.points().len() - 1)];
        self.put_curve_point(p.x + along as f32 * edit.step(), p.y + up as f32 * LEVEL_STEP)
    }

    /// The cursor's point put at place `x` and level `y`: on the grid with
    /// snap, between its neighbours, so it stays the point the cursor is on.
    /// What a held key moves by, and where a drag puts it.
    pub fn put_curve_point(&mut self, x: f32, y: f32) -> Step {
        let Some((edit, curve)) = self.editing() else { return Step::default() };
        let points = curve.points();
        let i = edit.point.min(points.len() - 1);
        let low = if i == 0 { 0.0 } else { points[i - 1].x };
        let high = points.get(i + 1).map_or(1.0, |p| p.x);
        let step = edit.step();
        let x = if edit.snap { (x / step).round() * step } else { x }.clamp(low, high);
        self.edit_point(edit, &curve, i, Point { x, y: y.clamp(-1.0, 1.0), ..points[i] }, "move LFO point")
    }

    /// The point nearest place `x`, level `y` — within `reach` of the
    /// cycle along and a quarter of the range up — if one is: what a click
    /// picks up.
    #[must_use]
    pub fn curve_point_near(&self, x: f32, y: f32, reach: f32) -> Option<usize> {
        let (_, curve) = self.editing()?;
        let distance = |p: &Point| ((p.x - x) / reach).hypot((p.y - y) / 0.25);
        let (i, p) = curve.points().iter().enumerate().min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))?;
        (distance(p) <= 1.0).then_some(i)
    }

    /// The cursor onto point `i`, held: a press that picked it up.
    pub fn pick_curve_point(&mut self, i: usize) {
        if let Some(edit) = self.curve_edit_mut() {
            edit.point = i;
            edit.held = true;
        }
    }

    /// A point added at place `x`, level `y`, the cursor onto it and holding
    /// it: a click on empty space.
    pub fn add_curve_point_at(&mut self, x: f32, y: f32) -> Step {
        let Some((edit, curve)) = self.editing() else { return Step::default() };
        if curve.points().len() >= MAX_POINTS {
            return Step::say(format!("an LFO holds {MAX_POINTS} points \u{00b7} d takes one away"));
        }
        let at = curve.points().partition_point(|p| p.x <= x);
        let mut new = curve.points().to_vec();
        new.insert(at, Point::new(x, y, 0.0));
        let step = self.commit_curve(edit.lfo, Curve::new(&new), "add LFO point", false);
        self.pick_curve_point(at);
        step
    }

    /// The segment under place `x` bent `steps` more (or less): a vertical
    /// drag on it.
    pub fn bend_curve_at(&mut self, x: f32, steps: i32) -> Step {
        let Some((edit, curve)) = self.editing() else { return Step::default() };
        let i = curve.segment_at(f64::from(x));
        let p = curve.points()[i];
        let bend = (p.bend + steps as f32 * BEND_STEP).clamp(-1.0, 1.0);
        self.edit_point(edit, &curve, i, Point { bend, ..p }, "bend LFO segment")
    }

    /// `,` or `.`: the segment leaving the cursor's point bent less or more.
    pub fn bend_curve_point(&mut self, more: bool) -> Step {
        let Some((edit, curve)) = self.editing() else { return Step::default() };
        let i = edit.point.min(curve.points().len() - 1);
        let p = curve.points()[i];
        let bend = (p.bend + if more { BEND_STEP } else { -BEND_STEP }).clamp(-1.0, 1.0);
        self.edit_point(edit, &curve, i, Point { bend, ..p }, "bend LFO segment")
    }

    /// `a`: a point midway between the cursor's and the next, on the curve,
    /// the cursor onto it.
    pub fn add_curve_point(&mut self) -> Step {
        let Some((edit, curve)) = self.editing() else { return Step::default() };
        let points = curve.points();
        if points.len() >= MAX_POINTS {
            return Step::say(format!("an LFO holds {MAX_POINTS} points \u{00b7} d takes one away"));
        }
        let i = edit.point.min(points.len() - 1);
        let next = points.get(i + 1).map_or(1.0, |p| p.x);
        let x = 0.5 * (points[i].x + next);
        let y = curve.level(f64::from(x)) as f32;
        let mut new: Vec<Point> = points.to_vec();
        new.insert(i + 1, Point::new(x, y, 0.0));
        let step = self.commit_curve(edit.lfo, Curve::new(&new), "add LFO point", false);
        if let Some(edit) = self.curve_edit_mut() {
            edit.point = i + 1;
        }
        step
    }

    /// `d`: the cursor's point taken away; the last point stays.
    pub fn delete_curve_point(&mut self) -> Step {
        let Some((edit, curve)) = self.editing() else { return Step::default() };
        let points = curve.points();
        if points.len() <= 1 {
            return Step::say("the last point stays \u{00b7} move it instead");
        }
        let i = edit.point.min(points.len() - 1);
        let mut new: Vec<Point> = points.to_vec();
        new.remove(i);
        let step = self.commit_curve(edit.lfo, Curve::new(&new), "delete LFO point", false);
        if let Some(edit) = self.curve_edit_mut() {
            edit.point = i.min(new.len() - 1);
        }
        step
    }

    /// Point `i` of `curve` replaced by `point`, as a sweep that coalesces.
    fn edit_point(&mut self, edit: CurveEdit, curve: &Curve, i: usize, point: Point, label: &'static str) -> Step {
        let mut new = curve.points().to_vec();
        new[i] = point;
        self.commit_curve(edit.lfo, Curve::new(&new), label, true)
    }

    /// LFO `l`'s curve made `curve` — the shape turned to custom if it was
    /// not — as one undo step, or with `sweep` one a run coalesces into.
    /// The controls changed come back for the engine; the curves go by the
    /// reconcile pass.
    fn commit_curve(&mut self, l: usize, curve: Curve, label: &'static str, sweep: bool) -> Step {
        let track_idx = self.track_cursor;
        let before = self.undo_checkpoint(UndoScope::SynthParams { track_idx });
        let shape = lfo_param(l, lfo::SHAPE);
        let changed = self.write_knobs(&[(shape, Shape::Custom.knob())]);
        let track = &mut self.tracks[track_idx];
        let mut curves: Vec<Curve> = track.lfo_curves.as_deref().map_or_else(|| vec![Curve::default(); LFOS], <[Curve]>::to_vec);
        curves[l] = curve;
        track.lfo_curves = Some(Arc::from(curves));
        if sweep {
            self.commit_undo_coalesced(before, label, UndoGesture::SynthPanel { track_idx });
        } else {
            self.commit_undo(before, label);
        }
        Step { changed, say: None }
    }
}

#[cfg(test)]
mod tests;
