//! NavState methods: track ops.

use super::*;

use phosphor_core::fx::{Effect, FxTarget, SendSlot};

/// What came of asking for an effect.
///
/// The two refusals are values rather than silence on purpose. A chain that
/// is full and an effect that does not exist yet look identical from the
/// player's side — nothing happened — and the status bar is the only place
/// they can be told apart.
pub enum FxAdd {
    /// It went in. The caller sends the effect to the audio thread.
    Added {
        target: FxTarget,
        slot: usize,
        fx_type: FxType,
        effect: Box<dyn Effect>,
    },
    /// Six slots is six slots.
    ChainFull,
    /// This build cannot make one of these yet.
    NotBuilt(FxType),
    /// No strip under the cursor, or one the mixer has never been told about.
    Nothing,
}

impl NavState {

    /// Every track's switches and fader into its handle, and its seat in
    /// the song: the engine's list of tracks is in the order they were
    /// made, and chance's dice follow the song's. Once a frame.
    pub fn sync_tracks_to_audio(&self) {
        for (seat, track) in self.tracks.iter().enumerate() {
            track.sync_to_audio();
            track.take_seat(seat);
        }
    }

    /// Mute is a document property — a muted track stays muted in the
    /// session — so it is undoable. One step per throw, never coalesced.
    pub fn toggle_mute(&mut self) {
        let track_idx = self.track_cursor;
        let before = self.undo_checkpoint(undo::UndoScope::TrackMix { track_idx });
        if let Some(t) = self.current_track_mut() {
            t.muted = !t.muted;
            t.sync_to_audio();
        }
        self.commit_undo(before, "mute");
    }


    /// Solo is audition state — which track the player is listening to, not
    /// what the session says — so it stays off the undo stack, the way a
    /// selection does. Undoing an edit must never un-audition a track.
    pub fn toggle_solo(&mut self) {
        if let Some(t) = self.current_track_mut() {
            t.soloed = !t.soloed;
            t.sync_to_audio();
        }
    }


    pub fn toggle_arm(&mut self) {
        self.toggle_arm_at(self.track_cursor);
    }

    /// Arm or disarm the track at `track_idx`. A group records nothing: it
    /// has nothing to play into.
    pub fn toggle_arm_at(&mut self, track_idx: usize) {
        // Only a track a take can land on arms: a group or a bus holds no
        // clips, so a recording there would have nowhere to go.
        if let Some(t) = self.tracks.get_mut(track_idx).filter(|t| t.is_live()) {
            t.armed = !t.armed;
            t.sync_to_audio();
        }
    }

    /// Move the selected track's fader by `steps` presses, syncing to the
    /// audio thread. Returns the new linear gain, or `None` if there is no
    /// track under the cursor.
    ///
    /// Undoable as a *gesture*: a ride down the fader is one step, however
    /// many presses it took, and `u` puts the fader back where the ride
    /// began. That coalescing is what makes a continuous control worth
    /// having on the stack at all — without it, `u` would walk back one
    /// decibel at a time and nobody would trust it near a mix.
    pub fn adjust_volume(&mut self, steps: i32) -> Option<f32> {
        let track_idx = self.track_cursor;
        let before = self.undo_checkpoint(undo::UndoScope::TrackMix { track_idx });
        let result = self.current_track_mut().map(|t| t.adjust_volume(steps));
        self.commit_undo_coalesced(before, "fader", undo::UndoGesture::Fader { track_idx });
        result
    }


    pub fn digit_input(&mut self, ch: char) {
        if self.focused_pane == Pane::Tracks && self.track_selected {
            self.number_buf.push_digit(ch);
        }
    }


    pub fn tick(&mut self) {
        if let Some(clip_num) = self.number_buf.check_timeout() {
            self.jump_to_clip(clip_num);
        }
    }


    pub fn jump_to_clip(&mut self, clip_number: usize) {
        if let Some(track) = self.current_track() {
            tracing::debug!(
                "jump_to_clip: looking for #{}, track has {} clips: {:?}",
                clip_number, track.clips.len(),
                track.clips.iter().map(|c| (c.number, c.start_tick, c.length_ticks)).collect::<Vec<_>>()
            );
            if let Some(idx) = track.clips.iter().position(|c| c.number == clip_number) {
                self.track_element = TrackElement::Clip(idx);
                self.open_clip_view(self.track_cursor, idx);
                tracing::debug!("jump_to_clip: selected idx={}", idx);
            }
        }
    }


