//! App methods: transport.

use super::*;

/// How every word said while a count-in runs begins, so the words go when
/// the count does.
const COUNTING: &str = "counting in";

/// The undo step re-record's clear of the loop range is.
const RE_RECORD_CLEAR: &str = "clear for re-record";

/// The most a message here may say, so the narrowest screen reads it whole.
const MESSAGE_W: usize = 60;

/// What a countdown says as it begins: the bars, the bar the take starts
/// on, the way out, then `more` — the audio tracks it records. The way out
/// comes before the names, and the whole is kept to [`MESSAGE_W`]: a long
/// list of names is what gives, ending in an ellipsis.
fn count_in_words(bars: u32, bar: i64, more: &str) -> String {
    let plural = if bars == 1 { "" } else { "s" };
    let words = format!("{COUNTING} {bars} bar{plural} \u{b7} from bar {bar} \u{b7} esc cancels{more}");
    phosphor_app::state::elide_right(&words, MESSAGE_W)
}

/// How the stopped transport is being started: see
/// [`App::roll_from_stopped`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Roll {
    /// Play from the playhead; records only if the record switch is armed.
    Play,
    /// R: rewind to the loop start and record and play at once.
    LoopRecord,
}

impl App {
    /// Stop playback and silence all instruments. Called on pause, stop,
    /// and stop-recording. Prevents notes from ringing after playback ends.
    pub(crate) fn stop_playback(&mut self) {
        // Tidied up here: the followed master's stop edge need not be.
        self.sync.playing = false;
        let was_recording = self.engine.transport.is_recording();
        // A bar-quantised take is a performance against the transport, so
        // the transport stopping is the end of it — whichever key stopped
        // it. Landed here rather than at each of the three doors into this
        // function, because a take that survived a stop would go on
        // collecting notes against a clock that is no longer moving.
        self.land_armed_take();
        self.engine.transport.pause();
        // The mixer clears its own key listen on the stop edge; this keeps the
        // mirror in step so the panel and the status bar stop blinking in the
        // same frame the sound comes back.
        self.set_key_listen(None);
        if was_recording {
            self.nav.recording_grace = self.armed_recorder_count();
        }
        self.live_take_notes = 0;
        // A stop is a stop: a countdown still running dies with it.
        self.cancel_count_in();
        self.engine.panic();
    }


    /// Space+p — one door for play and pause: Space+P, a click on the play
    /// state, a controller's play. From stopped it starts through
    /// [`App::roll_from_stopped`], which decides the count-in. A press
    /// during the countdown cancels it and nothing starts.
    pub(crate) fn toggle_play_pause(&mut self) {
        use crate::debug_log as dbg;
        if self.cancel_count_in() {
            return;
        }
        if self.engine.transport.is_playing() {
            dbg::system("play/pause → stop playback");
            self.stop_playback();
        } else {
            if self.nav.loop_editor.enabled {
                let start = self.nav.loop_editor.start_ticks();
                dbg::system(&format!("play/pause → play from loop start (tick {start})"));
                self.engine.transport.set_position(start);
            } else {
                dbg::system("play/pause → play from current position");
            }
            self.sync_loop_to_transport();
            self.roll_from_stopped(Roll::Play, Some(""));
        }
        self.log_transport_state();
    }

