//! App methods: tracks.

use super::*;

impl App {

    /// Space+3: the keys to the clip view. A track whose view is shut has it
    /// opened, as Enter on it would; a return, the master or a group opens
    /// onto its rack (see `NavState::open_strip_panel`).
    pub(crate) fn focus_clip_view(&mut self) {
        // Asking for the clip view puts the scope away from its place.
        self.close_scope();
        if !self.nav.clip_view_visible {
            if self.nav.current_track().is_none() {
                return self.flash("no track here \u{00b7} spc+a adds one");
            }
            self.nav.show_current_track_controls();
        }
        self.nav.focus_pane(Pane::ClipView);
    }

    pub(crate) fn handle_space_action(&mut self, action: SpaceAction) {
        // Editing a frozen track's notes or its patch asks to unfreeze it.
        let edits_track =
            matches!(action, SpaceAction::EditMode | SpaceAction::Presets | SpaceAction::Quantize | SpaceAction::Groove);
        if edits_track && self.ask_unfreeze_to_edit(self.nav.track_cursor) {
            return;
        }
        // The song screen's actions show it, from under the playground or
        // the mixer — one room at a time, so the mixer puts the playground
        // away as it comes up.
        if !action.keeps_playground() {
            if action == SpaceAction::Mixer {
                self.nav.leave_playground();
            } else {
                self.nav.leave_rooms();
            }
        }
        // The two lists of the song's past hold the keys while they are up;
        // anything but the transport opens something that wants them
        // instead — the other list included.
        if !action.leaves_lists_open() {
            if action != SpaceAction::UndoHistory {
                self.nav.history.close();
            }
            if action != SpaceAction::Versions {
                self.nav.versions.close();
            }
            // ...and so does the computer keyboard, whose letters are what
            // opens next's. A pane jump only moves where the keys look.
            if !matches!(action, SpaceAction::ComputerKeys | SpaceAction::FocusClipView) {
                self.leave_computer_keys();
            }
        }
        match action {
            SpaceAction::ComputerKeys => self.enter_computer_keys(),
            SpaceAction::Stop => {
                use crate::debug_log as dbg;
                dbg::system("stop → return to bar 1");
                self.stop_playback();
                self.engine.transport.stop();
                self.status_message = Some((
                    "stopped · back to bar 1".to_string(),
                    std::time::Instant::now(),
                ));
                self.log_transport_state();
            }
            SpaceAction::PlayPause => {
                self.toggle_play_pause();
            }
            SpaceAction::ToggleRecord => self.toggle_record_switch(),
            SpaceAction::KeepPlayed => self.capture_midi(),
            SpaceAction::ToggleLoop => {
                use crate::debug_log as dbg;
                dbg::user("Space+l → focus loop editor");
                self.nav.loop_editor.focus();
            }
            SpaceAction::ToggleMetronome => self.toggle_metronome(),
            SpaceAction::CountIn => self.step_count_in(true),
            SpaceAction::Punch => self.step_punch(true),
            SpaceAction::Panic => {
                self.panic_everything();
                self.nav.live_keys.clear();
                tracing::info!("PANIC: all sound killed");
            }
            SpaceAction::AddInstrument => {
                self.nav.instrument_modal.open_for_track();
            }
            SpaceAction::Save => {
                // Save As, always: the list, the folder and the name line,
                // even when the session already has a path. Ctrl+S is the
                // one that writes straight back without asking — two keys,
                // two jobs, and this is the one for saving a copy or moving
                // a song into another folder.
                self.open_save_picker();
            }
            SpaceAction::Open => {
                // The list rather than the field: a player who has just
                // saved `myjam` should not have to remember where this
                // application keeps sessions in order to open it again.
                // `/` inside it is still the typed path.
                self.open_session_picker();
            }
            SpaceAction::Import => self.open_import_picker(),
            SpaceAction::Delete => {
                self.handle_delete_request();
            }
            SpaceAction::CycleTheme => {
                crate::theme::next_theme();
                self.status_message = Some((
                    format!("theme: {}", crate::theme::theme_name()),
                    std::time::Instant::now(),
                ));
            }
            SpaceAction::EditMode => {
                self.enter_edit_mode();
            }
            SpaceAction::ToggleMouse => self.toggle_mouse(),
            SpaceAction::ToggleSnap => self.toggle_clip_snap(),
            SpaceAction::LaneGrid => self.open_grid_menu_here(),
            SpaceAction::ContextMenu => self.open_menu_here(),
            SpaceAction::ReenableAutomation => self.reenable_all_lanes(),
            SpaceAction::WriteAutomation => self.toggle_write_arm(),
            SpaceAction::WriteMode => self.flip_write_mode(),
            SpaceAction::Scope => self.toggle_scope(),
            SpaceAction::Motion => self.step_motion(),
            SpaceAction::Tour => self.start_tour_from_help(),
            SpaceAction::Presets => {
                self.open_preset_browser();
            }
            SpaceAction::Favourites => self.open_favourites(),
            SpaceAction::Library => self.open_library(""),
            SpaceAction::Fingers => {
                self.open_practice();
            }
            SpaceAction::Playground => self.toggle_playground(),
            SpaceAction::MidiMap => self.open_midi_map(),
            SpaceAction::Export => self.open_export_panel(),
            SpaceAction::Bounce => self.bounce_key(false),
            SpaceAction::AutoChop => self.auto_chop(),
            SpaceAction::AudioSetup => self.open_audio_setup(),
            SpaceAction::Ruler => self.toggle_ruler(),
            SpaceAction::Versions => self.open_versions(),
            SpaceAction::UndoHistory => self.toggle_history(),
            SpaceAction::FocusClipView => self.focus_clip_view(),
            SpaceAction::Mixer => self.toggle_mixer(),
            SpaceAction::Quantize => {
                if self.nav.clip_view_target.is_some() {
                    // On the grid the roll shows; the rest as last set.
                    let grid = phosphor_app::note_tools::Quantize::of_grid(self.nav.clip_view.piano_roll.grid).grid;
                    self.nav.card_settings.quantize.grid = grid;
                    self.open_card(phosphor_app::state::note_card::Card::Quantize);
                } else {
                    self.status_message = Some(("no clip selected".into(), std::time::Instant::now()));
                }
            }
            SpaceAction::Groove => {
                if self.nav.clip_view_target.is_some() {
                    self.open_card(phosphor_app::state::note_card::Card::Groove);
                } else {
                    self.flash("open a clip in the piano roll first");
                }
            }
            // From the clip view, the clip it shows; from anywhere else,
            // what `"` on the tracks pane would open.
            SpaceAction::Pattern => match self.nav.clip_view_target.filter(|_| self.nav.focused_pane == Pane::ClipView) {
                Some((t, c)) => self.open_pattern_field(t, Some(c)),
                None => self.pattern_key(),
            },
        }
    }
    /// Move the selected track's fader one press and report where it landed.
    ///
    /// The fader is the only makeup gain in the application, so where it is
    /// sitting is worth saying out loud: the header cell has three characters
    /// and rounds to the nearest dB, which is fine for reading at a glance
    /// and not enough to tell an old song's 0.75 (−2.5 dB) from −2 dB.
    pub(crate) fn step_fader(&mut self, steps: i32) {
        use crate::debug_log as dbg;

        let Some(volume) = self.nav.adjust_volume(steps) else { return };
        let external = self.nav.current_track().is_some_and(|t| t.external_out().is_some());
        let text = if external {
            phosphor_app::midi_out::fader_words(volume)
        } else if volume <= 0.0 {
            "fader: silent".to_string()
        } else {
            format!("fader: {:+.1} dB", 20.0 * volume.log10())
        };
        dbg::system(&text);
        self.status_message = Some((text, std::time::Instant::now()));
    }