    /// An audio track's input, on to the next of in 1, in 2 and the pair.
    /// Part of the mix, so one undo step a press; answers the new choice.
    pub fn cycle_input(&mut self) -> Option<phosphor_core::audio_input::InputChoice> {
        let track_idx = self.track_cursor;
        if !self.tracks.get(track_idx)?.is_audio() {
            return None;
        }
        let before = self.undo_checkpoint(undo::UndoScope::TrackMix { track_idx });
        let track = self.tracks.get_mut(track_idx)?;
        track.input = track.input.next();
        track.sync_to_audio();
        let input = track.input;
        self.commit_undo(before, "input");
        Some(input)
    }

    /// Whether an armed audio track lets its input through. Audition
    /// state, like solo: saved with the song, never on the undo stack.
    /// Answers the new setting.
    pub fn toggle_monitor(&mut self) -> Option<bool> {
        let track = self.current_track_mut().filter(|t| t.is_audio())?;
        track.monitor = !track.monitor;
        track.sync_to_audio();
        Some(track.monitor)
    }

    pub fn activate_element(&mut self) {
        match self.track_element {
            TrackElement::Mute => self.toggle_mute(),
            TrackElement::Solo => self.toggle_solo(),
            TrackElement::RecordArm => self.toggle_arm(),
            TrackElement::Input => {
                self.cycle_input();
            }
            TrackElement::Fx => self.fx_menu.open_at_top(),
            TrackElement::Volume => {
                // Lock the fader so h/l adjusts it instead of stepping to the
                // next element — the same Enter-to-lock, Esc-to-release shape
                // as a clip and as the transport's BPM field. Only on tracks
                // that have a fader: a bus track's header does not draw one,
                // and locking a control that is not on screen is a dead end.
                if self.current_track().is_some_and(super::TrackState::is_live) {
                    self.element_locked = true;
                }
            }
            // Pan and the two sends lock the same way the fader does. They
            // are on every track that has a signal to route: a bus has no
            // sends of its own, and the master has neither.
            TrackElement::Pan | TrackElement::SendA | TrackElement::SendB => {
                if self.current_track().is_some_and(super::TrackState::is_live) {
                    self.element_locked = true;
                }
            }
            TrackElement::Clip(idx) => {
                self.element_locked = true;
                self.open_clip_view(self.track_cursor, idx);
                self.clip_view.clip_tab = ClipTab::PianoRoll;
                self.clip_view.focus = ClipViewFocus::PianoRoll;
                tracing::debug!(
                    "clip locked: track={} clip={} start={} len={}",
                    self.track_cursor, idx,
                    self.tracks.get(self.track_cursor).and_then(|t| t.clips.get(idx)).map(|c| c.start_tick).unwrap_or(-1),
                    self.tracks.get(self.track_cursor).and_then(|t| t.clips.get(idx)).map(|c| c.length_ticks).unwrap_or(-1),
                );
            }
            _ => {}
        }
    }

    /// Add a new instrument track. Inserts before the send/master tracks.
    /// `handle` is the shared audio-thread handle for this track.
    /// `mixer_id` is the track's ID in the mixer.
    pub fn add_instrument_track(
        &mut self,
        instrument: InstrumentType,
        mixer_id: usize,
        handle: std::sync::Arc<phosphor_core::project::TrackHandle>,
    ) {
        let name: std::borrow::Cow<'static, str> = match instrument {
            // A plugin is called the first word of what it calls itself, cut
            // to the length the built-ins' short names are: `Surge XT` is
            // `surge`, `Diva` is `diva`.
            InstrumentType::Plugin(id) => {
                let name = crate::plugins::name(id).to_lowercase();
                name.split_whitespace().next().unwrap_or("plug").chars().take(5).collect::<String>().into()
            }
            InstrumentType::Synth => "synth".into(),
            InstrumentType::DrumRack => "drums".into(),
            InstrumentType::DX7 => "dx7".into(),
            InstrumentType::Jupiter8 => "jup8".into(),
            InstrumentType::Odyssey => "odyss".into(),
            InstrumentType::Juno60 => "juno".into(),
            InstrumentType::Rhodes => "rhode".into(),
            InstrumentType::Sampler => "smplr".into(),
            InstrumentType::LittlePhatty => "phaty".into(),
            InstrumentType::Prophet6 => "p6".into(),
            InstrumentType::Teo5 => "teo5".into(),
            InstrumentType::Sequencer => "seq".into(),
        };

