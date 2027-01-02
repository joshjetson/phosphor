//! App methods: the razor — clips cut in two.
//!
//! `S` on a selected or held clip cuts it at the playhead, to the nearest
//! sixteenth, as Ableton's split does at its marker. `t` on the lanes — or
//! a click on the ✂ beside the bar numbers — turns razor mode on: a cut
//! line on the track under the cursor that h/l walk a grid line at a time
//! (H/L a bar, j/k to the next track), `Enter` cutting there; the pointer
//! shows where a click would cut, snapped to the same grid, and a click
//! cuts. Keys and clicks mix freely; the mode stays until `Esc`, `t` or the
//! ✂ again, and a click away from the lanes leaves it as `Esc` does.
//!
//! Every cut, however it was asked for, goes through [`App::cut_clip`]:
//! refused in words on a linked clip or an edge, asked about on a frozen
//! track, one undo step, the right half selected. The cut itself is
//! `phosphor_app::state::razor`'s.

use crossterm::event::MouseEvent;
use phosphor_app::state::razor::{razor_step, snap};

use super::*;
use crate::state::{LoopStep, TrackElement};
use crate::ui::hit::Target;

impl App {
    /// The one road every cut takes: clip `clip_idx` on track `track_idx`
    /// cut at song tick `at`, in one undo step. The right half is selected
    /// after it — the piece left to cut when cutting left to right — and a
    /// held clip stays held on it. Answers whether it cut.
    pub(crate) fn cut_clip(&mut self, track_idx: usize, clip_idx: usize, at: i64) -> bool {
        if let Some(words) = self.nav.cut_refusal(track_idx, clip_idx, at) {
            self.flash(words);
            return false;
        }
        if self.ask_unfreeze_to_edit(track_idx) {
            return false;
        }
        let held = self.nav.element_locked;
        let looped = self.nav.tracks[track_idx].clips[clip_idx].loop_ticks.is_some();
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx });
        let Some(right) = self.nav.cut_clip(track_idx, clip_idx, at) else { return false };
        // The left half shrinks on the engine before the right half lands,
        // so no block ever hears the two over the same stretch.
        self.sync_clip_to_audio(track_idx, clip_idx);
        let right_idx = self.place_clip(track_idx, right);
        self.nav.commit_undo(before, "cut clip");

        self.point_at(track_idx, TrackElement::Clip(right_idx));
        self.nav.element_locked = held;
        let place = phosphor_app::state::position_words(&self.nav.tempo, at);
        let clips = &self.nav.tracks[track_idx].clips;
        let (number, other) = (clips[right_idx - 1].number, clips[right_idx].number);
        self.flash(if looped {
            format!("clip {number} unrolled and cut at {place} \u{b7} right half is clip {other}")
        } else {
            format!("clip {number} cut at {place} \u{b7} right half is clip {other} \u{b7} u undoes")
        });
        true
    }

    /// `S`: the clip cut at the playhead, to the nearest sixteenth — the
    /// playhead is a place the player chose, and a sixteenth only tidies
    /// where a pause left it. While the song plays too: a note ringing
    /// across a cut the playhead has passed is ended by the engine, which
    /// ends any note an edit takes the off away from.
    pub(crate) fn split_at_playhead(&mut self, clip_idx: usize) {
        let track_idx = self.nav.track_cursor;
        let Some(number) = self.nav.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)).map(|c| c.number) else {
            return;
        };
        let playhead = self.engine.transport.position_ticks();
        if self.nav.clip_at(track_idx, playhead) != Some(clip_idx) {
            self.flash(format!("the playhead isn't in clip {number} \u{b7} park it inside, then S"));
            return;
        }
        let at = snap(LoopStep::Sixteenth, &self.nav.tempo, playhead);
        self.cut_clip(track_idx, clip_idx, at);
    }

    /// `t`, or a click on the ✂: razor mode on or off. Its line starts at
    /// the playhead when that is in the selected clip, else in the middle
    /// of the clip, else at the playhead brought onto the lanes' page.
    pub(crate) fn toggle_razor(&mut self) {
        if self.nav.razor.on {
            return self.leave_razor();
        }
        self.nav.element_locked = false;
        let playhead = self.engine.transport.position_ticks();
        let view = self.nav.timeline.window(&self.nav.tempo);
        let track = self.nav.track_cursor;
        let selected = match self.nav.track_element {
            TrackElement::Clip(i) if self.nav.track_selected => Some(i),
            _ => None,
        };
        let middle = selected.and_then(|i| self.nav.tracks.get(track)?.clips.get(i)).map(|c| c.start_tick + c.length_ticks / 2);
        let at = match middle {
            Some(_) if self.nav.clip_at(track, playhead) == selected => playhead,
            Some(middle) => middle,
            None => playhead.clamp(view.first_tick(), view.end_tick() - 1),
        };
        let step = self.razor_grid();
        self.nav.razor = crate::state::razor::Razor { on: true, tick: snap(step, &self.nav.tempo, at), hover: None };
        self.flash("razor on \u{b7} click or enter cuts \u{b7} esc done");
    }

    /// Out of razor mode, everything cut staying cut.
    pub(crate) fn leave_razor(&mut self) {
        self.nav.razor = crate::state::razor::Razor::default();
    }

    /// A key while razor mode is on. The line's keys, the lanes' zoom and
    /// scroll, and the ways out; every other letter does nothing, so an `m`
    /// or a `d` never lands on a track the player is not looking at.
    pub(crate) fn handle_razor_key(&mut self, key: crossterm::event::KeyEvent) {
        let key = capital(key, Arrows::Across);
        let map = std::sync::Arc::clone(&self.nav.tempo);
        let at = self.nav.razor.tick;
        // A grid step — or, snap off, a column, as a clip's keys move then.
        let step = self.razor_grid();
        let (back, on) = if self.nav.clip_snap {
            (step.before(&map, at), step.after(&map, at))
        } else {
            (self.key_place(at, -1), self.key_place(at, 1))
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('t') => self.leave_razor(),
            KeyCode::Char('h') | KeyCode::Left => self.move_razor(back),
            KeyCode::Char('l') | KeyCode::Right => self.move_razor(on),
            KeyCode::Char('H') => self.move_razor(LoopStep::Bar.before(&map, at)),
            KeyCode::Char('L') => self.move_razor(LoopStep::Bar.after(&map, at)),
            KeyCode::Char('j') | KeyCode::Down => self.razor_track(true),
            KeyCode::Char('k') | KeyCode::Up => self.razor_track(false),
            KeyCode::Enter => self.razor_cut_at(self.nav.track_cursor, at),
            // The line kept in sight however the zoom turns the page.
            KeyCode::Char('z' | 'Z') => {
                self.zoom_lanes(key.code == KeyCode::Char('z'));
                self.move_razor(at);
            }
            KeyCode::Char('[') => self.nav.timeline.scroll_halves(-1),
            KeyCode::Char(']') => self.nav.timeline.scroll_halves(1),
            _ => {}
        }
    }

    /// The line to `tick`, never before the song, the lanes turning to
    /// keep it in sight.
    fn move_razor(&mut self, tick: i64) {
        let tick = tick.max(0);
        self.nav.razor.tick = tick;
        self.nav.timeline.reveal(tick, tick + 1, &self.nav.tempo);
    }

    /// j/k: the line to the next track down or up, at the same time — so
    /// the same bar cut on the bass and the drums is `j` and `Enter`.
    fn razor_track(&mut self, down: bool) {
        let here = self.nav.track_cursor;
        let next = if down { self.nav.next_shown(here) } else { self.nav.prev_shown(here) };
        if let Some(next) = next {
            self.nav.track_cursor = next;
            self.nav.track_element = TrackElement::Label;
            self.nav.keep_cursor_in_view();
        }
    }

    /// Cut whatever clip on `track_idx` the line at `at` stands in, the
    /// line and the cursor going there — `Enter`'s cut and a click's.
    fn razor_cut_at(&mut self, track_idx: usize, at: i64) {
        self.nav.razor.tick = at;
        if self.nav.track_cursor != track_idx {
            self.point_at(track_idx, TrackElement::Label);
        }
        match self.nav.clip_at(track_idx, at) {
            Some(clip_idx) => {
                self.cut_clip(track_idx, clip_idx, at);
            }
            None => {
                let name = self.nav.tracks.get(track_idx).map_or("", |t| t.name.as_str());
                let words = phosphor_app::state::clip_link::fit_name(name, |n| format!("no clip under the cut on {n}"));
                self.flash(words);
            }
        }
    }

    /// A press while razor mode is on, before anything else hears it: a
    /// clip on the lanes is cut where its snapped line is, an empty stretch
    /// of lane does nothing, and a press anywhere else leaves the mode as
    /// `Esc` does and goes on to do its job — but for the ✂ itself, whose
    /// click turns the mode off, and whatever reaches through every mode.
    /// Answers whether the press was used up here.
    pub(super) fn razor_press(&mut self, target: Target, event: &MouseEvent) -> bool {
        // The menu, undo and redo buttons are their keys, which razor mode
        // lets through.
        let passes = Self::reaches_through(target) || matches!(target, Target::Razor | Target::Press(..));
        if !self.nav.razor.on || passes {
            return false;
        }
        let lane = self.lane_view().is_some_and(|(ruler, _)| (ruler.x..ruler.right()).contains(&event.column));
        match target {
            Target::Track(..) | Target::ClipEdge(..) | Target::FadeHandle(..) | Target::ClipGain(..) if lane => {
                if let Some((track, at)) = self.razor_aim(target, event.column) {
                    self.razor_cut_at(track, at);
                }
                true
            }
            _ => {
                self.leave_razor();
                false
            }
        }
    }

    /// Before each frame: where a click would cut, under the pointer.
    pub(crate) fn refresh_razor_hover(&mut self) {
        let aim = |(x, y): (u16, u16)| self.razor_aim(self.mouse.hits.at(x, y)?.1, x);
        self.nav.razor.hover = self.mouse.at.filter(|_| self.nav.razor.on).and_then(aim);
    }

    /// Where a razor line under column `x` of `target` stands: its track
    /// and its snapped tick, over a clip; `None` anywhere else.
    fn razor_aim(&self, target: Target, x: u16) -> Option<(usize, i64)> {
        let track = match target {
            Target::Track(track, TrackElement::Clip(_))
            | Target::ClipEdge(track, ..)
            | Target::FadeHandle(track, ..)
            | Target::ClipGain(track, _) => track,
            _ => return None,
        };
        let tick = self.lane_tick(x)?;
        Some((track, self.razor_line(tick)))
    }

    /// Where a razor line aimed at `tick` stands: on the razor's grid —
    /// where a click there cuts, and the right-click menu's split here —
    /// or, snap off, on `tick` itself, the column's first tick.
    pub(crate) fn razor_line(&self, tick: i64) -> i64 {
        if !self.nav.clip_snap {
            return tick;
        }
        snap(self.razor_grid(), &self.nav.tempo, tick)
    }

    /// The grid the razor walks and snaps to: the finest still a cell wide
    /// on the lanes as last drawn — a sixteenth before they ever were.
    fn razor_grid(&self) -> LoopStep {
        self.lane_grid().unwrap_or(LoopStep::Sixteenth)
    }

    /// The grid the razor's line and a moved clip both step on: the one
    /// chosen for the lanes (`` ` ``, the menu's grid) or, on auto, the
    /// finest still a column wide on the lanes as last drawn. `None` on
    /// auto before the lanes are drawn.
    pub(crate) fn lane_grid(&self) -> Option<LoopStep> {
        if let Some(chosen) = self.nav.lane_grid {
            return Some(chosen);
        }
        let (ruler, view) = self.lane_view()?;
        Some(razor_step(&view, usize::from(ruler.width), &self.nav.tempo))
    }

    /// After every input: razor mode belongs to the lanes, and ends when
    /// the keys go to another pane.
    pub(crate) fn reconcile_razor(&mut self) {
        if self.nav.razor.on && self.nav.focused_pane != Pane::Tracks {
            self.leave_razor();
        }
    }
}
