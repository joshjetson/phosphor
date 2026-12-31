//! App methods: session io.

use super::*;

/// A path for the status bar, with the part the player is looking for
/// first.
///
/// The bar's middle cell is about sixty columns wide and cuts what does not
/// fit off the *right* — which on an absolute path is the filename. A save
/// that reports `saved: /Users/somebody/Library/Application Sup…` and never
/// reaches the name is a file going missing while being reported
/// successfully, which is the whole family of defect this work is about. So
/// the name comes first and the folder follows it.
fn where_it_went(path: &std::path::Path) -> String {
    where_it_went_saying(path, "")
}

/// [`where_it_went`] with `said` after the file's name and before its
/// folder: the folder is the longest part and the least news, so a
/// warning goes ahead of it and is never the part a narrow bar cuts off.
fn where_it_went_saying(path: &std::path::Path, said: &str) -> String {
    match (path.file_name(), path.parent()) {
        (Some(name), Some(dir)) if !dir.as_os_str().is_empty() => {
            format!("{}{said} \u{00b7} in {}", name.to_string_lossy(), dir.display())
        }
        _ => format!("{}{said}", path.display()),
    }
}

impl App {

    // ── Session save/load ──

    /// Ctrl+S: straight back to the open file, or the save picker when
    /// there is no open file yet.
    ///
    /// A session that has a path is written without a word, which is what a
    /// quick save is for and is untouched by the picker. A session that has
    /// none has two things to decide — which folder, and called what — and
    /// the picker is where both of them are decided. See
    /// [`App::open_save_picker`].
    pub(crate) fn handle_save(&mut self) {
        if let Some(ref path) = self.session_path.clone() {
            self.do_save(&path.display().to_string());
        } else {
            self.open_save_picker();
        }
    }


    /// Write the session to `path_str`, answering whether it landed.
    ///
    /// The answer is not decoration: the save picker keeps itself open over
    /// a folder that refused the write, so the player can walk somewhere
    /// else and press Enter again rather than being dropped back into the
    /// song with a sentence they cannot act on.
    pub(crate) fn do_save(&mut self, path_str: &str) -> bool {
        // Every take the writer has finished goes on the timeline first, so
        // the save writes it down and the sweep below knows it is wanted.
        self.poll_recorder();
        // A bare name is a name and goes where the sessions go; anything
        // with a separator in it is a path and is written exactly there.
        // The picker's answer is already a whole path, and the prompt behind
        // `/` asks for the first of those — see
        // `phosphor_app::paths::save_target` — so that the picker, which
        // only lists one folder, can find what the save wrote.
        let path = phosphor_app::paths::save_target_in(path_str, &self.projects_dir());
        let path = phosphor_app::paths::with_session_extension(path);

        // A song saved for the first time takes the versions it kept while
        // it had no name, and the recordings they name, in beside it. A
        // song saved over a file keeps that file as a version, as it was —
        // a save over the wrong song, or over a better take of this one, is
        // one Space+U away from undone. Both before the sweep below, which
        // keeps every file a version names.
        let adopted = if self.session_path.is_none() { self.adopt_untitled_versions(&path) } else { None };
        self.keep_outgoing(&path);

        // The takes go out first, and the save stops if they will not
        // write. A session naming audio that is not there is a kit full of
        // red pads; an orphan wav beside a session is a file nobody
        // notices. See `phosphor_app::sampler::sidecar`.
        match self.write_take_sidecars(&path) {
            Ok(0) => {}
            Ok(written) => crate::debug_log::log(
                "SAMPLER",
                &format!("{written} take(s) written beside {}", path.display()),
            ),
            Err(message) => {
                self.status_message =
                    Some((format!("save failed: {message}"), std::time::Instant::now()));
                self.lost_first_save(adopted);
                return false;
            }
        }

        // Every plugin's state as it sounds now: the file keeps what the
        // plugins hold, not what they held when they were loaded.
        self.nav.refresh_plugins();
        match crate::session::save(&path, &self.nav, &self.engine.transport) {
            Ok(()) => {
                // The versions are the song's now, beside it.
                self.versions.move_untitled(None);
                self.set_session_path(Some(path.clone()));
                self.untitled_stem = None;
                self.nav.undo_stack.mark_saved();
                self.versions.kept(self.nav.undo_stack.edit_id(), std::time::Instant::now());
                self.status_message = Some((
                    format!("saved: {}", where_it_went(&path)),
                    std::time::Instant::now(),
                ));
                true
            }
            Err(e) => {
                self.status_message = Some((
                    format!("save failed: {e}"),
                    std::time::Instant::now(),
                ));
                self.lost_first_save(adopted);
                false
            }
        }
    }