        let mut track = TrackState::new(&name, 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(instrument);
        track.synth_params = crate::preset::defaults(instrument);
        if instrument == InstrumentType::Sampler {
            track.sampler = Some(Box::new(crate::sampler::SamplerState::new()));
        }
        self.insert_new_track(track, mixer_id, handle);
    }

    /// Add a new audio track, armed, before the send/master tracks.
    pub fn add_audio_track(
        &mut self,
        mixer_id: usize,
        handle: std::sync::Arc<phosphor_core::project::TrackHandle>,
    ) {
        let track = TrackState::new("audio", 0, true, TrackKind::Audio, vec![]);
        self.insert_new_track(track, mixer_id, handle);
    }

    /// Put a new live track in the list, before the buses, wired to its
    /// handle — and select it, with its controls showing.
    fn insert_new_track(
        &mut self,
        mut track: TrackState,
        mixer_id: usize,
        handle: std::sync::Arc<phosphor_core::project::TrackHandle>,
    ) {
        // Find insert position: before sends/master
        let insert_pos = self.tracks.iter().position(TrackState::is_bus).unwrap_or(self.tracks.len());
        track.color_index = TrackState::colour_at(insert_pos);
        track.mixer_id = Some(mixer_id);
        track.handle = Some(handle);
        // Sync the initial armed state to audio
        track.sync_to_audio();
        self.tracks.insert(insert_pos, track);

        // Move cursor to the new track and open clip view with synth controls
        self.track_cursor = insert_pos;
        self.keep_cursor_in_view();

        // Select the track, show synth controls, and route MIDI to it
        self.track_selected = true;
        self.track_element = TrackElement::Label;
        self.show_current_track_controls();
    }