    /// Create an instrument track in both the audio mixer and the TUI.
    ///
    /// The step sequencer is a choice in this menu but not an instrument: it
    /// makes an ordinary instrument track carrying its default child, with a
    /// pattern player in front of it. See [`phosphor_app::sequencer`].
    ///
    /// The tests' door: the player's adds go through `add_instrument_track`,
    /// which builds with [`App::create_instrument_track_with`] so a preset
    /// can hand a plugin its state as it is made.
    #[cfg(test)]
    pub(crate) fn create_instrument_track(&mut self, instrument: InstrumentType) {
        self.create_instrument_track_with(instrument, None);
    }

    /// [`App::create_instrument_track`], with a plugin built from the saved
    /// state in `plugin` — a track coming back from a session or an undo.
    /// Built once, here: a plugin is slow to make, and making one at its
    /// defaults only to throw it away for the saved one is a second chance
    /// for it to crash.
    pub(crate) fn create_instrument_track_with(
        &mut self,
        instrument: InstrumentType,
        plugin: Option<&phosphor_app::plugins::PluginSlot>,
    ) {
        use crate::debug_log as dbg;
        let sequencer = instrument.is_sequencer();
        let instrument = if sequencer {
            phosphor_app::sequencer::DEFAULT_CHILD
        } else {
            instrument
        };
        let track_id = self.next_track_id;
        self.next_track_id += 1;
        dbg::system(&format!("create_instrument_track: id={track_id} type={:?}", instrument));

        // Create shared handle
        let handle = Arc::new(TrackHandle::new(track_id, TrackKind::Instrument));
        handle.config.armed.store(true, Ordering::Relaxed);

        // The strip and its instrument, on the audio side.
        let key = self.send_built(|out| engine_build::head(track_id, handle.clone(), Some(instrument), plugin, out));
        dbg::system("  AddTrack + SetInstrument sent");

        // Add to TUI track list with the handle wired in
        self.nav.add_instrument_track(instrument, track_id, handle);
        // Nothing has told the new plugin a panel: its panel is what it
        // holds.
        if let Some(track) = self.nav.tracks.get_mut(self.nav.track_cursor) {
            phosphor_app::plugins::build::attach_instrument(track, key, false);
        }
        dbg::system(&format!("  track added to TUI, params_len={}", self.nav.tracks[self.nav.track_cursor].synth_params.len()));

        if sequencer {
            let state = phosphor_app::sequencer::SequencerState::new(instrument);
            for sync in self.nav.attach_sequencer(state) {
                let _ = self.engine.shared.mixer_command_tx.send(sync.command());
            }
            if let Some(track) = self.nav.current_track_mut() {
                track.name = "seq".into();
            }
            // Opened on its grid rather than on the child's panel: the
            // sequencer only became one after the track was made, and the
            // tab that was chosen then was chosen for a track without one.
            self.nav.show_current_track_controls();
            dbg::system("  sequencer attached");
        }
    }