    /// A first save that failed after its versions had already moved in
    /// beside the song it was going to be: the song still has no file, and
    /// keeps its versions where they went — Space+U lists them, and the
    /// next save takes them from there.
    fn lost_first_save(&mut self, adopted: Option<std::path::PathBuf>) {
        if adopted.is_some() {
            self.versions.move_untitled(adopted);
        }
    }


    /// Write every recorded take that has no file yet into the session's
    /// sidecar directory, and give each layer the relative path that names
    /// it.
    ///
    /// Writing changes the kit — a take's `path` goes from empty to a
    /// filename — and that is deliberate: from the save onward the take is
    /// a file like any other, and a second save has nothing to do. It is
    /// not an undo step, because saving is not an edit; it is the same
    /// state saying where it now lives.
    /// Once the kit names every take it has, the takes it no longer names
    /// are swept out of the sidecar. After the writing, never before it: a
    /// file that was about to be written again would otherwise be deleted
    /// and rewritten for nothing.
    fn write_take_sidecars(&mut self, path: &std::path::Path) -> Result<usize, String> {
        // Frozen audio first, by the same rule: what the song names is on
        // disk before the song says so, and what it no longer names goes.
        let swept = phosphor_app::freeze::write_and_sweep(path, self.nav.tracks.iter_mut())?;
        if swept > 0 {
            crate::debug_log::log("FREEZE", &format!("{swept} unreferenced frozen file(s) swept"));
        }
        // A wavetable synth's own tables, so the song plays them on any
        // machine, the library or no library.
        let mut written = phosphor_app::wavetable::saved::write_beside(path, &self.nav.tracks)?;
        for index in 0..self.nav.tracks.len() {
            let track = &mut self.nav.tracks[index];
            if let Some(sampler) = track.sampler.as_deref_mut() {
                written += phosphor_app::sampler::sidecar::write_takes(path, sampler)?;
            }
            // A Drum Rack's user kit is copied in too: the song keeps its
            // own sounds, so the kit can be edited or deleted later without
            // reaching into it. Its sounds are takes for exactly this. The
            // kit keeps its identity across the move — the engine is playing
            // the same audio, and needs telling nothing.
            if let Some(kit) = track.user_kit().cloned() {
                let mut state = kit.state.clone();
                written += phosphor_app::sampler::sidecar::write_takes(path, &mut state)?;
                if state != kit.state {
                    track.kit = Some(Arc::new(kit.moved(state)));
                }
            }
        }
        // An audio track's recordings, into the same sidecar by the same
        // rules — once per recording, never over a file that is there.
        let recordings = self
            .nav
            .tracks
            .iter_mut()
            .flat_map(|t| t.clips.iter_mut())
            .filter_map(|c| c.audio.as_mut());
        written += phosphor_app::sampler::sidecar::write_recordings(
            path,
            &phosphor_app::audio_track::scratch::folder(),
            self.session_path.as_deref(),
            recordings,
        )?;
        // One sweep for the whole sidecar, told about every pad and every
        // recording: a sweep that knew only the pads would delete takes.
        // None at all while a take is being recorded: the one in progress
        // may finish into the sidecar between here and the screen hearing
        // of it, and the next save sweeps whatever is left over.
        if self.engine.transport.is_recording() {
            return Ok(written);
        }
        let recordings = self
            .nav
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .filter_map(|c| c.audio.as_ref())
            .flat_map(|a| a.takes.iter())
            .map(|take| take.path.as_path());
        let swept = phosphor_app::sampler::sidecar::prune_takes(
            path,
            self.nav.tracks.iter().filter_map(|t| t.engine_sampler()),
            recordings,
        );
        if swept > 0 {
            crate::debug_log::log(
                "SAMPLER",
                &format!("{swept} unreferenced take(s) swept from the sidecar"),
            );
        }
        Ok(written)
    }