    pub fn open_clip_view(&mut self, track_idx: usize, clip_idx: usize) {
        self.clip_view_visible = true;
        self.clip_view.fx_cursor = 0;
        self.target_clip(track_idx, clip_idx);
        tracing::debug!(
            "open_clip_view: track={} clip={} (notes={})",
            track_idx, clip_idx,
            self.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)).map(|c| c.notes.len()).unwrap_or(0)
        );
    }

    /// Take the effect under the menu cursor and put it in the current
    /// strip's chain.
    ///
    /// Returns what the caller has to do about it: the audio thread's copy of
    /// the chain is the one that makes the sound, and this only updates the
    /// UI's mirror. Everything that can go wrong comes back as a value rather
    /// than as a silently missing slot — a chain that is already full, an
    /// effect this build cannot make yet, a strip the mixer has never heard
    /// of.
    pub fn fx_menu_select(&mut self) -> FxAdd {
        self.fx_menu.open = false;
        let Some(&fx_type) = FxType::ALL.get(self.fx_menu.cursor) else {
            return FxAdd::Nothing;
        };
        self.add_fx(fx_type)
    }

    /// Read every plugin in the song back into the state its slot carries —
    /// see [`TrackState::refresh_plugins`]. Before a save or an export,
    /// which write or rebuild the whole song from those slots.
    pub fn refresh_plugins(&mut self) {
        for track in &mut self.tracks {
            track.refresh_plugins();
        }
    }

    /// The plugins on the selected track: its instrument, when it is one,
    /// and its inserts — what a knob taught a plugin's control can reach.
    #[must_use]
    pub fn plugins_here(&self) -> Vec<crate::plugins::PluginId> {
        let Some(track) = self.current_track() else { return Vec::new() };
        let instrument = track.instrument_type.and_then(InstrumentType::plugin);
        instrument.into_iter().chain(track.fx_chain.iter().filter_map(|slot| slot.fx_type.plugin())).collect()
    }

    /// Put an effect in the current strip's chain at its canonical position.
    pub fn add_fx(&mut self, fx_type: FxType) -> FxAdd {
        let Some(track) = self.current_track() else {
            return FxAdd::Nothing;
        };
        if track.fx_chain.len() >= phosphor_core::fx::MAX_FX_SLOTS {
            return FxAdd::ChainFull;
        }
        let Some(target) = track.fx_target() else {
            return FxAdd::Nothing;
        };
        // A plugin is loaded here, at its defaults, and its live half is
        // what the new slot's mirror reads its controls from.
        let (effect, key) = match fx_type.plugin() {
            Some(id) => {
                let built = crate::plugins::build::effect(id, None);
                match built.key {
                    Some(key) => (built.engine, Some(key)),
                    None => return FxAdd::NotBuilt(fx_type),
                }
            }
            None => match crate::fx::build(fx_type) {
                Some(effect) => (effect, None),
                None => return FxAdd::NotBuilt(fx_type),
            },
        };
        let slot = crate::fx::insert_position(&track.fx_chain, fx_type);
        let params = crate::fx::params_of(effect.as_ref());
        // The meter is taken from the effect that is about to be sent, not
        // from a fresh one: the panel has to be watching the compressor that
        // is in the signal path, not a twin of it.
        let meter = effect.gr_meter();

        if let Some(track) = self.current_track_mut() {
            let mut instance = FxInstance::new(fx_type, params).with_meter(meter);
            // New: nothing has told it a panel, so its panel is what it holds.
            crate::plugins::build::attach_effect(&mut instance, key, false);
            track.fx_chain.insert(slot, instance);
        }
        FxAdd::Added { target, slot, fx_type, effect }
    }


    pub fn active_fx_chain_len(&self) -> usize {
        match self.clip_view.fx_panel_tab {
            FxPanelTab::TrackFx | FxPanelTab::Synth => self
                .current_track()
                .map(|t| (t.midi_fx.len() + t.fx_chain.len()).max(1))
                .unwrap_or(1),
        }
    }

    /// How long the combined rack is — MIDI slots plus audio inserts.
    #[must_use]
    pub fn rack_len(&self) -> usize {
        self.current_track()
            .map(|t| t.midi_fx.len() + t.fx_chain.len())
            .unwrap_or(0)
    }

    /// What the fx cursor points at in the combined rack: the MIDI slots
    /// lead — they lead in the signal too — and the audio inserts follow.
    #[must_use]
    pub fn rack_slot_at(&self, cursor: usize) -> Option<RackSlot> {
        let track = self.current_track()?;
        let midi = track.midi_fx.len();
        if cursor < midi {
            Some(RackSlot::Midi(cursor))
        } else if cursor - midi < track.fx_chain.len() {
            Some(RackSlot::Audio(cursor - midi))
        } else {
            None
        }
    }

    /// Point the piano roll at a clip, framed on its notes.
    ///
    /// The one way to aim the roll. Framing is not optional: a clip written
    /// by a feature — a bounce, a chop's replay — lands wherever its music
    /// is, and a roll left on the octave it last sat on opens onto empty
    /// rows and reads as a clip with nothing in it.
    pub fn target_clip(&mut self, track_idx: usize, clip_idx: usize) {
        self.clip_view_target = Some((track_idx, clip_idx));
        if let Some(clip) = self.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)) {
            let pitches: Vec<u8> = clip.notes.iter().map(|n| n.note).collect();
            self.clip_view.piano_roll.frame_notes(pitches.into_iter());
        }
    }

    /// Keep clip_view_target in sync with the currently selected clip element.
    /// Called every frame as a safety net and after clip-modifying operations.
    pub fn sync_clip_view_target(&mut self) {
        if self.track_selected {
            if let TrackElement::Clip(idx) = self.track_element {
                let track_idx = self.track_cursor;
                if let Some(track) = self.tracks.get(track_idx) {
                    if idx < track.clips.len() {
                        self.clip_view_target = Some((track_idx, idx));
                        self.clip_view_visible = true;
                    }
                }
            }
        }
    }

    /// Remove phantom clips: when two clips overlap at the same start position,
    /// keep the longer one and absorb the shorter one's notes (rescaled).
    /// Returns (mixer_id, removed_clip_index) pairs so the caller can sync audio.
    pub fn dedup_clips(&mut self) -> Vec<(usize, usize)> {
        let ppq = phosphor_core::transport::Transport::PPQ;
        let tolerance = ppq;
        let mut removed = Vec::new();

        for track in &mut self.tracks {
            if track.clips.len() < 2 { continue; }
            // Recordings are not notes to fold together: absorbing one audio
            // clip into another would throw a take away.
            if track.is_audio() { continue; }

            track.clips.sort_by(|a, b| {
                a.start_tick.cmp(&b.start_tick)
                    .then(b.length_ticks.cmp(&a.length_ticks))
            });

            let mut i = 0;
            while i + 1 < track.clips.len() {
                let starts_close = (track.clips[i].start_tick - track.clips[i + 1].start_tick).abs() <= tolerance;
                if starts_close {
                    let shorter_len = track.clips[i + 1].length_ticks;
                    let longer_len = track.clips[i].length_ticks;
                    if longer_len > 0 {
                        // Ticks are ticks in either clip — the notes carry
                        // straight over, no rescaling — once a loop in
                        // either is laid out as what it plays.
                        track.clips[i].unroll();
                        track.clips[i + 1].unroll();
                        let absorbed: Vec<_> = track.clips[i + 1].notes.clone();
                        track.clips[i].notes.extend(absorbed);
                        // Music its copies do not have: its own now.
                        track.clips[i].link = None;
                    }
                    tracing::debug!(
                        "dedup: absorbed clip #{} (len={}) into clip #{} (len={}) on '{}'",
                        track.clips[i + 1].number, shorter_len,
                        track.clips[i].number, longer_len, track.name
                    );
                    // Record the removal for audio thread sync
                    if let Some(mid) = track.mixer_id {
                        removed.push((mid, i + 1));
                    }
                    track.clips.remove(i + 1);
                } else {
                    i += 1;
                }
            }

            for (idx, clip) in track.clips.iter_mut().enumerate() {
                clip.number = idx + 1;
            }
        }
        removed
    }

    // ── Accessors ──

    /// Keep the selection and the clip view inside a track's clip list after
    /// the list has changed length underneath them — an absorbed recording,
    /// an undone paste, a redone delete. One rule for every caller: point at
    /// the last clip when the pointed-at one is gone, and at nothing when
    /// they all are.
    pub fn clamp_clip_selection(&mut self, track_idx: usize) {
        let num_clips = self.tracks.get(track_idx).map(|t| t.clips.len()).unwrap_or(0);

        if let Some((ti, ci)) = self.clip_view_target {
            if ti == track_idx {
                if num_clips == 0 {
                    self.clip_view_target = None;
                    self.clip_view_visible = false;
                } else if ci >= num_clips {
                    self.clip_view_target = Some((track_idx, num_clips - 1));
                    tracing::debug!("  clip_view_target fixed: {} -> {}", ci, num_clips - 1);
                }
            }
        }

        if track_idx == self.track_cursor {
            if let TrackElement::Clip(i) = self.track_element {
                if i >= num_clips {
                    self.track_element = if num_clips > 0 {
                        TrackElement::Clip(num_clips - 1)
                    } else {
                        TrackElement::Label
                    };
                }
            }
        }
    }

    /// Receive a clip snapshot from the audio thread and add it to the
    /// corresponding TUI track's clip list.
    /// `is_recording` = true when transport is actively recording (snapshots are fresh overdubs).
    /// When NOT recording, snapshots matching the viewed clip are stale (from panic/reset) and ignored.
    /// Returns (mixer_id, count_absorbed) so caller can send RemoveClip commands to audio.
    pub fn receive_clip_snapshot(&mut self, snap: phosphor_core::clip::ClipSnapshot, is_recording: bool) -> Option<(usize, usize)> {
        tracing::debug!(
            "clip received: track={} events={} notes={} ticks={}..{} recording={}",
            snap.track_id, snap.event_count, snap.notes.len(),
            snap.start_tick, snap.start_tick + snap.length_ticks, is_recording,
        );

        // When NOT recording AND no grace remaining, ignore snapshots.
        // These are stale commits from panic/reset_all that would re-add
        // deleted notes or create phantom clips.
        // Accept if: (a) currently recording, OR (b) grace counter > 0
        // (final commits from tracks that just stopped recording).
        if !is_recording && self.recording_grace == 0 {
            tracing::debug!("IGNORED: snapshot while not recording (stale from panic/reset)");
            return None;
        }
        // Decrement grace after accepting a post-recording snapshot
        if !is_recording && self.recording_grace > 0 {
            self.recording_grace -= 1;
        }
        self.land_take(snap)
    }

    /// Land a take on its track: record quantize, merged with every clip it
    /// touches, one undo step. Where a recording pass's commit lands, and
    /// where a capture (Space+K, [`crate::capture`]) lands too — one road,
    /// so a kept phrase and a recorded one cannot come out different.
    /// Returns (mixer_id, count_absorbed) for the caller to resync the
    /// audio thread's copy of the track.
    pub fn land_take(&mut self, snap: phosphor_core::clip::ClipSnapshot) -> Option<(usize, usize)> {
        self.ghost_dirty = true;
        // Find the track index (we need it for clip_view_target fixup)
        let track_idx = self.tracks.iter().position(|t| t.mixer_id == Some(snap.track_id))?;

        // Record quantize: the take's notes snap to the chosen grid on the
        // way in, before the player ever sees them — and two hits pulled
        // onto the same line collapse to the harder one, the same rule the
        // editor's quantize obeys.
        let mut snap = snap;
        if let Some(grid) = self.clip_view.piano_roll.record_quantize {
            let ppq = phosphor_core::transport::Transport::PPQ;
            for n in &mut snap.notes {
                n.start_tick = grid
                    .snap_ticks(n.start_tick, ppq)
                    .clamp(0, (snap.length_ticks - n.duration_ticks).max(0));
            }
            Clip::dedup_strikes(&mut snap.notes);
        }

        // Every accepted commit is one take on the undo stack — the layer
        // `u` peels while the transport is still recording, and the same
        // layer it peels after the stop. One rule for both, so the habit a
        // player learns while jamming does not change meaning when they
        // stop. Committed below, after the merge.
        // An overdub inside a linked copy is the group's: every copy takes
        // it, in the same undo step.
        let into = self.take_into_link(track_idx, snap.start_tick, snap.start_tick + snap.length_ticks);
        let undo_before = self.undo_checkpoint(match into {
            Some((clip_idx, ..)) => self.clip_edit_scope(track_idx, clip_idx),
            None => crate::state::undo::UndoScope::TrackClips { track_idx },
        });

        let mut absorbed_count = 0usize;
        {
            let track = &mut self.tracks[track_idx];
            let ppq = phosphor_core::transport::Transport::PPQ;
            let snap_end = snap.start_tick + snap.length_ticks;

            // The bars the take will occupy: its own range, widened by every
            // clip it touches. *Overlap*, not containment — recording over
            // half an older clip merges the whole clip, because two clips on
            // the same bars is the one thing the timeline never holds; the
            // move, stretch and paste operations all enforce the same law.
            // A clip that starts within a beat of the take counts as touched
            // even if it does not quite reach it, so a take and its own clip
            // from the previous pass cannot drift apart over a rounding gap.
            let touches = |c: &Clip| {
                let c_end = c.start_tick + c.length_ticks;
                let overlaps = c.start_tick < snap_end && snap.start_tick < c_end;
                let close = (c.start_tick - snap.start_tick).abs() <= ppq;
                overlaps || close
            };
            // A take onto one looped clip and nothing else folds into its
            // loop, the clip starting where it did — when it starts in the
            // clip, or within the same beat's grace `touches` gives. One
            // with a lead-in of its own, or that reaches another clip,
            // lays every loop it touches out first: music outside a loop
            // is not that loop's to fold.
            let mut touched = track.clips.iter().filter(|c| touches(c));
            let fold_into = match (touched.next(), touched.next()) {
                (Some(only), None) if snap.start_tick >= only.start_tick - ppq => {
                    only.loop_ticks.map(|period| (only.start_tick, period))
                }
                _ => None,
            };
            if fold_into.is_none() {
                track.clips.iter_mut().filter(|c| touches(c)).for_each(|c| c.unroll());
            }
            let mut union_start = snap.start_tick;
            let mut union_end = snap_end;
            for c in track.clips.iter().filter(|c| touches(c)) {
                union_start = union_start.min(c.start_tick);
                union_end = union_end.max(c.start_tick + c.length_ticks);
            }
            if let Some((start, _)) = fold_into {
                union_start = start;
            }
            let union_len = (union_end - union_start).max(1);

            // Absorb every touched clip, carrying its notes — and the notes
            // it was hiding under a trim, and its recorded controllers —
            // into the union's coordinates.
            let mut all_notes = Vec::new();
            let mut all_hidden = Vec::new();
            let mut all_controls = Vec::new();
            track.clips.retain(|c| {
                if !touches(c) {
                    return true;
                }
                tracing::debug!(
                    "  absorbing clip #{}: tick {}..{} into union {}..{}",
                    c.number, c.start_tick, c.start_tick + c.length_ticks,
                    union_start, union_end
                );
                for mut n in c.notes.clone() {
                    n.start_tick += c.start_tick - union_start;
                    all_notes.push(n);
                }
                for mut n in c.hidden_notes.clone() {
                    n.start_tick += c.start_tick - union_start;
                    all_hidden.push(n);
                }
                for mut e in c.controls.clone() {
                    e.tick += c.start_tick - union_start;
                    all_controls.push(e);
                }
                absorbed_count += 1;
                false
            });

            // The take's own notes and controllers, into the same
            // coordinates — folded into the loop when there is one.
            let shift = snap.start_tick - union_start;
            let take_notes: Vec<_> = snap.notes.into_iter().map(|mut n| {
                n.start_tick += shift;
                n
            }).collect();
            let take_controls: Vec<_> = snap.controls.into_iter().map(|mut e| {
                e.tick += shift;
                e
            }).collect();

            // One clip for the whole union.
            let beats = (union_len as f64 / ppq as f64).ceil() as u16;
            tracing::debug!(
                "  take clip: tick {} len {} ({} notes, absorbed {})",
                union_start, union_len, all_notes.len() + take_notes.len(), absorbed_count
            );
            track.clips.push(Clip {
                number: track.clips.len() + 1,
                width: beats.max(2),
                has_content: true,
                start_tick: union_start,
                length_ticks: union_len,
                notes: all_notes,
                hidden_notes: all_hidden,
                controls: all_controls,
                audio: None,
                loop_ticks: fold_into.map(|(_, period)| period),
                link: into.filter(|&(_, span, _)| span == (union_start, union_len)).map(|(.., id)| id),
            });
            if let Some(clip) = track.clips.last_mut() {
                clip.fold_in(take_notes, take_controls);
            }

            // Renumber clips sequentially
            for (i, c) in track.clips.iter_mut().enumerate() {
                c.number = i + 1;
            }
        }

        // Absorption may have shortened the clip list out from under the
        // cursor and the clip view.
        self.clamp_clip_selection(track_idx);
        let landed = self.tracks[track_idx].clips.len() - 1;
        self.spread_link(track_idx, landed);

        // The take goes on the stack. An empty pass never gets here — the
        // recorder commits nothing when nothing was played — and if one
        // somehow did, the checkpoint would see no change and push nothing.
        self.commit_undo_take(undo_before);

        // Return absorption info so caller can sync removed clips to audio
        if absorbed_count > 0 {
            Some((snap.track_id, absorbed_count))
        } else {
            None
        }
    }
}

