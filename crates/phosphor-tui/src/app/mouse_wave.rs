//! The sampler's waveform under the mouse: the trim strip's two markers and
//! the chop screen's cuts.
//!
//! Both draw the whole recording across the pane, so a column is a stretch
//! of its frames. In the strip a press near a marker takes hold of it, and
//! a press away from both brings the nearer one to the pointer and holds
//! it there, as a click where the edge should go does in a sampler's
//! editor. Each column the pointer crosses puts the edge at that column
//! through the same setter `h`/`l` and `H`/`L` nudge through, snapped as
//! `z` says, and the whole drag is one undo step. The region is heard once,
//! when the button comes up, rather than on every column.
//!
//! On the chop screen a press on a cut, or a column either side of it,
//! takes hold of it, its slice the one under the cursor; a press between
//! cuts picks that slice, as h/l walk to it, and plays it. A dragged cut
//! stops short of its neighbours as the held keys' cut does, and its slice
//! plays when it is let go. The chop is a plan, not on the undo stack until
//! it lands, so Esc mid-drag puts the cuts back as they were (see
//! `mouse_drag`).

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use phosphor_app::sampler::trim::TrimEdge;

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::{Target, ViewTab};
use crate::ui::{wave_column, wave_frame};

/// How near a cut a press must land to take hold of it, in columns: the
/// cut's own and one either side, since a one-cell mark is a small target.
const CUT_REACH: usize = 1;

impl App {
    /// A press on the waveform: a marker or a cut taken hold of, or a
    /// slice picked.
    pub(super) fn press_wave(&mut self, event: &MouseEvent) {
        // The keys onto the pads first, as a click on any tab's thing takes
        // them there: the strip's and the chop's keys go on from here.
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) || !self.reach_tab(ViewTab::Main(ClipTab::Pads)) {
            return;
        }
        let Some((column, width)) = self.wave_column_at(event.column) else { return };
        if self.nav.chop_here().is_some() {
            self.press_cut(event, column, width);
        } else {
            self.press_trim(event, column, width);
        }
    }

    /// The column of the waveform under `x`, and the waveform's width.
    fn wave_column_at(&self, x: u16) -> Option<(usize, usize)> {
        let rect = self.mouse.hits.find(Target::Wave)?;
        let width = usize::from(rect.width.max(1));
        Some((usize::from(x.saturating_sub(rect.x)).min(width - 1), width))
    }

    /// A press in the trim strip: the nearer marker held, and brought to
    /// the pointer.
    fn press_trim(&mut self, event: &MouseEvent, column: usize, width: usize) {
        // A frozen track's sound is its frozen audio: asked first, as the
        // trim strip's keys ask, and nothing held.
        if self.clip_view_edit_refused() {
            return;
        }
        let Some(((start, end), frames)) = self.trim_region() else { return };
        let (a, b) = (wave_column(start, frames, width), wave_column(end.saturating_sub(1), frames, width));
        // Outside the region it is the edge on that side; inside, the
        // nearer one, the start when they are as near.
        let edge = if column < a || (column <= b && column - a <= b - column) {
            TrimEdge::Start
        } else {
            TrimEdge::End
        };
        let on = if edge == TrimEdge::Start { a } else { b };
        let origin = (column as i64, i64::from(edge == TrimEdge::End));
        self.take_hold(Target::Wave, event, origin).moved = (on as i64, 0);
        if column != on {
            self.put_trim_edge(edge, column, frames, width);
            if let Some(grab) = self.mouse.grab.as_mut() {
                grab.moved.0 = column as i64;
            }
        }
    }

    /// An edge of the trim put at `column`: the start at the column's first
    /// frame, the end after its last, so the marker is drawn in the column
    /// it was put in.
    fn put_trim_edge(&mut self, edge: TrimEdge, column: usize, frames: u64, width: usize) {
        let frame = match edge {
            TrimEdge::Start => wave_frame(column, frames, width),
            TrimEdge::End => wave_frame(column + 1, frames, width),
        };
        self.set_trim_edge(edge, frame as i64);
    }

    /// A press on the chop screen: a cut near the pointer held for a drag,
    /// or the slice under it picked and heard.
    fn press_cut(&mut self, event: &MouseEvent, column: usize, width: usize) {
        let Some(chop) = self.nav.chop_here() else { return };
        let plan = &chop.plan;
        let frames = plan.pcm().frames();
        let near = plan
            .cuts()
            .iter()
            .map(|cut| wave_column(cut.frame, frames, width).min(width - 1).abs_diff(column))
            .enumerate()
            .min_by_key(|&(_, distance)| distance)
            .filter(|&(_, distance)| distance <= CUT_REACH);
        let Some((cut, _)) = near else {
            // Between cuts: the slice the pointer is in; before the first
            // cut, nothing.
            let frame = wave_frame(column, frames, width);
            if let Some(slice) = plan.slices().iter().rposition(|(start, _)| *start <= frame) {
                self.pick_chop_slice(slice);
                self.audition_chop_slice();
            }
            return;
        };
        let cuts = chop.mark();
        self.pick_chop_slice(cut);
        let grab = self.take_hold(Target::Wave, event, (column as i64, cut as i64));
        grab.moved = (column as i64, 0);
        grab.cuts_before = Some(cuts);
    }

    /// The pointer moved with a marker or a cut held: put at the column
    /// it is over now.
    pub(super) fn drag_wave(&mut self, grab: &mut Grab) {
        let Some((column, width)) = self.wave_column_at(grab.at.0) else { return };
        if column as i64 == grab.moved.0 {
            return;
        }
        grab.moved.0 = column as i64;
        if grab.cuts_before.is_some() {
            let Some(frames) = self.nav.chop_here().map(|c| c.plan.pcm().frames()) else { return };
            self.set_chop_cut(wave_frame(column, frames, width));
        } else if self.clip_view_edit_refused() {
            return;
        } else if let Some((_, frames)) = self.trim_region() {
            let edge = if grab.origin.1 == 0 { TrimEdge::Start } else { TrimEdge::End };
            self.put_trim_edge(edge, column, frames, width);
        }
        self.fold_grab(grab);
    }

    /// The waveform let go: what was moved is heard — the region from its
    /// start, or the slice the cut begins.
    pub(super) fn hear_wave(&mut self, grab: &Grab) {
        if grab.cuts_before.is_some() {
            self.audition_chop_slice();
        } else if self.nav.clip_view.sampler.trim.is_some() {
            self.preview_sampler_layer(self.sampler_preview_mode());
        }
    }
}