    /// Put the returns and the master back the way the session left them.
    ///
    /// The open song's returns go, and the file's take their slots, by the
    /// one road adding and deleting a return takes; the tracks, made
    /// first, already hold their sends. A session that never touched them
    /// says nothing about them, and then the returns are whatever a new
    /// session starts with — see `phosphor_app::fx::bus_default_chain`.
    pub(crate) fn restore_buses(&mut self, buses: Option<&crate::session::SessionBuses>) {
        // The tracks' sends as the file gave them, before taking the old
        // returns away closes every send into their slots.
        let columns: Vec<Vec<(usize, f32)>> = phosphor_core::fx::ReturnSlot::all().map(|slot| self.nav.send_column(slot)).collect();
        let open: Vec<_> = self.nav.returns().map(|(_, slot)| slot).collect();
        for slot in open {
            self.apply_return_slice(slot, 0, None, &[]);
        }
        for strip in phosphor_app::session::returns::returns_from_session(buses) {
            let Some(slot) = strip.return_slot() else { continue };
            let at = self.nav.new_return_row();
            self.apply_return_slice(slot, at, Some(&strip), &columns[slot.index()]);
        }
        let Some(index) = self.nav.tracks.iter().position(crate::state::TrackState::is_master) else { return };
        let (chain, level, muted) = phosphor_app::session_load::master_strip(buses);
        if let Some(track) = self.nav.tracks.get_mut(index) {
            track.fx_chain = chain;
            track.volume = level;
            track.muted = muted;
            // Level and mute both reach the engine through the strip's own
            // switches, the same road a keypress takes.
            track.sync_to_audio();
        }
        self.install_chain(index);
    }

