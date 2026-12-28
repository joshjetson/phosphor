//! App methods: piano roll.

use super::*;
use phosphor_app::state::note_in_selection;

impl App {

    /// Draw a new note at the given column and pitch.
    /// Creates a clip if none exists on the track.
    pub(crate) fn draw_note(&mut self, col: usize, note_num: u8) {
        let pr = &self.nav.clip_view.piano_roll;
        let col_count = pr.column_count;
        let total_beats = pr.total_beats;
        let snap = pr.snap_enabled;
        let grid = pr.grid;
        let velocity = pr.default_velocity;
        let _ = total_beats;

        // Checkpointed before the implicit clip below, so that undoing the
        // first note drawn on an empty track takes the clip it conjured with
        // it rather than leaving an empty box on the timeline.
        let undo_before = self.checkpoint_viewed_track().unwrap_or_else(|| {
            self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx: self.nav.track_cursor })
        });

        // If there's no clip yet, create one on both TUI and audio thread
        if self.nav.active_clip().is_none() {
            if self.refuse_clipless(self.nav.track_cursor) {
                return;
            }
            let start_tick = self.nav.loop_editor.start_ticks();
            let loop_len = self.nav.loop_editor.end_ticks() - start_tick;
            let length_ticks = if loop_len > 0 {
                loop_len
            } else {
                // Four of the song's bars from where it starts.
                let map = &self.nav.tempo;
                map.bar_start(map.bar_at(start_tick) + 4) - start_tick
            };
            self.make_clip(self.nav.track_cursor, start_tick, length_ticks);
        }

        let mut label = "draw note";
        if let Some(clip) = self.nav.active_clip_mut() {
            let len = clip.content_ticks().max(1);
            let ppq = Transport::PPQ;
            let col_w_ticks = (len / col_count.max(1) as i64).max(1);
            let duration_ticks = grid.step_ticks(ppq);
            // Clamp the start to keep the note inside the clip. Without the
            // clamp, drawing at the last column with snap on can push the
            // start to the clip's end, which renders invisibly while still
            // playing. Invariant: start + duration <= length.
            let raw_start = col as i64 * col_w_ticks;
            let raw_start = if snap { grid.snap_ticks(raw_start, ppq) } else { raw_start };
            let start_tick = raw_start.clamp(0, (len - duration_ticks).max(0));

            // Toggle: if a note exists at this position, delete it
            let existing = clip.notes.iter().position(|n| {
                n.note == note_num
                    && (n.start_tick - start_tick).abs() < col_w_ticks / 2
            });

            if let Some(idx) = existing {
                clip.notes.remove(idx);
                label = "remove note";
                crate::debug_log::system(&format!("removed note {} at col {}", note_num, col));
            } else {
                clip.notes.push(phosphor_core::clip::NoteSnapshot::new(note_num, velocity, start_tick, duration_ticks));
                crate::debug_log::system(&format!("drew note {} at col {}", note_num, col));
            }
        }
        self.commit_viewed_track(Some(undo_before), label);
    }

    // ── Vertical navigation: snap between note-bearing pitches ──

    /// Move the cursor to the nearest pitch above it that has a note, so
    /// editing a note never means scrolling to find it. Lands on the row,
    /// not the note — h/l and n then work it. A no-op, said out loud, when
    /// there is no note higher up.
    pub(crate) fn snap_note_up(&mut self) {
        self.snap_note(true);
    }

    pub(crate) fn snap_note_down(&mut self) {
        self.snap_note(false);
    }

    fn snap_note(&mut self, up: bool) {
        let cursor = self.nav.clip_view.piano_roll.cursor_note;
        let Some(clip) = self.nav.active_clip() else { return };
        let target = if up {
            clip.notes.iter().map(|n| n.note).filter(|&p| p > cursor).min()
        } else {
            clip.notes.iter().map(|n| n.note).filter(|&p| p < cursor).max()
        };
        match target {
            Some(note) => self.nav.clip_view.piano_roll.cursor_to_note(note),
            None => self.flash(if up { "no note higher" } else { "no note lower" }),
        }
    }

    /// Put the column cursor where the playhead is — the column the music
    /// is on right now, which is where the note that just sounded wrong
    /// lives — and the pitch cursor on a note in that column when one
    /// exists. Falls back to the clip's start when the playhead is outside
    /// the clip.
    pub(crate) fn jump_to_playhead(&mut self) {
        let Some(clip) = self.nav.active_clip() else { return };
        if clip.content_ticks() <= 0 {
            return;
        }
        let col_count = self.nav.clip_view.piano_roll.column_count.max(1);
        let col = clip
            .content_position(self.engine.transport.position_ticks())
            .map_or(0, |pos| Self::column_of_tick(pos, col_count, clip.content_ticks()) as usize);
        // A note sounding in this column, nearest the cursor pitch, if any.
        let col_lo = (col as i64 * clip.content_ticks()) / col_count as i64;
        let col_hi = ((col + 1) as i64 * clip.content_ticks()) / col_count as i64;
        let cursor_pitch = self.nav.clip_view.piano_roll.cursor_note;
        let target = clip
            .notes
            .iter()
            .filter(|n| n.start_tick < col_hi && n.end_tick() > col_lo)
            .min_by_key(|n| (n.note as i16 - cursor_pitch as i16).abs())
            .map(|n| n.note);

        let pr = &mut self.nav.clip_view.piano_roll;
        pr.column = col.min(col_count - 1);
        pr.ensure_column_visible();
        // Where the music is, so the window follows it again.
        pr.follow_paused = false;
        if let Some(note) = target {
            pr.cursor_to_note(note);
            self.flash("at the playhead");
        } else {
            self.flash("at the playhead \u{00b7} no note here");
        }
    }

    /// Wipe the viewed clip's recorded controllers, and every note's key
    /// pressure with them — the one eraser for a flubbed wheel sweep or a
    /// heavy hand. Undoable like any clip edit, and honest about what it
    /// found.
    pub(crate) fn clear_clip_controls(&mut self) {
        let undo_before = self.checkpoint_viewed_track();
        let count = match self.nav.active_clip_mut() {
            Some(clip) => {
                let mut count = clip.controls.len();
                clip.controls.clear();
                for note in clip.notes.iter_mut().chain(clip.hidden_notes.iter_mut()) {
                    count += note.pressure.points().len();
                    note.pressure = phosphor_core::note_pressure::NotePressure::NONE;
                }
                count
            }
            None => 0,
        };
        if count == 0 {
            self.flash("no controller data in this clip");
            return;
        }
        self.commit_viewed_track(undo_before, "clear controllers");
        self.send_clip_update();
        self.flash(format!(
            "cleared {count} controller event{} (u to undo)",
            if count == 1 { "" } else { "s" }
        ));
    }

    pub(crate) fn send_clip_update(&mut self) {
        use crate::debug_log as dbg;
        // The rack's ghost render reads the clip; it is stale now.
        self.nav.ghost_dirty = true;
        // Every linked copy plays the edit too — the edits that take no
        // undo step reach them here.
        for (t, c) in self.spread_viewed_clip() {
            self.sync_clip_to_audio(t, c);
        }
        if let Some((track_idx, clip_idx)) = self.nav.clip_view_target {
            if let Some(track) = self.nav.tracks.get(track_idx) {
                if let (Some(mixer_id), Some(clip)) = (track.mixer_id, track.clips.get(clip_idx)) {
                    let events = clip.events_for_audio();
                    dbg::system(&format!(
                        "send_clip_update: track={} clip={} mixer={} notes={} events={}",
                        track_idx, clip_idx, mixer_id, clip.notes.len(), events.len()
                    ));
                    let _ = self.engine.shared.mixer_command_tx.send(
                        MixerCommand::UpdateClip {
                            track_id: mixer_id,
                            clip_index: clip_idx,
                            events,
                        }
                    );
                } else {
                    dbg::system(&format!(
                        "send_clip_update: track={} clip={} — no mixer_id or clip not found",
                        track_idx, clip_idx
                    ));
                }
            } else {
                dbg::system(&format!("send_clip_update: track {} not found", track_idx));
            }
        } else {
            dbg::system("send_clip_update: no clip_view_target");
        }
    }


    /// Adjust a single note's edge. `right_edge` = true adjusts duration, false adjusts start.
    pub(crate) fn adjust_note_edge(&mut self, col: usize, note_num: u8, delta_ticks: i64, right_edge: bool) {
        let col_count = self.nav.clip_view.piano_roll.column_count;
        if let Some(clip) = self.nav.active_clip_mut() {
            let (col_start, col_end) = Self::column_tick_range(col, col_count, clip.content_ticks());
            let len = clip.content_ticks();
            for note in &mut clip.notes {
                if note.note == note_num && note.start_tick >= col_start && note.start_tick < col_end {
                    Self::apply_edge_delta(note, delta_ticks, right_edge, len);
                    return;
                }
            }
        }
    }

    /// Get indices of notes that fall within a column's time range.
    pub(crate) fn note_indices_in_column(&self, col: usize) -> Vec<usize> {
        let col_count = self.nav.clip_view.piano_roll.column_count;
        self.nav.active_clip().map_or_else(Vec::new, |clip| clip.notes_starting_in(col, col_count))
    }

    /// Adjust notes by their stored indices (captured when column was selected).
    pub(crate) fn adjust_column_edges(&mut self, delta_ticks: i64, right_edge: bool) {
        let indices = self.nav.clip_view.piano_roll.selected_note_indices.clone();
        let count = indices.len();
        if let Some(clip) = self.nav.active_clip_mut() {
            let len = clip.content_ticks();
            for &idx in &indices {
                if let Some(note) = clip.notes.get_mut(idx) {
                    Self::apply_edge_delta(note, delta_ticks, right_edge, len);
                }
            }
        }
        crate::debug_log::system(&format!("adjust {} notes", count));
    }

    /// The tick range [start, end) a column covers in a clip.
    pub(crate) fn column_tick_range(col: usize, col_count: usize, length_ticks: i64) -> (i64, i64) {
        let cc = col_count.max(1) as i64;
        ((col as i64 * length_ticks) / cc, ((col + 1) as i64 * length_ticks) / cc)
    }

    /// The column a tick of a clip falls in: the other way round from
    /// [`Self::column_tick_range`].
    pub(crate) fn column_of_tick(tick: i64, col_count: usize, length_ticks: i64) -> i64 {
        tick * col_count.max(1) as i64 / length_ticks.max(1)
    }

    /// The column a note's middle is in — the column a highlight holds it
    /// by (see `note_in_selection`).
    fn middle_column(note: &phosphor_core::clip::NoteSnapshot, col_count: usize, length_ticks: i64) -> i64 {
        Self::column_of_tick(note.start_tick + note.duration_ticks / 2, col_count, length_ticks)
    }

    /// Apply a delta to a note's left or right edge. The floor is a 64th
    /// note — the same minimum the recorder keeps — so an edge drag can
    /// shorten a note to a tick of colour but never to nothing.
    pub(crate) fn apply_edge_delta(
        note: &mut phosphor_core::clip::NoteSnapshot,
        delta_ticks: i64,
        right_edge: bool,
        length_ticks: i64,
    ) {
        let min = Transport::PPQ / 16;
        if right_edge {
            let room = (length_ticks - note.start_tick).max(min);
            note.duration_ticks = (note.duration_ticks + delta_ticks).clamp(min, room);
        } else {
            let end = note.end_tick();
            note.trim_front((note.start_tick + delta_ticks).clamp(0, (end - min).max(0)));
        }
    }

    /// If a synth param was just adjusted, send the update to the audio thread.
    /// When the patch selector (index 0) changes, sends ALL params to sync preset.
    pub(crate) fn send_synth_param_update(&mut self) {
        // Either view of the instrument's panel: the narrow strip on the left
        // and the full one in the `[inst]` tab are the same controls on the
        // same cursor, so a knob turned in either has to reach the audio
        // thread. Guarding on the left one alone is why the tab looked like
        // it worked and sounded like it did not.
        let on_panel = match self.nav.clip_view.focus {
            ClipViewFocus::FxPanel => self.nav.clip_view.fx_panel_tab == FxPanelTab::Synth,
            ClipViewFocus::PianoRoll => self.nav.clip_view.clip_tab == ClipTab::InstConfig,
        };
        if self.nav.focused_pane != Pane::ClipView || !on_panel {
            return;
        }
        self.send_panel_param(self.nav.clip_view.synth_param_cursor);
    }

    /// Send control `idx` of the panel to the audio thread — or the whole
    /// panel, when `idx` is a preset selector. From the keys above, and from
    /// a learned knob on a controller, which moves the panel wherever the
    /// screen happens to be.
    pub(crate) fn send_panel_param(&mut self, idx: usize) {
        // Whose panel this is: the track's, or — while source mode has the
        // slot on loan — the instrument a pad is being recorded from. Either
        // way it is *this* track's slot playing it, so the command goes to
        // this track's mixer id.
        let Some(view) = self.nav.panel() else { return };
        let Some(mixer_id) = self.nav.tracks.get(self.nav.track_cursor).and_then(|t| t.mixer_id)
        else {
            return;
        };
        // A preset selector reloads the whole block, so the whole block goes:
        // half a patch is a sound nobody chose. Which control that is comes
        // from the same door `NavState::adjust_synth_param` reloads through —
        // `phosphor_app::discrete` — because two spellings of the rule is one
        // spelling that eventually disagrees.
        if phosphor_app::discrete::is_preset_selector(view.instrument, idx) {
            for (i, &val) in view.params.iter().enumerate() {
                let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetParameter {
                    track_id: mixer_id,
                    param_index: i,
                    value: val,
                });
            }
        } else if let Some(&val) = view.params.get(idx) {
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetParameter {
                track_id: mixer_id,
                param_index: idx,
                value: val,
            });
        }
        if idx == phosphor_dsp::drum_rack::P_KIT && self.nav.panel_source().is_none() {
            self.send_kit_rows(self.nav.track_cursor);
        }
    }


    // ── Combined column+row selection operations ──

    /// After an edit moved or stretched `chosen`: they are what the
    /// highlight, as it now stands, holds.
    fn carry_chosen(&mut self, chosen: &[usize]) {
        let Some(clip) = self.nav.active_clip() else { return };
        let placed: Vec<_> = chosen.iter().filter_map(|&i| clip.notes.get(i).map(|n| (i, n.note, n.start_tick))).collect();
        self.nav.clip_view.piano_roll.carry(placed);
    }

    /// The notes of the open clip an edit of `col_range` and `row_range`
    /// reaches: when those are the highlight's own, the notes the highlight
    /// holds — the set it has carried, so a note it passed over is never
    /// swept in (see `Carried`) — and otherwise every note inside them:
    /// with neither, every note of the clip.
    fn notes_in(&self, col_range: Option<(usize, usize)>, row_range: Option<(u8, u8)>) -> Vec<usize> {
        let pr = &self.nav.clip_view.piano_roll;
        let Some(clip) = self.nav.active_clip() else { return Vec::new() };
        let some = col_range.is_some() || row_range.is_some();
        if some && (col_range, row_range) == (pr.highlight_range(), pr.row_highlight_range()) {
            return pr.highlighted_notes(clip);
        }
        let len = clip.content_ticks();
        (0..clip.notes.len()).filter(|&i| note_in_selection(&clip.notes[i], len, col_range, row_range, pr.column_count)).collect()
    }

    /// Delete notes matching the selected columns and/or rows.
    pub(crate) fn delete_selected_notes(
        &mut self,
        col_range: Option<(usize, usize)>,
        row_range: Option<(u8, u8)>,
    ) {
        let col_count = self.nav.clip_view.piano_roll.column_count;
        if col_count == 0 { return; }
        let undo_before = self.checkpoint_viewed_track();
        let chosen = self.notes_in(col_range, row_range);

        if let Some(clip) = self.nav.active_clip_mut() {
            let mut removed = Vec::new();
            let mut kept = Vec::new();

            for (i, n) in clip.notes.drain(..).enumerate() {
                if chosen.contains(&i) {
                    removed.push(n);
                } else {
                    kept.push(n);
                }
            }
            clip.notes = kept;

            if !removed.is_empty() {
                let count = removed.len();
                // Invalidate any stale note indices (column-selected mode)
                self.nav.clip_view.piano_roll.selected_note_indices.clear();
                self.status_message = Some((
                    format!("{count} note{} deleted", if count == 1 { "" } else { "s" }),
                    std::time::Instant::now(),
                ));
            }
        }
        self.commit_viewed_track(undo_before, "delete notes");
    }

    /// `d` on a highlight: its notes gone, the highlight with them, and
    /// whatever they were sounding stopped. Ctrl+X's second half too.
    pub(crate) fn delete_highlighted_notes(
        &mut self,
        col_range: Option<(usize, usize)>,
        row_range: Option<(u8, u8)>,
    ) {
        self.delete_selected_notes(col_range, row_range);
        self.nav.clip_view.piano_roll.clear_all_highlights();
        self.send_clip_update();
        // Kill any currently sounding notes from the deleted events
        self.engine.panic();
        crate::debug_log::user("piano roll: deleted highlighted notes");
    }

    /// Yank notes matching the selected columns and/or rows.
    pub(crate) fn yank_selected_notes(
        &mut self,
        col_range: Option<(usize, usize)>,
        row_range: Option<(u8, u8)>,
    ) {
        let col_count = self.nav.clip_view.piano_roll.column_count;
        if col_count == 0 { return; }
        let _row_base = row_range.map_or(self.nav.clip_view.piano_roll.cursor_note, |(lo, _)| lo);

        let chosen = self.notes_in(col_range, row_range);
        if let Some(clip) = self.nav.active_clip() {
            let len = clip.content_ticks();
            let col_start_tick =
                col_range.map_or(0, |(cs, _)| (cs as i64 * len) / col_count as i64);
            let mut yanked = Vec::new();
            for &i in &chosen {
                let mut copied = clip.notes[i].clone();
                copied.start_tick -= col_start_tick;
                yanked.push(copied);
            }
            let num_cols = col_range.map_or(col_count, |(cs, ce)| ce - cs + 1);
            self.nav.clip_view.piano_roll.yank_buffer = yanked.clone();
            self.nav.clip_view.piano_roll.yank_columns = num_cols;

            self.status_message = Some((
                format!("{} note{} yanked", yanked.len(), if yanked.len() == 1 { "" } else { "s" }),
                std::time::Instant::now(),
            ));
            self.copied(Cut::Notes(col_range, row_range));
        }
    }

    /// Paste yanked notes at the given column, with optional row offset.
    /// Row offset shifts notes vertically: positive = up, negative = down.
    pub(crate) fn paste_selected_notes(&mut self, paste_col: usize, row_offset: Option<i16>) {
        let col_count = self.nav.clip_view.piano_roll.column_count;
        if col_count == 0 { return; }
        let note_shift = row_offset.unwrap_or(0);

        let yank_buf = self.nav.clip_view.piano_roll.yank_buffer.clone();
        if yank_buf.is_empty() {
            self.status_message = Some(("nothing to paste".into(), std::time::Instant::now()));
            return;
        }

        let undo_before = self.checkpoint_viewed_track();
        let mut count = 0usize;

        if let Some(clip) = self.nav.active_clip_mut() {
            let paste_tick = (paste_col as i64 * clip.content_ticks()) / col_count as i64;
            for n in &yank_buf {
                let new_note = (n.note as i16 + note_shift).clamp(0, 127) as u8;
                let new_start = n.start_tick + paste_tick;
                if new_start + n.duration_ticks <= clip.content_ticks() {
                    // Velocity, length, chance and the key's pressure come
                    // with it.
                    let pasted = phosphor_core::clip::NoteSnapshot {
                        note: new_note,
                        start_tick: new_start,
                        muted: false,
                        ..n.clone()
                    };
                    clip.notes.push(pasted);
                    count += 1;
                }
            }
        }

        if count > 0 {
            self.commit_viewed_track(undo_before, "paste notes");
            // Invalidate stale note indices
            self.nav.clip_view.piano_roll.selected_note_indices.clear();
            self.status_message = Some((
                format!("{count} note{} pasted (u to undo)", if count == 1 { "" } else { "s" }),
                std::time::Instant::now(),
            ));
        } else {
            self.status_message = Some(("nothing to paste".into(), std::time::Instant::now()));
        }
    }

    /// Stretch all notes in the highlighted column/row region.
    /// `right_edge` = true adjusts duration, false adjusts start position.
    pub(crate) fn stretch_highlighted_notes(&mut self, delta_ticks: i64, right_edge: bool) {
        use crate::debug_log as dbg;
        let col_range = self.nav.clip_view.piano_roll.highlight_range();
        let row_range = self.nav.clip_view.piano_roll.row_highlight_range();
        let col_count = self.nav.clip_view.piano_roll.column_count;
        let undo_before = self.checkpoint_viewed_track();

        if col_count == 0 { return; }

        let chosen = self.notes_in(col_range, row_range);
        let touched = chosen.len();
        // The columns the stretched notes' middles have reached.
        let (mut lowest, mut highest) = (i64::MAX, i64::MIN);
        if let Some(clip) = self.nav.active_clip_mut() {
            let len = clip.content_ticks();
            for &i in &chosen {
                let note = &mut clip.notes[i];
                Self::apply_edge_delta(note, delta_ticks, right_edge, len);
                let middle = Self::middle_column(note, col_count, len);
                (lowest, highest) = (lowest.min(middle), highest.max(middle));
            }
        }

        if touched > 0 {
            // A note is in the highlight by its middle, which a stretch
            // moves: the highlight reaches as far as the middles went and
            // no further, so the next press stretches the same notes and
            // takes in none beside them.
            let pr = &mut self.nav.clip_view.piano_roll;
            if let Some((s, e)) = col_range {
                pr.highlight_start = Some(s.min(lowest.max(0) as usize));
                pr.highlight_end = Some(e.max(highest.max(0) as usize).min(col_count - 1));
            }
            self.carry_chosen(&chosen);
            self.commit_viewed_track(undo_before, "stretch notes");
            self.send_clip_update();
            dbg::system(&format!("piano roll: stretched highlighted notes edge={} delta={}",
                if right_edge { "right" } else { "left" }, delta_ticks));
        }
    }

    /// Move all notes in the highlighted column/row region by grid steps and semitones.
    /// Uses the same grid resolution as edit mode for horizontal movement.
    pub(crate) fn move_highlighted_notes(&mut self, grid_steps: i32, semitones: i32) {
        use crate::debug_log as dbg;
        let col_range = self.nav.clip_view.piano_roll.highlight_range();
        let row_range = self.nav.clip_view.piano_roll.row_highlight_range();
        let col_count = self.nav.clip_view.piano_roll.column_count;
        let total_beats = self.nav.clip_view.piano_roll.total_beats;
        let grid = self.nav.clip_view.piano_roll.grid;
        let snap = self.nav.clip_view.piano_roll.snap_enabled;
        let undo_before = self.checkpoint_viewed_track();

        if col_count == 0 { return; }
        let _ = total_beats;
        let step = grid.step_ticks(Transport::PPQ);

        // The notes the highlight holds, as a set: those it is carrying, so
        // a note it passes over on the way stays where it is.
        let chosen = self.notes_in(col_range, row_range);
        let mut touched = 0usize;
        // How far the first note moved, in columns and semitones: what the
        // highlight follows, once clamping and the grid have had their say.
        let mut moved = (0i64, 0i32);
        if let Some(clip) = self.nav.active_clip_mut() {
            let len = clip.content_ticks();
            for &i in &chosen {
                let note = &mut clip.notes[i];
                let was = (Self::middle_column(note, col_count, len), i32::from(note.note));
                if grid_steps != 0 {
                    let new_tick = note.start_tick + grid_steps as i64 * step;
                    let new_tick = if snap {
                        grid.snap_ticks(new_tick, Transport::PPQ)
                    } else {
                        new_tick
                    };
                    note.start_tick = new_tick.clamp(0, (len - note.duration_ticks).max(0));
                }
                if semitones != 0 {
                    let new_note = note.note as i32 + semitones;
                    note.note = new_note.clamp(0, 127) as u8;
                }
                if touched == 0 {
                    moved = (Self::middle_column(note, col_count, len) - was.0, i32::from(note.note) - was.1);
                }
                touched += 1;
            }
        }

        if touched > 0 {
            // The highlight goes with the notes it moved, as far as they
            // went, so the next press carries the same ones on rather than
            // finding the place they left empty.
            let pr = &mut self.nav.clip_view.piano_roll;
            if let Some((s, e)) = col_range {
                let by = moved.0.clamp(-(s as i64), col_count.saturating_sub(1 + e) as i64);
                pr.highlight_start = Some((s as i64 + by) as usize);
                pr.highlight_end = Some((e as i64 + by) as usize);
            }
            if let Some((lo, hi)) = row_range {
                let by = moved.1.clamp(-i32::from(lo), 127 - i32::from(hi));
                pr.row_highlight_low = Some((i32::from(lo) + by) as u8);
                pr.row_highlight_high = Some((i32::from(hi) + by) as u8);
            }
            self.carry_chosen(&chosen);
            self.commit_viewed_track(undo_before, "move notes");
            self.send_clip_update();
            dbg::system(&format!("piano roll: moved highlighted notes steps={} semi={}", grid_steps, semitones));
        }
    }

    pub(crate) fn apply_quantize(&mut self, grid: crate::state::GridResolution, strength: u8) {
        use crate::debug_log as dbg;
        let undo_before = self.checkpoint_viewed_track();
        let strength_frac = strength as f64 / 100.0;

        let mut touched = 0usize;
        if let Some(clip) = self.nav.active_clip_mut() {
            let len = clip.content_ticks();
            for note in clip.notes.iter_mut() {
                let snapped = grid.snap_ticks(note.start_tick, Transport::PPQ);
                if snapped != note.start_tick {
                    touched += 1;
                    // Clamp to keep the note within the clip bounds. Without
                    // this, a note near the end snaps to the clip's end and
                    // vanishes from the piano roll while still playing.
                    // Invariant: start + duration <= length.
                    let moved = note.start_tick
                        + (((snapped - note.start_tick) as f64) * strength_frac).round() as i64;
                    note.start_tick = moved.clamp(0, (len - note.duration_ticks).max(0));
                }
            }
            if touched > 0 {
                // Quantize pulls neighbours onto the same grid line; two
                // copies of one pitch on one line are one note that plays
                // twice as loud and can only be deleted twice. Keep the
                // harder hit.
                clip.notes.sort_by(|a, b| {
                    a.note
                        .cmp(&b.note)
                        .then(a.start_tick.cmp(&b.start_tick))
                        .then(b.velocity.cmp(&a.velocity))
                });
                clip.notes.dedup_by(|a, b| a.note == b.note && a.start_tick == b.start_tick);
            }
        }

        if touched > 0 {
            let count = touched;
            self.commit_viewed_track(undo_before, "quantize");
            self.send_clip_update();
            dbg::system(&format!("quantized {} notes to {} at {}%", count, grid.label(), strength));
            self.status_message = Some((
                format!("{count} note{} quantized", if count == 1 { "" } else { "s" }),
                std::time::Instant::now(),
            ));
        } else {
            self.status_message = Some(("notes already quantized".into(), std::time::Instant::now()));
        }
    }
}
