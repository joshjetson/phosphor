//! App methods: the take lanes — a comp put together from its takes.
//!
//! `e` on a held audio clip with more than one take opens a row for each
//! take under its track, newest on top (`-- TAKES --`); the track's own
//! row is the comp, playing the stretch of each take chosen for it. The
//! keys: `j`/`k` from take to take, `h`/`l` along them a grid step (`H`/`L`
//! a bar), `Enter` to start a swipe and `Enter` again to make the take under
//! the cursor play over what it covers (`-- SWIPE --`, Esc calls it off),
//! `p` the take over the loop brace, `[`/`]` a whole take, `s` to hear a
//! take alone, `c` to print the comp into a take of its own, `d` to delete
//! a take (asking), `Esc` or `e` to shut. A drag across a take's row is a
//! swipe; a click on its name plays it whole. Every edit is one undo step
//! and the comp itself is `phosphor_app::state::comp`'s.

use std::sync::Arc;

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use phosphor_app::state::comp::{self, Comp};
use phosphor_app::state::{position_words, Clip, LoopStep, TrackElement};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::Target;

impl App {
    /// `e` on a held audio clip: its take lanes, or shut them.
    pub(crate) fn toggle_take_lanes(&mut self, clip_idx: usize) {
        if self.nav.take_lanes.is_open() {
            return self.close_take_lanes();
        }
        let track_idx = self.nav.track_cursor;
        let Some(clip) = self.nav.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)) else { return };
        if clip.audio.is_none() {
            return self.flash("takes are for audio clips \u{b7} e on a recording");
        }
        if phosphor_app::state::LinkCensus::of(&self.nav.tracks).live(clip).is_some() {
            return self.flash(format!("clip {} is linked \u{b7} Enter, c makes it its own, then e", clip.number));
        }
        if !self.nav.open_take_lanes(clip_idx) {
            return self.flash("one take on this clip \u{b7} record over it again for another");
        }
        self.leave_fades();
        self.nav.element_locked = false;
        self.nav.keep_cursor_in_view();
        let count = self.nav.take_rows(track_idx);
        self.flash(format!("{count} takes \u{b7} j/k take \u{b7} enter swipes \u{b7} p brace \u{b7} esc"));
    }

    /// The take lanes shut, a take heard alone let go first.
    pub(crate) fn close_take_lanes(&mut self) {
        self.stop_hearing();
        self.nav.close_take_lanes();
        self.nav.keep_cursor_in_view();
    }

    /// A key while the take lanes are open. Their keys, the lanes' zoom,
    /// and the ways out; every other letter does nothing, so a key meant
    /// for a clip never lands on one the player is not looking at.
    pub(crate) fn handle_take_key(&mut self, key: crossterm::event::KeyEvent) {
        let key = capital(key, Arrows::Across);
        let track_idx = self.nav.track_cursor;
        let Some(comp) = self.nav.take_comp(track_idx) else { return self.close_take_lanes() };
        let map = Arc::clone(&self.nav.tempo);
        let at = self.nav.take_lanes.cursor;
        let (back, on) = (self.key_place(at, -1), self.key_place(at, 1));
        let count = self.nav.take_rows(track_idx);
        let row = self.nav.take_lanes.row;
        match key.code {
            KeyCode::Esc if self.nav.take_lanes.swipe.is_some() => {
                self.nav.take_lanes.swipe = None;
                self.flash("swipe called off \u{b7} nothing changed");
            }
            KeyCode::Esc | KeyCode::Char('e') => self.close_take_lanes(),
            KeyCode::Char('h') | KeyCode::Left => self.move_take_cursor(back),
            KeyCode::Char('l') | KeyCode::Right => self.move_take_cursor(on),
            KeyCode::Char('H') => self.move_take_cursor(LoopStep::Bar.before(&map, at)),
            KeyCode::Char('L') => self.move_take_cursor(LoopStep::Bar.after(&map, at)),
            // The newest take is on top: down is older.
            KeyCode::Char('j') | KeyCode::Down => self.take_row(row.saturating_sub(1)),
            KeyCode::Char('k') | KeyCode::Up => self.take_row((row + 1).min(count.saturating_sub(1))),
            KeyCode::Enter => match self.nav.take_lanes.swipe {
                None => {
                    self.nav.take_lanes.swipe = Some(at);
                    self.flash(format!("swipe from {} \u{b7} h/l stretch \u{b7} enter take {} \u{b7} esc", position_words(&map, at), row + 1));
                }
                Some(_) => {
                    let (from, to) = self.nav.take_lanes.swiped().unwrap_or((at, at));
                    // A tap is a step: the grid step the cursor stands on.
                    let to = if to > from { to } else { on };
                    self.nav.take_lanes.swipe = None;
                    self.swipe_take(from, to, row);
                }
            },
            KeyCode::Char('p') => {
                let (from, to) = (self.nav.loop_editor.start_ticks(), self.nav.loop_editor.end_ticks());
                if to <= comp.start(&self.nav.tracks[track_idx].clips) || from >= comp.end(&self.nav.tracks[track_idx].clips) {
                    return self.flash("the brace is off this comp \u{b7} spc l moves it");
                }
                self.swipe_take(from, to, row);
            }
            KeyCode::Char('w') => self.whole_take(row),
            KeyCode::Char('[') => self.whole_take(row.saturating_sub(1)),
            KeyCode::Char(']') => self.whole_take((row + 1).min(count.saturating_sub(1))),
            KeyCode::Char('s') => self.toggle_hearing(row),
            KeyCode::Char('c') => self.print_comp(),
            KeyCode::Char('d') => self.ask_delete_take(),
            KeyCode::Char('z' | 'Z') => {
                self.zoom_lanes(key.code == KeyCode::Char('z'));
                self.move_take_cursor(at);
            }
            _ => {}
        }
    }

    /// The cursor to `tick`, kept on the comp and in sight.
    fn move_take_cursor(&mut self, tick: i64) {
        let Some(comp) = self.nav.take_comp(self.nav.track_cursor) else { return };
        let clips = &self.nav.tracks[self.nav.track_cursor].clips;
        let tick = tick.clamp(comp.start(clips), comp.end(clips));
        self.nav.take_lanes.cursor = tick;
        self.nav.timeline.reveal(tick, tick + 1, &self.nav.tempo);
    }

    /// The cursor onto take `row`'s lane, said.
    fn take_row(&mut self, row: usize) {
        self.nav.take_lanes.row = row;
        self.nav.keep_cursor_in_view();
        let track_idx = self.nav.track_cursor;
        if let Some(words) = self.take_words(track_idx, row) {
            self.flash(words);
        }
    }

    /// What take `row` of track `track_idx`'s comp plays, in words.
    fn take_words(&self, track_idx: usize, row: usize) -> Option<String> {
        let comp = self.nav.take_comp(track_idx)?;
        let clips = &self.nav.tracks[track_idx].clips;
        let plays = comp.stretches(clips).iter().filter(|s| s.take == row).count();
        let all = comp.stretches(clips).iter().all(|s| s.take == row);
        Some(match (all, plays) {
            (true, _) => format!("take {} \u{b7} plays the whole comp", row + 1),
            (_, 0) => format!("take {} \u{b7} not playing \u{b7} enter swipes it in", row + 1),
            (_, 1) => format!("take {} \u{b7} plays one stretch", row + 1),
            (_, n) => format!("take {} \u{b7} plays {n} stretches", row + 1),
        })
    }

    /// Change the comp clip `clip_idx` of track `track_idx` is a piece of
    /// as one undo step called `label`, and tell the engine. `edit` answers
    /// the comp as it leaves it, or `None` for no change. The cursor's
    /// clip stays the piece where it was; a take heard alone is let go.
    /// Answers the comp afterwards.
    pub(crate) fn edit_comp(
        &mut self,
        track_idx: usize,
        clip_idx: usize,
        label: &'static str,
        edit: impl FnOnce(&mut Vec<Clip>, Comp, &phosphor_core::tempo_map::TempoMap) -> Option<Comp>,
    ) -> Option<Comp> {
        if self.ask_unfreeze_to_edit(track_idx) {
            return None;
        }
        let map = Arc::clone(&self.nav.tempo);
        let track = self.nav.tracks.get(track_idx)?;
        let comp = Comp::of(&track.clips, clip_idx, &map)?;
        let here = track.clips.get(clip_idx).map(|c| c.start_tick);
        self.stop_hearing();
        let spans = self.clip_spans(track_idx);
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx });
        let after = edit(&mut self.nav.tracks[track_idx].clips, comp, &map)?;
        self.nav.commit_undo(before, label);
        self.tell_clips(track_idx, &spans);
        // The cursor's clip was a piece the edit may have cut or joined:
        // the piece at its old first tick now.
        if self.nav.track_cursor == track_idx {
            if let (TrackElement::Clip(_), Some(tick)) = (self.nav.track_element, here) {
                if let Some(i) = self.nav.clip_at(track_idx, tick) {
                    self.nav.track_element = TrackElement::Clip(i);
                }
            }
        }
        self.nav.clamp_clip_selection(track_idx);
        Some(after)
    }

    /// A piece of the open comp, to find it by.
    fn comp_piece(&self) -> Option<usize> {
        self.nav.take_piece(self.nav.track_cursor)
    }

    /// Take `take` plays over `from..to` of the open comp: the swipe.
    pub(crate) fn swipe_take(&mut self, from: i64, to: i64, take: usize) {
        let track_idx = self.nav.track_cursor;
        let Some(piece) = self.comp_piece() else { return };
        let map = Arc::clone(&self.nav.tempo);
        let done = self.edit_comp(track_idx, piece, "swipe take", |clips, comp, map| comp::swipe(clips, comp, from, to, take, map));
        match done {
            Some(comp) => {
                let clips = &self.nav.tracks[track_idx].clips;
                let (from, to) = (from.max(comp.start(clips)), to.min(comp.end(clips)));
                self.flash(format!(
                    "take {} plays {}\u{2013}{} \u{b7} u undoes",
                    take + 1,
                    position_words(&map, from),
                    position_words(&map, to)
                ));
            }
            None => self.flash("nothing to swipe there \u{b7} the comp is elsewhere"),
        }
    }

    /// Take `take` plays the whole comp, the cursor on its row.
    fn whole_take(&mut self, take: usize) {
        let track_idx = self.nav.track_cursor;
        let Some(comp) = self.nav.take_comp(track_idx) else { return };
        let clips = &self.nav.tracks[track_idx].clips;
        let (from, to) = (comp.start(clips), comp.end(clips));
        let already = comp.stretches(clips).iter().all(|s| s.take == take);
        self.nav.take_lanes.row = take;
        self.nav.keep_cursor_in_view();
        if already {
            return self.flash(format!("take {} already plays the whole comp", take + 1));
        }
        self.swipe_take(from, to, take);
    }

    /// `s`: take `take` heard alone over the whole comp, or the comp again.
    /// Only the engine hears it: the comp, the song and the undo stack are
    /// as they were. A comp edit, `s` again, or shutting the lanes ends it.
    fn toggle_hearing(&mut self, take: usize) {
        if self.nav.take_lanes.hear == Some(take) {
            self.stop_hearing();
            return self.flash("hearing the comp again");
        }
        let track_idx = self.nav.track_cursor;
        let Some(comp) = self.nav.take_comp(track_idx) else { return };
        let mut clips = self.nav.tracks[track_idx].clips.clone();
        let (head, tail) = (comp.head, comp.tail);
        for (i, clip) in clips.iter_mut().enumerate().take(tail + 1).skip(head) {
            if let Some(a) = clip.audio.as_mut() {
                a.active = take;
                // One take end to end plays on across every seam: only the
                // comp's own ends keep their fades.
                a.fades.cross = false;
                if i != head {
                    a.fades.fade_in = phosphor_core::fade::Fade::default();
                }
                if i != tail {
                    a.fades.fade_out = phosphor_core::fade::Fade::default();
                }
            }
        }
        let held = clips.len();
        self.resync_clips_as(track_idx, held, &clips);
        self.nav.take_lanes.hear = Some(take);
        self.nav.take_lanes.heard_at = self.nav.undo_stack.newest_id();
        self.flash(format!("hearing take {} alone \u{b7} s again for the comp", take + 1));
    }

    /// The take heard alone let go: the engine plays the comp again.
    pub(crate) fn stop_hearing(&mut self) {
        if self.nav.take_lanes.hear.take().is_none() {
            return;
        }
        let Some(track_idx) = self.nav.tracks.iter().position(|t| t.mixer_id.is_some() && t.mixer_id == self.nav.take_lanes.track) else {
            return;
        };
        let held = self.nav.tracks[track_idx].clips.len();
        self.resync_track_clips_to_audio(track_idx, held);
    }

    /// `c`: the comp printed into a take of its own, on top of the stack,
    /// the old takes kept under it — written whole where recordings go
    /// before the comp changes, so a print that cannot be written changes
    /// nothing.
    fn print_comp(&mut self) {
        let track_idx = self.nav.track_cursor;
        let (Some(comp), Some(piece)) = (self.nav.take_comp(track_idx), self.comp_piece()) else { return };
        let printed = match phosphor_app::comp_print::render(&self.nav.tracks[track_idx].clips, comp, &self.nav.tempo) {
            Ok(printed) => printed,
            Err(why) => return self.flash(why),
        };
        let target = match phosphor_app::comp_print::write(&printed, &self.recordings_folder()) {
            Ok(target) => target,
            Err(why) => return self.flash(why),
        };
        let path = phosphor_app::sampler::sidecar::stored_path(self.session_path.as_deref(), &target);
        let take = phosphor_app::state::AudioTake { path, pcm: Some(Arc::clone(&printed.pcm)), skip: 0 };
        let done = self.edit_comp(track_idx, piece, "print comp", |clips, comp, map| {
            let at = phosphor_app::comp_print::land(clips, comp, take, &printed, map);
            Some(Comp { head: at, tail: at })
        });
        if done.is_some() {
            let count = self.nav.take_rows(track_idx);
            self.nav.take_lanes.row = count.saturating_sub(1);
            self.flash(format!("comp printed as take {count} \u{b7} the old takes are kept \u{b7} u undoes"));
        }
    }

    /// `d`: ask before a take goes, saying where the comp plays it.
    fn ask_delete_take(&mut self) {
        let track_idx = self.nav.track_cursor;
        let Some(comp) = self.nav.take_comp(track_idx) else { return };
        let row = self.nav.take_lanes.row;
        let plays = comp.stretches(&self.nav.tracks[track_idx].clips).iter().filter(|s| s.take == row).count();
        let words = match plays {
            0 => format!("Delete take {}?  y/n", row + 1),
            1 => format!("Take {} plays in 1 place \u{b7} delete it?  y/n", row + 1),
            n => format!("Take {} plays in {n} places \u{b7} delete it?  y/n", row + 1),
        };
        self.nav.confirm_modal.show(crate::state::ConfirmKind::DeleteTake, &words);
    }

    /// The take the question asked about goes: its stretches play the
    /// newest take left.
    pub(crate) fn delete_take_asked(&mut self) {
        let track_idx = self.nav.track_cursor;
        let Some(piece) = self.comp_piece() else { return };
        let row = self.nav.take_lanes.row;
        let done = self.edit_comp(track_idx, piece, "delete take", |clips, comp, map| comp::delete_take(clips, comp, row, map));
        if done.is_none() {
            return;
        }
        let count = self.nav.take_rows(track_idx);
        self.nav.take_lanes.row = row.min(count.saturating_sub(1));
        if count == 0 {
            self.close_take_lanes();
            return self.flash(format!("take {} deleted \u{b7} one take left \u{b7} u undoes", row + 1));
        }
        self.nav.keep_cursor_in_view();
        self.flash(format!("take {} deleted \u{b7} u undoes", row + 1));
    }

    /// After every key and click: the lanes belong to their comp on the
    /// tracks pane, and shut when either has gone — an undo that took the
    /// takes away, the cursor moved to another track, the keys to another
    /// pane. The cursor's row is kept to the takes there are.
    pub(crate) fn reconcile_takes(&mut self) {
        if !self.nav.take_lanes.is_open() {
            return;
        }
        let here = self.nav.tracks.get(self.nav.track_cursor).and_then(|t| t.mixer_id);
        let gone = self.nav.focused_pane != Pane::Tracks
            || here != self.nav.take_lanes.track
            || self.nav.take_comp(self.nav.track_cursor).is_none();
        if gone {
            self.close_take_lanes();
            return;
        }
        // The song changed under a take heard alone: the comp it was heard
        // in place of is not the comp any more.
        if self.nav.take_lanes.hear.is_some() && self.nav.undo_stack.newest_id() != self.nav.take_lanes.heard_at {
            self.stop_hearing();
        }
        let count = self.nav.take_rows(self.nav.track_cursor);
        self.nav.take_lanes.row = self.nav.take_lanes.row.min(count.saturating_sub(1));
    }

    /// A press on a take's lane: the cursor there, and a swipe begun that a
    /// drag stretches and the button let go applies. A press let go where
    /// it landed only moves the cursor.
    pub(super) fn press_take(&mut self, target: Target, event: &MouseEvent, track: usize, take: usize) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) || !self.reach(Pane::Tracks) {
            return;
        }
        if self.nav.track_cursor != track {
            return;
        }
        let Some(tick) = self.lane_tick(event.column) else { return };
        let at = self.razor_line(tick);
        self.nav.take_lanes.row = take;
        self.move_take_cursor(at);
        let at = self.nav.take_lanes.cursor;
        self.nav.take_lanes.swipe = Some(at);
        self.take_hold(target, event, (at, 0));
    }

    /// The pointer moved with a take's lane held: the swipe reaches it.
    pub(super) fn drag_take(&mut self, grab: &mut Grab) {
        let Some(tick) = self.lane_tick(grab.at.0) else { return };
        let to = self.razor_line(tick);
        self.move_take_cursor(to);
        self.nav.take_lanes.swipe = Some(grab.origin.0);
    }

    /// The button up on a take's lane: a drag's swipe applied — the take
    /// plays where it was dragged across — and a click's let go.
    pub(super) fn put_down_take(&mut self, grab: &Grab, keep: bool) {
        let swiped = self.nav.take_lanes.swiped();
        self.nav.take_lanes.swipe = None;
        let Target::TakeLane(_, take) = grab.target else { return };
        match swiped {
            Some((from, to)) if keep && grab.travelled && to > from => self.swipe_take(from, to, take),
            _ => {
                if let Some(words) = self.take_words(self.nav.track_cursor, take) {
                    self.flash(words);
                }
            }
        }
    }

    /// A click on a take's name: that take plays the whole comp.
    pub(super) fn click_take_head(&mut self, track: usize, take: usize) {
        if !self.reach(Pane::Tracks) || self.nav.track_cursor != track {
            return;
        }
        self.whole_take(take);
    }
}