    /// Every start of the stopped transport goes through here — play
    /// (Space+P, the play state clicked, a controller, a pattern's `t`) and
    /// R's loop record — and this is the one place that decides the
    /// count-in, the way every DAW does: it runs when one is set and
    /// recording starts with the transport, which R always does and play
    /// does with the record switch armed. Play alone never counts; record
    /// thrown while already playing punches in and never comes here.
    ///
    /// The take starts where the playhead is — R's at the loop start — and
    /// the count clicks the bars before it on the song's own beats. `say`
    /// is what to add to the countdown's message, or `None` when a warning
    /// the caller gave should stay on the bar. Answers whether it counts.
    pub(crate) fn roll_from_stopped(&mut self, roll: Roll, say: Option<&str>) -> bool {
        // Following a MIDI clock, the master starts the song: see
        // `midi_sync`.
        if let Some(counted) = self.roll_following(roll) {
            return counted;
        }
        let transport = &self.engine.transport;
        let bars = transport.count_in_bars();
        let records = roll == Roll::LoopRecord || transport.is_recording();
        if bars == 0 || !records {
            match roll {
                Roll::Play => transport.play(),
                Roll::LoopRecord => transport.start_loop_record(),
            }
            return false;
        }
        // The playhead goes where the take begins first: the countdown
        // clicks at the tempo and in the signature there, and the audio
        // thread reads both where the playhead is.
        let start = match roll {
            Roll::Play => transport.position_ticks(),
            Roll::LoopRecord => self.nav.loop_editor.start_ticks(),
        };
        transport.set_position(start);
        let map = &self.nav.tempo;
        let into_bar = start - map.bar_start(map.bar_at(start));
        transport.begin_count_in(roll == Roll::LoopRecord, map.signature_at(start).bar_ticks(), into_bar);
        self.nav.counting_in = Some(start);
        crate::debug_log::system(&format!("count-in: {bars} bars into tick {start}"));
        if let Some(more) = say {
            let bar = self.nav.tempo.bar_at(start) + 1;
            self.flash(count_in_words(bars, bar, more));
        }
        true
    }

    /// Call a running count-in off: Esc, play again, R, stop, or the record
    /// switch thrown. Nothing was playing or recording yet, so nothing is
    /// left behind — no take, no undo step, the playhead where it was put.
    /// Answers whether there was one.
    pub(crate) fn cancel_count_in(&mut self) -> bool {
        if !self.engine.transport.is_counting_in() {
            return false;
        }
        self.engine.transport.cancel_count_in();
        self.nav.counting_in = None;
        // A punch's count threw the record switch on for its take: off
        // with the count, as it was.
        if std::mem::take(&mut self.count_in_armed) && self.engine.transport.is_recording() {
            self.engine.transport.toggle_record();
        }
        crate::debug_log::system("count-in cancelled");
        let cleared = std::mem::take(&mut self.count_in_cleared);
        if self.restore_re_record_clear(cleared) {
            self.flash("count-in cancelled \u{b7} nothing recorded or cleared");
        } else {
            self.flash("count-in cancelled \u{b7} nothing recorded");
        }
        self.log_transport_state();
        true
    }

    /// A take that never came — a count-in called off, R taken back before
    /// a followed master started — after re-record cleared the loop range
    /// for it (`cleared`): the range goes back, and leaves no redo behind.
    /// Only while that clear is still the newest step and the song still
    /// holds what it left. Answers whether it went back.
    pub(crate) fn restore_re_record_clear(&mut self, cleared: bool) -> bool {
        let cleared = cleared
            && self.nav.undo_stack.done().last().is_some_and(|s| s.label == RE_RECORD_CLEAR)
            && self.nav.newest_step_stands();
        if cleared && self.step_back().is_some() {
            let _ = self.nav.undo_stack.pop_redo();
            return true;
        }
        false
    }

    /// The record switch — Space+r, Enter or a click on the transport's
    /// `● rec`, a controller's record button. Arming does not start the
    /// transport: play then counts in, or thrown while the song plays it
    /// punches in where the playhead is. During a countdown it calls the
    /// count off and does nothing else, as every transport key does.
    pub(crate) fn toggle_record_switch(&mut self) {
        if self.cancel_count_in() {
            return;
        }
        let was_recording = self.engine.transport.is_recording();
        if !was_recording && self.refuse_frozen_recording(None) {
            return;
        }
        if !was_recording {
            self.aim_input_for_recording();
            self.nav.note_recording_starts();
        }
        self.engine.transport.toggle_record();
        let now_recording = self.engine.transport.is_recording();
        if was_recording && !now_recording {
            self.nav.recording_grace = self.armed_recorder_count();
        }
        // A switch thrown with no track to take the recording says so now,
        // not after a take that came back empty.
        if now_recording && !was_recording && !self.something_records() {
            self.flash("rec on \u{00b7} no track will record \u{00b7} r arms the one here");
        } else if now_recording && !was_recording {
            // The selected track records, not the one the cursor is on: said,
            // so a cursor moved to look at another row is not a surprise.
            if let Some(index) = self.selected_recorder().filter(|&i| i != self.nav.track_cursor) {
                let name = phosphor_app::state::elide_right(&self.nav.tracks[index].name, 27);
                self.flash(format!("rec on \u{00b7} records {name}"));
            }
        }
        crate::debug_log::system(&format!("toggle record → recording={now_recording}"));
        self.log_transport_state();
    }