// ── Initial Data ──

/// The mixer addresses the buses by kind, so their ids are only ever seen in
/// a log line. They are taken from the top of the range so that they cannot
/// collide with an instrument track's, which are handed out from zero.
const BUS_IDS: [usize; 3] = [usize::MAX, usize::MAX - 1, usize::MAX - 2];

/// Initial tracks: just the bus strips. Instruments are added by the user via
/// Space+A.
///
/// Each carries an audio-thread handle, which is what its meter and — on the
/// two sends — its return level are read through. They are not "live" in the
/// sense the rest of the application uses the word: see
/// [`TrackState::is_live`].
pub fn initial_tracks() -> Vec<TrackState> {
    let strips = [
        ("snd a", 5, TrackKind::SendA),
        ("snd b", 6, TrackKind::SendB),
        ("mstr", 7, TrackKind::Master),
    ];
    strips
        .into_iter()
        .zip(BUS_IDS)
        .map(|((name, colour, kind), id)| {
            let mut track = TrackState::new(name, colour, false, kind, vec![]);
            let handle = std::sync::Arc::new(
                phosphor_core::project::TrackHandle::new(id, kind),
            );
            // A send returns at unity unless the player moves it. The default
            // fader position — a couple of decibels down, so that adding
            // tracks does not immediately need the limiter — is a rule about
            // sources, and a return is not one.
            handle.config.set_volume(1.0);
            track.volume = 1.0;
            track.fx_chain = match kind {
                TrackKind::SendA => crate::fx::bus_default_chain(SendSlot::A),
                TrackKind::SendB => crate::fx::bus_default_chain(SendSlot::B),
                _ => Vec::new(),
            };
            track.handle = Some(handle);
            track
        })
        .collect()
}