    /// Take the open song apart: stop everything, drop its history and
    /// its instrument tracks, empty the bus chains, silence the engine and
    /// throw away anything the audio thread still had in flight for it —
    /// and give the engine `tempo`, the map the next song starts on.
    /// The first half of every load — a session's, and a MIDI file's
    /// opened as a new song — so that what a load clears cannot differ
    /// by which kind of file it opened.
    pub(crate) fn clear_song(&mut self, tempo: phosphor_core::tempo_map::TempoMap) {
        // Source mode belongs to a track that is about to stop existing,
        // and its plugin slot goes with it. Abandoned before the stop
        // below rather than after it, because a stop ends an armed take —
        // and rendering one onto a pad in the session being closed is work
        // thrown away at best.
        self.abandon_sampler_source();
        // A freeze still rendering is of a track about to stop existing:
        // stopped, and its part file with it, before the song goes.
        self.abandon_freeze();
        // A bounce the same, and a comp printing — and a chop's band
        // being read, for a screen the song takes with it.
        self.abandon_bounce();
        self.abandon_print();
        self.stop_chop_listening();
        self.abandon_note_render();
        // So is a table being imported onto one of its tracks, and a file
        // on its way into it.
        self.abandon_table_import();
        self.abandon_audio_import();
        // The Dream panel follows the next song's tracks, and reads the
        // library again: another song may have changed it since.
        self.nav.dream.followed = None;
        self.nav.dream.learn = None;
        self.nav.dream.library.reload();

        // Stop the transport before touching any session state. If playback
        // or recording was rolling, the audio thread keeps advancing the
        // playhead and honoring the `recording` atomic as we swap tracks in
        // and out — so new-session clips would get walked over by the old
        // playhead, armed tracks from the restored session could start
        // recording immediately, and the metronome would keep clicking
        // across the transition.
        //
        // `stop_playback` calls `transport.pause()` (clears `playing`),
        // sets recording_grace for any armed old-session tracks, and calls
        // `engine.panic()` to kill live voices. It does NOT clear the
        // `recording` atomic (pause() leaves it set), so we follow up with
        // `stop_loop_record()` which unconditionally clears both `playing`
        // and `recording`. Finally we reset position to match the
        // `transport.stop()` convention used elsewhere — the loop range is
        // about to be overwritten with the new session's values anyway, so
        // leaving the playhead at an arbitrary old-session offset is
        // nonsense in the new session.
        //
        // Race note: stopping during an in-progress recording may cause
        // the mixer's next callback to hand on a final take (see
        // `TakeSender::hand_on` in phosphor-core's `mixer/takes.rs`, called
        // when recording stops). It is committed as `clip_rx` receives it,
        // and may arrive before or after our drain below. The drain catches anything in
        // flight at drain time; `recording_grace = 0` below ensures any
        // straggler that arrives later is dropped by
        // `receive_clip_snapshot`.
        self.stop_playback();
        self.engine.transport.stop_loop_record();
        self.engine.transport.set_position(0);

        // History does not cross a load. Every step on the stack captured
        // tracks that are about to stop existing; undoing one afterwards
        // would restore a piece of the old session into the new one.
        self.nav.undo_stack.clear();
        // Nor does a recording of knob moves: it wrote on those tracks.
        self.nav.automation.record.new_song();
        // A chop set up on the old session's kit has nowhere to land.
        self.nav.sampler_chop = None;
        self.chop_bridge = None;
        self.nav.unsaved_track = None;
        // Nor does what was played to its tracks: Space+K keeps nothing
        // from before the open.
        self.nav.capture.clear();
        // The playground's decks stop with the song they belong to, and
        // its circles go with it.
        let mut playground = engine_build::Commands::new();
        self.nav.forget_loop_fx();
        self.nav.playground.clear(&mut playground);
        self.send_built(|out| out.extend(playground));
        // A linked yank names a clip of the song being closed: in the next
        // one it would link a stranger. What was yanked stays, as a copy.
        self.yanked_link = None;
        // Nor does the old song's name for itself, nor its versions' clock.
        self.untitled_stem = None;
        self.versions.new_song(0, None);
        // A plugin that crashes while this song opens must not offer the
        // last song's copy back.
        phosphor_app::plugins::crash::saved_aside(None);

        // The tempo map always goes to the engine, so what it plays is the
        // song just opened whatever it held before. A ruler point held
        // across the open is let go without an undo step: the history has
        // just been cleared with the old song.
        self.held_edit = None;
        self.nav.ruler.held = false;
        self.nav.tempo = Arc::new(tempo);
        self.push_tempo_map();
        // The chord track and key go with the old song; a session that has
        // them puts its own back after this. A song that had neither sends
        // nothing, so a load without chords is the load it always was.
        if self.nav.chords != phosphor_app::chords::ChordTrack::default() {
            self.nav.chords = phosphor_app::chords::ChordTrack::default();
            self.push_chord_map();
        }

        // Remove existing instrument tracks (keep bus tracks)
        // First: tell the audio-thread mixer to drop each instrument track's
        // plugin. Without this, old Box<dyn Plugin> instances stay resident
        // and a new session's MIDI triggers both old and new voices.
        for track in &self.nav.tracks {
            if !track.is_bus() {
                if let Some(mid) = track.mixer_id {
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::RemoveTrack {
                        track_id: mid,
                    });
                    self.disconnect_recorder(mid);
                }
            }
        }
        // The bus strips survive a session load — they are fixtures, not
        // tracks — but what is *in* them belongs to the session that was
        // open, so their chains come off with the tracks.
        for index in 0..self.nav.tracks.len() {
            if self.nav.tracks[index].is_bus() {
                self.clear_chain(index);
            }
        }
        // Now clear the tracks from TUI state, keeping the buses
        self.nav.tracks.retain(crate::state::TrackState::is_bus);
        self.nav.track_anchor = None;
        self.nav.clip_marks.clear();
        self.end_clip_ride();
        self.nav.track_cursor = 0;
        self.nav.track_scroll = 0;
        self.nav.track_selected = false;
        self.nav.clip_view_visible = false;