    /// Once a frame: the countdown as the screen shows it — the audio
    /// thread ends it on its own, on the downbeat, and what was said about
    /// it ("esc cancels") goes with it.
    pub(crate) fn follow_count_in(&mut self) {
        let t = &self.engine.transport;
        let now = t.is_counting_in().then(|| t.position_ticks());
        let said = self.status_message.as_ref().is_some_and(|(m, _)| m.starts_with(COUNTING));
        if self.nav.counting_in.is_some() && now.is_none() && said {
            self.status_message = None;
        }
        if now.is_none() {
            // The take came, or the count was called off: the clear
            // belongs to the song now either way, and the switch to it.
            self.count_in_cleared = false;
            self.count_in_armed = false;
        }
        self.nav.counting_in = now;
    }

    /// Clear the current track's clips where they overlap the loop range —
    /// the re-record mode's clean slate, taken as one undo step.
    /// Answers whether it cleared anything.
    fn clear_loop_range_clips(&mut self) -> bool {
        let track_idx = self.nav.track_cursor;
        let start = self.nav.loop_editor.start_ticks();
        let end = self.nav.loop_editor.end_ticks();
        let undo_before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackClips { track_idx },
        );
        let Some(track) = self.nav.tracks.get_mut(track_idx) else { return false };
        let audio_len = track.clips.len();
        let before = track.clips.len();
        track.clips.retain(|c| {
            let c_end = c.start_tick + c.length_ticks;
            !(c.start_tick < end && start < c_end)
        });
        let cleared = before - track.clips.len();
        if cleared == 0 {
            return false;
        }
        // What is left is numbered again by song order, closing the gap.
        self.nav.order_track_clips(track_idx);
        self.nav.clamp_clip_selection(track_idx);
        self.nav.commit_undo(undo_before, RE_RECORD_CLEAR);
        self.resync_track_clips_to_audio(track_idx, audio_len);
        self.flash(format!(
            "re-record \u{00b7} cleared {cleared} clip{} (u restores)",
            if cleared == 1 { "" } else { "s" }
        ));
        true
    }

    /// How many tracks will actually commit a take when recording stops:
    /// the armed ones the MIDI is routed to, which is zero or one. Counting
    /// every armed track here used to leave the grace counter holding
    /// credit for commits that never come, and a later stale snapshot could
    /// spend it and land as a phantom clip.
    ///
    /// Audio tracks are not counted: their takes come from the recorder's
    /// writer, not as clip snapshots, and land whenever they are finished.
    pub(crate) fn armed_recorder_count(&self) -> usize {
        self.nav
            .tracks
            .iter()
            .filter(|t| t.armed && t.kind == TrackKind::Instrument && t.is_midi_target())
            .count()
    }

    /// Whether a take would land anywhere: an armed instrument track the
    /// playing goes to, or an armed audio track.
    fn something_records(&self) -> bool {
        self.armed_recorder_count() > 0 || self.nav.tracks.iter().any(|t| t.armed && t.is_audio())
    }

    /// A setting the song file keeps but no undo step holds — the click,
    /// the count-in, take mode, snap, the lanes' grid — was changed: the
    /// song no longer matches its file, so quitting or opening another
    /// asks first instead of losing it without a word.
    pub(crate) fn song_setting_changed(&mut self) {
        self.nav.undo_stack.mark_changed();
    }

    /// The click on or off: Space M, the transport's cell, the deck.
    pub(crate) fn toggle_metronome(&mut self) {
        self.engine.transport.toggle_metronome();
        self.song_setting_changed();
        crate::debug_log::system(&format!("metronome={}", self.engine.transport.is_metronome_on()));
    }

    /// Count-in: off, one bar, two, four, round again — the transport
    /// row's cell (Enter, a click; a right-click steps back), the Space
    /// menu and the deck's COUNT IN button, in the same words. Held still
    /// while a countdown runs, which is counting the bars it was set to.
    pub(crate) fn step_count_in(&mut self, forward: bool) {
        if self.engine.transport.is_counting_in() {
            self.flash(format!("{COUNTING} \u{b7} esc cancels it first"));
            return;
        }
        let bars = self.engine.transport.step_count_in(forward);
        self.song_setting_changed();
        crate::debug_log::system(&format!("count-in bars={bars}"));
        self.flash(match bars {
            0 => "count-in: off".to_string(),
            1 => "count-in: 1 bar before recording".to_string(),
            n => format!("count-in: {n} bars before recording"),
        });
    }

    /// The punch: off, a bar of pre-roll, two, none, round again — the
    /// transport row's `punch` cell (Enter, a click; a right-click steps
    /// back) and Space `|`. The range is the loop brace, told to the
    /// transport with it.
    pub(crate) fn step_punch(&mut self, forward: bool) {
        if self.engine.transport.is_counting_in() {
            self.flash(format!("{COUNTING} \u{b7} esc cancels it first"));
            return;
        }
        self.nav.punch = self.nav.punch.step(forward);
        self.sync_loop_to_transport();
        self.engine.transport.set_punch(self.nav.punch.is_on());
        self.song_setting_changed();
        crate::debug_log::system(&format!("punch={:?}", self.nav.punch));
        self.flash(self.nav.punch.words());
    }

    /// Re-record with the punch on: the current track's notes inside the
    /// punch cleared, one undo step that a cancelled count-in takes back —
    /// the punch's clean slate, which leaves the rest of every clip, and
    /// every recording, alone. Answers whether it cleared anything.
    fn clear_punch_range_notes(&mut self, range: (i64, i64)) -> bool {
        let track_idx = self.nav.track_cursor;
        let undo_before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx });
        let changed = self.nav.clear_punch_notes(track_idx, range);
        if changed == 0 {
            return false;
        }
        self.nav.commit_undo(undo_before, RE_RECORD_CLEAR);
        let held = self.nav.tracks.get(track_idx).map_or(0, |t| t.clips.len());
        self.resync_track_clips_to_audio(track_idx, held);
        self.flash("re-record \u{b7} cleared the notes in the punch (u restores)");
        true
    }

    /// What the bar says as a punch starts: the bars it records, the
    /// pre-roll before them, the way to stop.
    fn punch_words(&self) -> String {
        let range = self.nav.loop_editor.display(&self.nav.tempo);
        let words = match self.nav.punch.pre_roll() {
            Some(0) | None => format!("punch {range} \u{b7} R stops"),
            Some(1) => format!("punch {range} \u{b7} pre-roll 1 bar \u{b7} R stops"),
            Some(n) => format!("punch {range} \u{b7} pre-roll {n} bars \u{b7} R stops"),
        };
        phosphor_app::state::elide_right(&words, MESSAGE_W)
    }

    /// One press on a loop brace handle, captured for undo and synced to
    /// the transport. The *range* is an edit; the loop's on/off switch is
    /// transport state and never comes through here. The edit is handed the
    /// song's tempo map, which is where the brace's bars and beats are.
    pub(crate) fn edit_loop_range(
        &mut self,
        edit: impl FnOnce(&mut crate::state::LoopEditor, &phosphor_core::tempo_map::TempoMap),
    ) {
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::LoopRange);
        edit(&mut self.nav.loop_editor, &self.nav.tempo);
        self.nav.commit_undo_coalesced(
            before,
            "loop range",
            crate::state::undo::UndoGesture::LoopRange,
        );
        self.sync_loop_to_transport();
    }

    /// The brace on `start..end` and switched on: the song plays round it,
    /// and the brace editor's y, x and p work on it.
    pub(crate) fn brace_span(&mut self, start: i64, end: i64) {
        self.edit_loop_range(|l, _| l.set_region(start, end));
        self.nav.loop_editor.enabled = true;
        self.sync_loop_to_transport();
    }

    pub(crate) fn sync_loop_to_transport(&self) {
        use crate::debug_log as dbg;
        let le = &self.nav.loop_editor;
        self.engine.transport.set_loop_range(le.start_ticks(), le.end_ticks());
        if le.enabled != self.engine.transport.is_looping() {
            self.engine.transport.toggle_loop();
        }
        dbg::system(&format!(
            "loop sync: editor_enabled={} transport_looping={} range={}..{} ticks (bars {})",
            le.enabled, self.engine.transport.is_looping(),
            le.start_ticks(), le.end_ticks(), le.display(&self.nav.tempo),
        ));
    }


    pub(crate) fn log_transport_state(&self) {
        use crate::debug_log as dbg;
        let t = &self.engine.transport;
        dbg::transport(
            t.is_playing(), t.is_recording(), t.is_looping(),
            t.position_ticks(), t.loop_start(), t.loop_end(),
        );
    }

    /// Toggle loop recording on the current track.
    /// First press: arms track, sets loop range, rewinds, starts record+play
    /// — or the count-in, when one is set.
    /// Second press: stops recording, commits clip.
    pub(crate) fn toggle_loop_record(&mut self) {
        // R during the countdown backs out of it, the same as play/pause.
        if self.cancel_count_in() {
            return;
        }
        let is_recording = self.engine.transport.is_recording()
            && self.engine.transport.is_playing();

        if is_recording {
            self.engine.transport.stop_loop_record();
            self.nav.recording_grace = self.armed_recorder_count();
            self.live_take_notes = 0;
            self.engine.panic(); // silence all notes
        } else {
            // R arms the track under the cursor too.
            if self.refuse_frozen_recording(Some(self.nav.track_cursor)) {
                return;
            }
            // Make sure current track is one a take can land on.
            if self.refuse_clipless(self.nav.track_cursor) {
                return;
            }
            // The first capture of the computer on a Mac asks first.
            if self.computer_question_first() {
                return;
            }

            // Arm the track if not already
            if let Some(track) = self.nav.tracks.get_mut(self.nav.track_cursor) {
                track.armed = true;
                track.sync_to_audio();
            }

            // Ensure this track is selected for MIDI
            self.nav.show_current_track_controls();

            // An armed audio track with nothing to hear records silence;
            // say so, and how to fix it, before the take rather than after.
            let warned = self.warn_if_audio_has_no_input();
            let audio = if warned { String::new() } else { self.audio_takes_note() };

            // Sync loop range from editor to transport, then start
            self.sync_loop_to_transport();
            self.live_take_notes = 0;
            self.nav.take_count = 0;

            // With the punch on, the take is the brace's, and so is the
            // record switch's: a song already past it with no loop to come
            // round has nothing left to record.
            let punch = self.nav.punch_range();
            self.nav.note_recording_starts();
            let playing = self.engine.transport.is_playing();
            if let Some((_, out)) = punch {
                if playing && !self.engine.transport.is_looping() && self.engine.transport.position_ticks() >= out {
                    self.flash("past the punch \u{b7} nothing to record \u{b7} R from before it");
                    return;
                }
            }

            // Re-record: the loop range starts clean — the punch's notes
            // only, with the punch on. The clear is an undo step of its
            // own, so `u` after a change of heart brings the old material
            // straight back.
            let cleared = self.nav.record_replace
                && match punch {
                    Some(range) => self.clear_punch_range_notes(range),
                    None => self.clear_loop_range_clips(),
                };

            // Punch in: the music is already rolling — recording joins it
            // where it is. No rewind, no count-in; the band was the count.
            // With the punch on it records once the playhead is inside.
            if playing {
                self.engine.transport.toggle_record();
                if !warned {
                    if punch.is_some() {
                        self.flash(self.punch_words());
                    } else {
                        self.flash(format!("punched in \u{00b7} recording{audio}"));
                    }
                }
                self.log_transport_state();
                return;
            }

            // The punch from stopped: the pre-roll before the brace, the
            // record switch on, and play — the song plays through, or round
            // the brace with the loop on; the count-in, when set, first.
            if let Some(start) = self.nav.punch_start().filter(|_| punch.is_some()) {
                self.engine.transport.set_position(start);
                let armed = !self.engine.transport.is_recording();
                if armed {
                    self.engine.transport.toggle_record();
                }
                let words = self.punch_words();
                let counted = self.roll_from_stopped(Roll::Play, (!warned).then_some(""));
                self.count_in_cleared = counted && cleared;
                self.count_in_armed = counted && armed;
                if !counted && !warned {
                    self.flash(words);
                }
                self.log_transport_state();
                return;
            }

            // R is record and play in one press: the countdown, when one is
            // set, ends in the full loop-record start on the audio thread.
            let counted = self.roll_from_stopped(Roll::LoopRecord, (!warned).then_some(audio.as_str()));
            // A count called off puts the cleared range back: see
            // `cancel_count_in`. So does R taken back before a followed
            // master starts: see `midi_sync`.
            self.count_in_cleared = counted && cleared;
            self.sync.cleared = cleared && self.nav.midi_sync.following();
            if !counted && !audio.is_empty() {
                self.flash(format!("recording{audio}"));
            }
            tracing::info!(
                "Loop recording started: bars {}..{} (ticks {}..{})",
                self.nav.tempo.bar_at(self.engine.transport.loop_start()) + 1,
                self.nav.tempo.bar_at(self.engine.transport.loop_end()),
                self.engine.transport.loop_start(),
                self.engine.transport.loop_end(),
            );
        }
    }
}