    /// Create an audio track in both the audio mixer and the TUI: a strip
    /// with nothing in its slot, armed and ready to record.
    pub(crate) fn create_audio_track(&mut self) {
        let track_id = self.next_track_id;
        self.next_track_id += 1;
        crate::debug_log::system(&format!("create_audio_track: id={track_id}"));
        let handle = Arc::new(TrackHandle::new(track_id, TrackKind::Audio));
        handle.config.armed.store(true, Ordering::Relaxed);
        self.send_built(|out| engine_build::head(track_id, handle.clone(), None, None, out));
        self.connect_recorder(track_id);
        self.nav.add_audio_track(track_id, handle);
    }

    /// A fresh live track of the same kind as `saved` — the same instrument,
    /// or an audio track — for a rebuild to lay `saved` over. Answers
    /// whether one was made: an instrument this build does not have is not.
    pub(crate) fn create_track_like(&mut self, saved: &crate::state::TrackState) -> bool {
        match (saved.kind, saved.instrument_type) {
            (TrackKind::Audio, _) => self.create_audio_track(),
            (_, Some(instrument)) => self.create_instrument_track_with(instrument, saved.plugin.as_ref()),
            (_, None) => return false,
        }
        true
    }

    /// Apply a rename typed into the input modal, as one undo step. Names
    /// are trimmed and capped to the width a strip can draw.
    pub(crate) fn do_rename_track(&mut self, name: &str) {
        let name: String = name.trim().chars().take(crate::state::TrackState::NAME_CHARS).collect();
        let track_idx = self.nav.track_cursor;
        // A return named nothing is called by what is in it again.
        let returns = self.nav.tracks.get(track_idx).is_some_and(|t| t.return_slot().is_some());
        if name.is_empty() && !returns {
            return;
        }
        if self.nav.tracks.get(track_idx).is_none() {
            return;
        }
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackName { track_idx },
        );
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            track.name = name.clone();
        }
        self.nav.commit_undo(before, "rename track");
        let what = if returns { "return" } else { "track" };
        self.flash(format!("{what} renamed \u{00b7} '{}'", self.nav.strip_name(track_idx)));
    }

    /// Duplicate the track under the cursor — instrument, whole panel,
    /// effects, mix position, clips, sequencer and all — directly below it.
    /// The layering gesture's other half: double the part, then swap the
    /// copy's patch or instrument until it is its own voice. One undo step.
    pub(crate) fn duplicate_current_track(&mut self) {
        use crate::state::undo::StateSlice;
        let src_idx = self.nav.track_cursor;
        // A copy of a finished write, never one still being written.
        self.nav.end_writes_on_tracks(&[src_idx]);
        let Some(src) = self.nav.tracks.get_mut(src_idx) else { return };
        if !src.is_live() {
            self.flash("only instrument and audio tracks duplicate");
            return;
        }
        // The copy's plugins are built from the original's as they sound now.
        src.refresh_plugins();
        let mut saved = src.clone();
        // A short name, like every track name here; the copy says it is one.
        saved.name = format!("{}2", saved.name.chars().take(4).collect::<String>());
        // The copy must not steal the original's audio identity or double
        // its record arm; materialize gives it fresh ones.
        saved.armed = false;
        // A copy of the part to make its own voice: its clips are its own.
        saved.clips.iter_mut().for_each(|c| c.link = None);

        let dest = src_idx + 1;
        self.materialize_track(dest, &saved);
        let Some(created) = self.nav.tracks.get(dest) else { return };
        self.nav.push_undo_step(
            StateSlice::Track { track_idx: dest, track: None },
            StateSlice::Track { track_idx: dest, track: Some(Box::new(created.clone())) },
            "duplicate track",
        );
        self.flash(format!("track duplicated \u{00b7} '{}'", self.nav.tracks[dest].name));
    }

    /// Take a track out of the session — the UI row, the audio
    /// track, the cursor and clip view that pointed at it. One removal,
    /// shared by delete and by undo/redo, which are the same act reached
    /// from different keys.
    pub(crate) fn remove_track(&mut self, idx: usize) {
        if self.remove_track_quietly(idx) {
            self.engine.panic();
        }
    }

    /// [`App::remove_track`] without the panic that silences every other
    /// track: for a track nothing has played through yet — the sampler a
    /// chop made, let go of. Answers whether a track went.
    pub(crate) fn remove_track_quietly(&mut self, idx: usize) -> bool {
        use crate::debug_log as dbg;
        if idx >= self.nav.tracks.len() {
            return false;
        }
        // The bus strips are furniture, not tracks; nothing removes them.
        if self.nav.tracks[idx].is_bus() {
            return false;
        }
        if let Some(mid) = self.nav.tracks[idx].mixer_id {
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::RemoveTrack {
                track_id: mid,
            });
            self.disconnect_recorder(mid);
            dbg::system(&format!("removed track: mixer_id={}", mid));
            // A wingman lighting it keeps the name it goes by now, renamed
            // or not: what its panel says is missing, and what an undo that
            // brings it back finds it by.
            let name = self.nav.tracks[idx].name.clone();
            for slot in self.nav.tracks.iter_mut().flat_map(|t| t.midi_fx.iter_mut()) {
                if let Some(source) = slot.source.as_mut().filter(|s| s.id == mid) {
                    source.name.clone_from(&name);
                }
            }
        }
        self.nav.tracks.remove(idx);
        if self.nav.track_cursor >= self.nav.tracks.len() && self.nav.track_cursor > 0 {
            self.nav.track_cursor -= 1;
        }
        self.nav.track_selected = false;
        self.nav.clip_view_visible = false;
        self.nav.clip_view_target = None;
        // Undo can remove a track from modes the delete flow never reaches —
        // a locked fader, an open panel, edit mode. Every lock that pointed
        // into this track releases, or the keys keep routing to a ghost.
        self.nav.element_locked = false;
        self.nav.clip_view.sequencer.locked = false;
        self.nav.clip_view.fx.locked = false;
        self.nav.clip_view.piano_roll.edit_mode = false;
        self.nav.clip_view.piano_roll.highlight_locked = false;
        true
    }

    /// Apply one sequencer edit to the track under the cursor, and send the
    /// audio thread whatever the edit made stale.
    ///
    /// Every key, menu item and controller message that touches a sequencer
    /// comes through here — see [`phosphor_app::sequencer::ops`] for why
    /// there is exactly one way in.
    ///
    /// The step grid's keys are the only caller with a keyboard behind them;
    /// the tests in `test_sequencer` drive the same route.
    pub(crate) fn sequencer_op(&mut self, op: phosphor_app::sequencer::ops::SeqOp) {
        use crate::state::undo::{UndoGesture, UndoScope};
        // A frozen track's patterns are in its frozen audio — a switch as
        // much as an edit; only the cursor moves without asking.
        if !op.only_moves() && self.ask_unfreeze_to_edit(self.nav.track_cursor) {
            return;
        }
        // Content ops land on the undo stack; cursor moves and the
        // performance controls never do — see `SeqOp::edits_content`. The
        // knob-like ops fold per sweep, so thirty presses on the swing are
        // one press of `u`. A child swap is bigger than the sequencer's own
        // scope — it replaces the instrument and its whole panel — so it is
        // captured whole under a scope of its own.
        let track_idx = self.nav.track_cursor;
        let is_child_swap = matches!(op, phosphor_app::sequencer::ops::SeqOp::SetChild(_));
        let undo_before = if is_child_swap {
            Some(self.nav.undo_checkpoint(UndoScope::SeqChild { track_idx }))
        } else if op.edits_content() {
            Some(self.nav.undo_checkpoint(UndoScope::Sequencer { track_idx }))
        } else {
            None
        };

        let (effect, syncs) = self.nav.sequencer_op(op);
        if effect.child {
            self.reload_child_instrument(track_idx);
            self.say_if_child_needs_its_own_track(track_idx);
        }
        for sync in syncs {
            let _ = self.engine.shared.mixer_command_tx.send(sync.command());
        }

        if let Some(before) = undo_before {
            if is_child_swap {
                // The child knob walks a list; a flick through five
                // instruments is one step back to the one the player left.
                self.nav.commit_undo_coalesced(
                    before,
                    "child instrument",
                    UndoGesture::ChildSwap { track_idx },
                );
            } else if op.is_sweep() {
                use phosphor_app::sequencer::ops::SeqOp;
                let gesture = match op {
                    SeqOp::Euclid { .. } | SeqOp::RotateLane(_) => UndoGesture::SeqLaneShape {
                        track_idx,
                        lane: self
                            .nav
                            .current_track()
                            .and_then(|t| t.sequencer.as_deref())
                            .map_or(0, |s| s.lane_cursor()),
                        rotate: matches!(op, SeqOp::RotateLane(_)),
                    },
                    _ => UndoGesture::Sequencer { track_idx },
                };
                self.nav.commit_undo_coalesced(before, op.undo_label(), gesture);
            } else {
                self.nav.commit_undo(before, op.undo_label());
            }
        }
    }

    /// Say so when a track has been pointed at an instrument that needs a
    /// track of its own.
    ///
    /// The sampler is the only one: the pads, the zones and the trim strip
    /// live on a `SamplerState` that is created when a *track* is made a
    /// sampler, and a sequencer's child is an instrument in the track's
    /// plugin slot rather than a track. So a sequencer driving the sampler
    /// gets an instrument with eighty-eight empty pads and no door to put
    /// sounds on them — the grid runs, the meter moves, and nothing sounds.
    ///
    /// The honest answer for now is words rather than silence: the child
    /// knob is left free to name it — a sequencer that could not even point
    /// at the sampler would be a stranger dead end — and the flash says
    /// where the pads actually live. The `[inst]` panel says the same, for
    /// the player who arrives there instead. Wiring a real pad map onto a
    /// sequencer's child is on the post-ladder backlog.
    pub(crate) fn say_if_child_needs_its_own_track(&mut self, track_index: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        if track.instrument_type != Some(InstrumentType::Sampler) || track.sampler.is_some() {
            return;
        }
        self.flash(
            "the sampler needs its own track for pads \u{00b7} \
             this one plays its two globals and nothing else",
        );
    }

    /// Put a track's child instrument in its plugin slot, with its whole
    /// panel behind it.
    pub(crate) fn reload_child_instrument(&mut self, track_index: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let (Some(instrument), Some(_)) = (track.instrument_type, track.mixer_id) else {
            return;
        };
        let params = track.synth_params.clone();
        self.install_instrument(track_index, instrument, &params);
    }

    /// Build an instrument, put it in a track's plugin slot, and replay a
    /// panel into it.
    ///
    /// The rebuild-in-place recipe, in one place: a fresh plugin starts at
    /// its own defaults and knows nothing about the panel the player has
    /// been turning, so the parameters follow it across. Every caller that
    /// swaps what a track is playing goes through here — the sequencer's
    /// child knob, and the sampler's source mode, which borrows the slot
    /// for as long as it takes to record a pad.
    pub(crate) fn install_instrument(
        &mut self,
        track_index: usize,
        instrument: InstrumentType,
        params: &[f32],
    ) {
        let Some(track_id) = self.nav.tracks.get(track_index).and_then(|t| t.mixer_id) else {
            return;
        };
        // A fresh plugin holds no user kit, whatever the old one held, and
        // a fresh wavetable synth its own defaults' tables.
        self.forget_engine_kit(track_id);
        self.forget_engine_tables(track_id);
        let track = &self.nav.tracks[track_index];
        self.send_built(|out| {
            out.push(MixerCommand::SetInstrument { track_id, instrument: build_plugin(instrument) });
            engine_build::params(track_id, params, out);
            phosphor_app::lfo::after_instrument(track, instrument, out);
        });
        // The engine let go of the lanes on the old instrument's controls.
        self.resend_automation(track_index);
    }

    /// The panic key: every sound off, the playground's decks included. The
    /// engine's panic alone is also what a stop of the song raises, and
    /// that spares the decks, which play on while the song is stopped.
    pub(crate) fn panic_everything(&mut self) {
        let mut playground = engine_build::Commands::new();
        self.nav.playground.stop_all(&mut playground);
        self.send_built(|out| out.extend(playground));
        // Ahead of the engine's own panic, which drains it first.
        self.midi_out_panic();
        self.engine.panic();
    }

    /// Build with [`engine_build`] and hand the audio thread the result, in
    /// order — answering whatever the build had to say back. The order is
    /// load-bearing: a loop's chain is staged by the command just before its
    /// launch and the mixer drops it at any other command between them (see
    /// `phosphor_core::mixer::playground::LoopFx::Stage`), so nothing may
    /// be slipped in between the commands of one build.
    pub(crate) fn send_built<R>(&self, build: impl FnOnce(&mut engine_build::Commands) -> R) -> R {
        let mut commands = engine_build::Commands::new();
        let answer = build(&mut commands);
        let tx = &self.engine.shared.mixer_command_tx;
        for command in commands {
            // A track's strip, an instrument, an effect are built and
            // started here and sent ready: installing one is then a move on
            // the audio thread, never an allocation.
            let command = self.track_shape.built(command);
            self.audio_pins.hold(&command);
            let _ = tx.send(command);
        }
        answer
    }

    /// Tell the audio thread everything a track that has just been given a
    /// live identity carries — the whole of [`engine_build::body`] — and
    /// point the mirror at what was built.
    ///
    /// The rebuild every road shares: a session load, an undo bringing a
    /// track back, a duplicate. Each makes a fresh track, lays the saved
    /// content over it (`TrackState::adopt`) and comes here.
    pub(crate) fn install_track(&mut self, track_index: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let map = std::sync::Arc::clone(&self.nav.tempo);
        let built = self.send_built(|out| {
            let built = engine_build::body(track, &map, out);
            // Its fresh clips told the runs of razor pieces they play in.
            if let (true, Some(id)) = (track.is_audio(), track.mixer_id) {
                engine_build::clip_runs(id, &track.clips, &map, out);
            }
            built
        });
        self.adopt_chain(track_index, built);
        // A plugin instrument was built from its saved state, which is the
        // truth: the panel is read back from it, over the saved copy — but
        // for a control an LFO is on, whose state may have been saved in
        // the middle of a swing: that one keeps the player's setting.
        if let Some(track) = self.nav.tracks.get_mut(track_index) {
            let kept = phosphor_app::lfo::bases(track);
            // A control a lane carries likewise: the state holds wherever
            // the lane last set the plugin, and the setting is the player's.
            let lanes_kept = phosphor_app::envelope::bases(track);
            let key = track.plugin.as_ref().and_then(|p| p.live);
            phosphor_app::plugins::build::attach_instrument(track, key, true);
            phosphor_app::lfo::put_bases(track, &kept);
            phosphor_app::envelope::put_bases(track, &lanes_kept);
        }
        // A track coming back frozen — an undo, a duplicate, a load — plays
        // its frozen audio from the start.
        self.sync_frozen();
        // A Drum Rack's user kit and a wavetable synth's tables have just
        // been handed over whole, so the reconcile pass is told so rather
        // than sending them again.
        self.note_kit_in_engine(track_index);
        self.note_tables_in_engine(track_index);
        // The build sent the lanes as drawn; anything overridden is sent
        // again as the follow has it.
        self.resend_automation(track_index);
    }

    // ── Inserts: see `app::inserts` ──

    /// Push a strip's pan, sends and sidechain key to the audio thread.
    pub(crate) fn sync_routing(&self, track_index: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        // A return's routing is its own: its pan, and where it takes its
        // sends from.
        if let Some(slot) = track.return_slot() {
            let _ = self.engine.shared.mixer_command_tx.send(engine_build::return_routing(slot, track));
            return;
        }
        let Some(track_id) = track.mixer_id else { return };
        self.send_built(|out| engine_build::routing(track_id, track, out));
    }

    /// Track `track_index`'s channel EQ to the engine: installed the first
    /// time it leaves flat, its controls after. Only where the EQ changed —
    /// a knob, a switch, an undo, a strip put back — never a pan's press.
    pub(crate) fn sync_eq(&self, track_index: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        self.send_built(|out| engine_build::channel_eq(track, out));
    }

    // ── Delete ──

}

/// The plugin behind an instrument type — [`phosphor_app::instrument`].
///
/// Re-exported here because this is where a track is made, and moved down
/// there because the sampler's offline render needs the same factory and
/// runs inside the application crate.
pub(crate) use phosphor_app::instrument::build_plugin;