        // Kill all sound
        self.engine.panic();

        // Drain any in-flight clip snapshots from the old session.
        // The audio thread may have already queued ClipSnapshots for
        // old tracks (finalized recordings, or pending commits from the
        // panic we just requested). If we don't drain, they'll be delivered
        // on the next UI tick — after new-session tracks exist — and either
        // land on the wrong track (track-id collision is unlikely given
        // next_track_id is monotonic, but the invariant shouldn't rely on
        // that) or waste a recording_grace slot in receive_clip_snapshot.
        // Unlike the delete-clip drain, there's nothing to keep-and-replay:
        // every queued snapshot belongs to the old session.
        use crate::debug_log as dbg;
        let mut discarded = 0usize;
        while let Ok(snap) = self.clip_rx.try_recv() {
            dbg::system(&format!(
                "discarded snapshot for track {} during session load",
                snap.track_id,
            ));
            discarded += 1;
        }
        if discarded > 0 {
            dbg::system(&format!("session load: drained {discarded} stale clip snapshot(s)"));
        }
        // Reset recording grace so any late snapshots the audio thread emits
        // after the drain (processing our RemoveTrack / panic on its next
        // callback) don't decrement a grace slot intended for live recording.
        // receive_clip_snapshot gates on `!is_recording && recording_grace == 0`,
        // so zeroing this ensures late old-session snapshots are ignored.
        self.nav.recording_grace = 0;
    }

    /// Name the file the song is — or `None`, a song with no file yet — and
    /// point the recorder at where that song keeps its takes. One door, so
    /// the song's file and its takes' folder cannot disagree.
    pub(crate) fn set_session_path(&mut self, path: Option<std::path::PathBuf>) {
        let moved = self.session_path != path;
        self.session_path = path;
        self.point_recorder_at_song();
        if moved {
            self.note_running();
        }
    }

    /// The rest of a song's transport, after [`App::clear_song`] has given
    /// the engine its map: the count-in, record mode and quantize, the
    /// click, and the loop brace. A session's own, or a new song's
    /// (`SessionTransport::default`) for a MIDI file opened as one — so
    /// nothing of the song that was open is left behind in either.
    pub(crate) fn apply_transport(&mut self, transport: &crate::session::SessionTransport) {
        self.engine.transport.set_count_in_bars(transport.count_in_bars);
        self.nav.record_replace = transport.record_replace;
        self.nav.punch = crate::state::punch::Punch::from_stored(transport.punch);
        self.engine.transport.set_punch(self.nav.punch.is_on());
        self.nav.clip_snap = !transport.snap_off;
        self.nav.lane_grid = transport.lane_grid.as_deref().and_then(crate::state::lane_grid::grid_named);
        self.nav.clip_view.piano_roll.record_quantize = match transport.record_quantize {
            1 => Some(crate::state::GridResolution::ThirtySecond),
            2 => Some(crate::state::GridResolution::Sixteenth),
            3 => Some(crate::state::GridResolution::Eighth),
            _ => None,
        };
        if transport.metronome != self.engine.transport.is_metronome_on() {
            self.engine.transport.toggle_metronome();
        }
        let (ls, le) = transport.loop_ticks();
        self.nav.loop_editor.set_region(ls, le);
        self.nav.loop_editor.enabled = transport.loop_enabled;
        self.sync_loop_to_transport();
    }

    /// Space+O's answer, from the list or the typed path: open it — after
    /// asking, when the song has changed since it was last saved or
    /// opened, since opening another throws those changes away.
    pub(crate) fn request_open(&mut self, path: &str) {
        // A saved version is gone back to, never opened as a song of its
        // own: the same question and the same road as Space+U's list.
        let found = phosphor_app::paths::find_session(std::path::Path::new(path));
        if phosphor_app::versions::home_of(&found).is_some() {
            return self.ask_restore(found);
        }
        if self.nav.undo_stack.is_changed() {
            self.pending_open = Some(path.to_string());
            self.nav.confirm_modal.show(ConfirmKind::OpenOverChanges, "Unsaved changes \u{2014} open anyway?  y/n");
            return;
        }
        self.do_load(path);
    }

    /// Every way out — Ctrl+C, `q` — comes here: quit, after asking when
    /// the song has changed since it was last saved or opened. A second
    /// Ctrl+C at the question is the yes, the way a terminal program's
    /// second Ctrl+C always is.
    pub(crate) fn request_quit(&mut self) {
        let asking = self.nav.confirm_modal.open && self.nav.confirm_modal.kind == ConfirmKind::QuitOverChanges;
        if self.nav.undo_stack.is_changed() && !asking {
            self.nav.confirm_modal.show(ConfirmKind::QuitOverChanges, "Unsaved changes \u{2014} quit anyway?  y/n");
            return;
        }
        self.nav.confirm_modal.close();
        self.quit_past_changes();
    }

    /// Ctrl+C with nothing to copy. It is asked even of a saved song: the
    /// key copies now, and a quit nobody meant is the one thing it must
    /// not do. A second Ctrl+C at the question is the yes.
    pub(crate) fn ask_quit(&mut self) {
        if self.nav.undo_stack.is_changed() {
            return self.request_quit();
        }
        self.nav.confirm_modal.show(ConfirmKind::Quit, "Quit Phosphor?  y/n");
    }

    /// Quit, the changes let go — but kept as a version first, so a yes
    /// that meant no is one Space+U away from undone.
    pub(crate) fn quit_past_changes(&mut self) {
        if self.nav.undo_stack.is_changed() {
            self.keep_version(phosphor_app::versions::Reason::Discarded);
        }
        self.running = false;
    }

    /// The unsaved-changes question, answered yes: the changes are kept as
    /// a version, and the other song opens.
    pub(crate) fn open_past_changes(&mut self) {
        if let Some(path) = self.pending_open.take() {
            self.keep_version(phosphor_app::versions::Reason::Discarded);
            self.do_load(&path);
        }
    }

    pub(crate) fn do_load(&mut self, path_str: &str) {
        // A relative path is tried against the working directory first, which
        // is where it has always resolved, and then against the application
        // directory — so `sessions/take3.phos` still opens once the player
        // stops launching from a checkout. Saving does not do this: a write
        // goes exactly where it was typed. See `phosphor_app::paths`.
        let path = phosphor_app::paths::find_session(std::path::Path::new(path_str));
        if phosphor_app::midi_file::is_midi_path(&path) {
            return self.open_midi_song(&path);
        }

        // Parse before anything is touched. A file that will not open must
        // cost nothing — and the old order made it cost the sampler: source
        // mode was abandoned before the parse, the parse failed, and nothing
        // gave the plugin slot back, leaving the whole kit silent with a
        // normal-looking pad map on the screen. Reading the file mutates no
        // state, so doing it first closes that door without reopening the
        // corruption one — the transport still stops before any state moves.
        let parsed = match crate::session::load(&path) {
            Ok(s) => s,
            Err(e) => {
                self.status_message = Some((
                    format!("open failed: {e}"),
                    std::time::Instant::now(),
                ));
                return;
            }
        };
        self.open_session(&path, parsed);
    }

    /// The song read from the file at `path`, put on the screen and into
    /// the engine in place of the one that was open. Shared by an open and
    /// a saved version gone back to, which then renames it.
    pub(crate) fn open_session(&mut self, path: &std::path::Path, parsed: crate::session::SessionFile) {
        // Everything the old song had goes, in one place shared with
        // opening a MIDI file as a new song — see [`App::clear_song`].
        self.clear_song(parsed.transport.tempo_map());

        // Where the file is, for the sample paths it names: a take's path
        // is relative to the session it belongs to, so the project can be
        // moved as a directory.
        let session_dir = phosphor_app::session_load::session_dir(path);

        let session = parsed;

        self.apply_transport(&session.transport);
        if !session.chords.is_empty() || session.key.is_some() {
            self.nav.chords = phosphor_app::chords::ChordTrack::from_saved(&session.chords, session.key.as_ref());
            self.push_chord_map();
        }
        // How this song was last exported, and under what name.
        self.nav.export.settings = session.export.clone().unwrap_or_default();

        // Version 1 stored every selector — the kit, the patch, the cartridge
        // — as the fraction of the knob's travel it sat at, and a fraction
        // only names a patch while the bank is the size it was when the
        // fraction was written. Two banks have changed size since, so a
        // version 1 session can open on the wrong instrument and look
        // perfectly reasonable doing it. It is still loaded, because the
        // fraction is the only evidence of what the player chose and it is
        // right whenever the bank has not moved — but it is not loaded
        // quietly. See `crate::session::FORMAT_VERSION`.
        //
        // Reading the tracks out of the file is the half of a load that
        // needs no engine, shared with the headless export — see
        // `phosphor_app::session_load`.
        let restored = phosphor_app::session_load::restore(&session, &session_dir);
        let legacy_selectors = restored.legacy_selectors;
        let clamped_selectors = restored.clamped_selectors;
        let retired = phosphor_app::discrete::retired_note(&restored.retired_kits);
        let missing_samples = restored.missing_samples;
        let missing_tables = restored.missing_tables;
        let unknown = restored.unknown;
        let restored_frozen_missing = restored.missing_frozen;
        let cut_short = restored.cut_short_words();
        // The mixer id each saved track ended up with, in the file's own
        // order. Sidechain keys are stored as a position in that list, so
        // this is what turns them back into the identity the audio thread
        // addresses.
        let mut created_ids: Vec<Option<usize>> = Vec::with_capacity(restored.tracks.len());

        // Recreate tracks from session: a fresh live track each, the saved
        // content laid over it, and the whole of it told to the engine. A
        // track whose instrument this build cannot make is made all the same
        // — silent, in its place — so nothing in the song is lost.
        for saved in &restored.tracks {
            if !self.create_track_like(saved) {
                created_ids.push(None);
                continue;
            }
            let track_idx = self.nav.track_cursor;
            created_ids.push(self.nav.tracks.get(track_idx).and_then(|t| t.mixer_id));
            if let Some(track) = self.nav.tracks.get_mut(track_idx) {
                track.adopt(saved);
            }
            self.install_track(track_idx);
        }

        // ── Sidechain keys ──
        //
        // Last, and in a pass of their own: a key names another track, and
        // until every track exists there is nothing to name.
        // Each on its own slot, its track's name remembered so a key whose
        // track is deleted later in this session can still say which one.
        for key in phosphor_app::session_load::resolve_keys(&session, &created_ids) {
            phosphor_app::sidechain::put_key(&mut self.nav.tracks, key.track_id, key.slot, key.key_id, key.pad);
        }
        self.send_built(|out| engine_build::keys(&self.nav.tracks, out));
        // ...and each wingman's source, on the same terms.
        for (track_id, source_id) in phosphor_app::session_load::resolve_wingmen(&session, &created_ids) {
            let source = self.nav.tracks.iter().position(|t| t.mixer_id == Some(source_id)).and_then(|i| phosphor_app::wingman::sources::source_of(&self.nav.tracks, i));
            let Some(track) = self.nav.tracks.iter_mut().find(|t| t.mixer_id == Some(track_id)) else { continue };
            if let Some(slot) = phosphor_app::wingman::sources::wingman_slot(track) {
                track.midi_fx[slot].source = source;
            }
        }

        // ── Groups ──
        //
        // Each above the first of its tracks, which come right after it.
        // Bottom-up, so putting one in never moves the rows of the next.
        let mut groups = phosphor_app::session_load::groups(&session, &created_ids);
        groups.sort_by_key(|(_, held)| std::cmp::Reverse(self.nav.tracks.iter().position(|t| t.mixer_id == held.first().copied())));
        for (strip, held) in groups {
            let rows: Vec<usize> = held.iter().filter_map(|id| self.nav.tracks.iter().position(|t| t.mixer_id == Some(*id))).collect();
            if let (Some(&first), Some(&last)) = (rows.iter().min(), rows.iter().max()) {
                self.build_group(strip, (first, last));
            }
        }
        self.nav.track_cursor = 0;
        self.nav.track_scroll = 0;
        // Making the tracks pointed the clip view at whichever was made
        // last; the cursor is on the first row. So the first row is selected
        // the way Enter selects it — its panel, its notes in view, the
        // keyboard routed to it — with the keys left in the tracks pane; on
        // a bus or a group the view is shut and the keyboard is on no hidden
        // track. Left as it was, a sampler made last kept the keys in its
        // pad map under a synth's header, the mode tag saying PADS and the
        // keyboard playing the sampler. The old target is dropped first so
        // the roll frames this song's clip, not the last song's place.
        self.nav.track_selected = self.nav.current_track().is_some_and(|t| t.is_live());
        self.nav.clip_view_target = None;
        self.nav.show_current_track_controls();
        self.nav.focused_pane = Pane::Tracks;

        // ── Frozen tracks ──
        //
        // Their audio was read with the tracks; the engine is told once
        // every track exists, and a freeze whose file was not found plays
        // live and is said below.
        self.engine_frozen.clear();
        self.sync_frozen();

        // ── The buses ──
        self.restore_buses(session.buses.as_ref());

        // ── The playground ──
        //
        // After the tracks, whose ids its track circles name; its files
        // are read off this thread and land a frame or more later.
        let mut playground = engine_build::Commands::new();
        let song_bpm = self.nav.tempo.base_bpm();
        self.nav.forget_loop_fx();
        self.nav.playground.restore(session.playground.as_ref(), (&session_dir, &created_ids), song_bpm, &mut playground);
        self.send_built(|out| out.extend(playground));

        // Clean up any phantom/duplicate clips
        self.sync_dedup_to_audio();
        // The song's delay compensation goes with the song, not a frame
        // later: from its first block it plays in time.
        self.sync_compensation();

        self.set_session_path(Some(path.to_path_buf()));
        self.open_input_if_armed();
        let howl = self.guard_monitoring();
        // Both notes are about the same thing — a patch that may not be the
        // one the session named — and the bottom bar is the only place the
        // player would ever find that out.
        let note = if unknown > 0 {
            // A whole instrument or effect this build cannot play is the
            // loudest news of all: the song does not sound as it was made.
            " (some of it needs a newer Phosphor — kept in red, silent)"
        } else if restored_frozen_missing > 0 {
            " (frozen audio missing — those tracks play live; F freezes them again)"
        } else if missing_samples > 0 {
            // The most actionable problem wins the one line there is: a
            // pad with no sound behind it is louder news than a renamed
            // patch.
            " (sound file(s) missing — kept in place, paths in the log)"
        } else if missing_tables > 0 {
            " (wavetable(s) missing — USER: in red, playing Basic Shapes; i imports one again)"
        } else if retired.is_some() {
            // Said on a line of its own, below: which kit, and what plays
            // its part now, is more use than "check each track's patch".
            ""
        } else if legacy_selectors {
            " (older format: check each track's patch)"
        } else if clamped_selectors > 0 {
            " (a patch it names is no longer in the bank)"
        } else {
            ""
        };
        if !note.is_empty() {
            crate::debug_log::system(&format!("session load:{note}"));
        }
        let howl = howl.map(|reason| format!(" \u{b7} {reason}")).unwrap_or_default();
        // A retired kit, with nothing louder to say, has the whole line:
        // that the song opened is plain from the screen, and which kit went
        // where is what the player needs, inside a 60-column terminal.
        let line = match (cut_short, retired) {
            // A recording that plays shorter than it was made has the whole
            // line when nothing louder is wrong: it used to show red, and a
            // quiet difference is one a player would never find.
            (Some(cut), _) if note.is_empty() => {
                crate::debug_log::system(&format!("session load: {cut}"));
                format!("{cut}{howl}")
            }
            (_, Some(retired)) if note.is_empty() => {
                crate::debug_log::system(&format!("session load: {retired}"));
                format!("{retired}{howl}")
            }
            _ => format!("opened: {}", where_it_went_saying(path, &format!("{note}{howl}"))),
        };
        self.status_message = Some((line, std::time::Instant::now()));
    }
}