impl App {
    /// Once a frame: turn the engine's overrun counter into the top bar's
    /// warning. The callback cannot speak; this is where its counting
    /// becomes words. The warning outlives the spike by three seconds so
    /// a *pattern* of misses reads as a steady flag rather than a flicker.
    pub(crate) fn poll_audio_overruns(&mut self) {
        let now = self.engine.shared.overruns.load(std::sync::atomic::Ordering::Relaxed);
        if now != self.audio_overruns_seen {
            self.audio_overruns_seen = now;
            self.audio_warn_until =
                Some(std::time::Instant::now() + std::time::Duration::from_secs(3));
            crate::debug_log::log(
                "AUDIO",
                &format!("callback overran its deadline (total {now}) — playback stretches when this repeats; close heavy programs or lower the track count"),
            );
        }
        self.nav.audio_struggling = self
            .audio_warn_until
            .is_some_and(|until| std::time::Instant::now() < until);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The longest a countdown's words can be — four bars, a bar in the
    /// thousands, an audio take on tracks with long names — still fits
    /// the bar's sixty columns, and still says the way out.
    #[test]
    fn the_countdown_message_fits_sixty_columns() {
        let more = " \u{b7} audio on Lead vocal double, Acoustic guitar left, Room mic";
        let words = count_in_words(4, 1024, more);
        assert!(words.chars().count() <= MESSAGE_W, "{} columns: {words}", words.chars().count());
        assert!(words.contains("esc cancels"), "the way out was cut: {words}");
        assert!(words.starts_with(COUNTING));
        assert!(count_in_words(1, 1, "").ends_with("esc cancels"), "a short one was cut");
    }
}
