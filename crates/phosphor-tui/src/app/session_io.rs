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
    match (path.file_name(), path.parent()) {
        (Some(name), Some(dir)) if !dir.as_os_str().is_empty() => {
            format!("{} \u{00b7} in {}", name.to_string_lossy(), dir.display())
        }
        _ => path.display().to_string(),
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
        // A bare name is a name and goes where the sessions go; anything
        // with a separator in it is a path and is written exactly there.
        // The picker's answer is already a whole path, and the prompt behind
        // `/` asks for the first of those — see
        // `phosphor_app::paths::save_target` — so that the picker, which
        // only lists one folder, can find what the save wrote.
        let path = phosphor_app::paths::save_target_in(path_str, &self.projects_dir());
        let path = phosphor_app::paths::with_session_extension(path);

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
                return false;
            }
        }

        match crate::session::save(&path, &self.nav, &self.engine.transport) {
            Ok(()) => {
                self.session_path = Some(path.clone());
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
                false
            }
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
        let mut written = 0usize;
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
        let swept = phosphor_app::sampler::sidecar::prune_takes(
            path,
            self.nav.tracks.iter().filter_map(|t| t.engine_sampler()),
        );
        if swept > 0 {
            crate::debug_log::log(
                "SAMPLER",
                &format!("{swept} unreferenced take(s) swept from the sidecar"),
            );
        }
        Ok(written)
    }

    /// Put the send buses and the master back the way the session left them.
    ///
    /// A session that never touched them says nothing about them, and then
    /// the buses are whatever a new session starts with — which is the
    /// point of `phosphor_app::fx::bus_default_chain`.
    fn restore_buses(&mut self, buses: Option<&crate::session::SessionBuses>) {
        use phosphor_core::project::TrackKind;

        for kind in [TrackKind::SendA, TrackKind::SendB, TrackKind::Master] {
            let Some(index) = self.nav.tracks.iter().position(|t| t.kind == kind) else {
                continue;
            };
            let Some((chain, level, muted)) = phosphor_app::session_load::bus_strip(buses, kind) else {
                continue;
            };
            if let Some(track) = self.nav.tracks.get_mut(index) {
                track.fx_chain = chain;
                track.volume = level;
                track.muted = muted;
                // Level and mute both reach the engine through the strip's
                // own switches, the same road a keypress takes.
                track.sync_to_audio();
            }
            self.install_chain(index);
        }
    }

    pub(crate) fn do_load(&mut self, path_str: &str) {
        // A relative path is tried against the working directory first, which
        // is where it has always resolved, and then against the application
        // directory — so `sessions/take3.phos` still opens once the player
        // stops launching from a checkout. Saving does not do this: a write
        // goes exactly where it was typed. See `phosphor_app::paths`.
        let path = phosphor_app::paths::find_session(std::path::Path::new(path_str));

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

        // Source mode belongs to a track that is about to stop existing,
        // and its plugin slot goes with it. Abandoned before the stop
        // below rather than after it, because a stop ends an armed take —
        // and rendering one onto a pad in the session being closed is work
        // thrown away at best.
        self.abandon_sampler_source();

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
        // the mixer's next callback to commit a final ClipSnapshot (see
        // `commit_recording` in mixer.rs when `!should_record &&
        // track.was_recording`). That snapshot may arrive before or
        // after our clip_rx drain below. The drain catches anything in
        // flight at drain time; `recording_grace = 0` below ensures any
        // straggler that arrives later is dropped by
        // `receive_clip_snapshot`.
        self.stop_playback();
        self.engine.transport.stop_loop_record();
        self.engine.transport.set_position(0);

        // Where the file is, for the sample paths it names: a take's path
        // is relative to the session it belongs to, so the project can be
        // moved as a directory.
        let session_dir = phosphor_app::session_load::session_dir(&path);

        let session = parsed;

        // History does not cross a load. Every step on the stack captured
        // tracks that are about to stop existing; undoing one afterwards
        // would restore a piece of the old session into the new one.
        self.nav.undo_stack.clear();
        // A chop set up on the old session's kit has nowhere to land.
        self.nav.sampler_chop = None;

        // Apply transport settings. The tempo map always goes to the
        // engine, so what it plays is the song just opened whatever it held
        // before. A ruler point held across the open is let go without an
        // undo step: the history is about to be cleared with the old song.
        self.ruler_hold_before = None;
        self.nav.ruler.held = false;
        self.nav.tempo = Arc::new(session.transport.tempo_map());
        self.push_tempo_map();
        self.engine.transport.set_count_in_bars(session.transport.count_in_bars);
        self.nav.record_replace = session.transport.record_replace;
        self.nav.clip_view.piano_roll.record_quantize = match session.transport.record_quantize {
            1 => Some(crate::state::GridResolution::ThirtySecond),
            2 => Some(crate::state::GridResolution::Sixteenth),
            3 => Some(crate::state::GridResolution::Eighth),
            _ => None,
        };
        if session.transport.metronome != self.engine.transport.is_metronome_on() {
            self.engine.transport.toggle_metronome();
        }
        let (ls, le) = session.transport.loop_ticks();
        self.nav.loop_editor.set_region(ls, le);
        // How this song was last exported, and under what name.
        self.nav.export.settings = session.export.clone().unwrap_or_default();
        self.nav.loop_editor.enabled = session.transport.loop_enabled;
        self.sync_loop_to_transport();

        // Remove existing instrument tracks (keep bus tracks)
        // First: tell the audio-thread mixer to drop each instrument track's
        // plugin. Without this, old Box<dyn Plugin> instances stay resident
        // and a new session's MIDI triggers both old and new voices.
        for track in &self.nav.tracks {
            if track.instrument_type.is_some() || track.is_group() {
                if let Some(mid) = track.mixer_id {
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::RemoveTrack {
                        track_id: mid,
                    });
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
        // Now clear instrument tracks from TUI state
        self.nav.tracks.retain(|t| t.instrument_type.is_none() && !t.is_group());
        self.nav.track_anchor = None;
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
        let missing_samples = restored.missing_samples;
        let restored_frozen_missing = restored.missing_frozen;
        // The mixer id each saved track ended up with, in the file's own
        // order and with a hole where a track was skipped. Sidechain keys are
        // stored as a position in that list, so this is what turns them back
        // into the identity the audio thread addresses.
        let mut created_ids: Vec<Option<usize>> = Vec::with_capacity(restored.tracks.len());

        // Recreate tracks from session: a fresh live track each, the saved
        // content laid over it, and the whole of it told to the engine.
        for saved in &restored.tracks {
            let Some((saved, instrument)) =
                saved.as_ref().and_then(|t| Some((t, t.instrument_type?)))
            else {
                created_ids.push(None);
                continue; // skip unknown instruments
            };
            self.create_instrument_track(instrument);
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
        for (track_id, key_id) in phosphor_app::session_load::resolve_keys(&session, &created_ids) {
            let key_name = self
                .nav
                .tracks
                .iter()
                .find(|t| t.mixer_id == Some(key_id))
                .map(|t| t.name.clone());
            if let Some(track) = self.nav.tracks.iter_mut().find(|t| t.mixer_id == Some(track_id)) {
                track.key_source = Some(key_id);
                // Remembered so that a key whose track is deleted later in
                // this session can still say which one it was.
                track.key_source_name = key_name;
            }
        }
        self.send_built(|out| engine_build::keys(&self.nav.tracks, out));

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

        // ── Frozen tracks ──
        //
        // Their audio was read with the tracks; the engine is told once
        // every track exists, and a freeze whose file was not found plays
        // live and is said below.
        self.engine_frozen.clear();
        self.sync_frozen();

        // ── The buses ──
        self.restore_buses(session.buses.as_ref());

        // Clean up any phantom/duplicate clips
        self.sync_dedup_to_audio();

        self.session_path = Some(path.clone());
        // Both notes are about the same thing — a patch that may not be the
        // one the session named — and the bottom bar is the only place the
        // player would ever find that out.
        let note = if restored_frozen_missing > 0 {
            " (frozen audio missing — those tracks play live; F freezes them again)"
        } else if missing_samples > 0 {
            // The most actionable problem wins the one line there is: a
            // pad with no sound behind it is louder news than a renamed
            // patch.
            " (sample file(s) missing — pads kept, paths in the log)"
        } else if legacy_selectors {
            " (older format: check each track's patch)"
        } else if clamped_selectors > 0 {
            " (a patch it names is no longer in the bank)"
        } else {
            ""
        };
        if !note.is_empty() {
            dbg::system(&format!("session load:{note}"));
        }
        self.status_message = Some((
            format!("opened: {}{note}", where_it_went(&path)),
            std::time::Instant::now(),
        ));
    }
}
