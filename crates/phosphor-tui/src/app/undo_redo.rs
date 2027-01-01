//! App methods: undo redo.
//!
//! The stack holds [`UndoStep`]s — before/after captures of one slice of
//! state (see `phosphor_app::state::undo`). Undo applies a step's `before`,
//! redo applies its `after`, and [`App::apply_slice`] is the one routine
//! that does either: it cannot tell which direction it is working in, so
//! there is no inverse logic to write and none to get wrong. The first
//! version of this file wrote every inverse by hand, and three kinds of
//! redo were "not available" because nobody had.
//!
//! While the transport is recording, `u` means what it means on a looper:
//! peel the newest layer and keep rolling — see
//! [`App::undo_while_recording`].

use super::*;
use crate::state::undo::StateSlice;

impl App {

    // ── Undo / Redo ──

    pub(crate) fn perform_undo(&mut self) {
        // A carry on the ruler, or a held key, becomes its undo step first,
        // so this `u` takes it back whole.
        self.drop_held_edit();
        // The clips put back are not the ones that were selected.
        self.nav.clip_marks.clear();
        // Knob moves being recorded, and nothing done since they began:
        // `u` scraps what this run wrote, and the song plays on, still
        // armed — as an undo scraps a pass. A step taken while it writes
        // is newer: `u` takes that back, and the writes carry on.
        if self.nav.record_owns_top() && self.nav.close_record_run() {
            self.step_back();
            return self.flash("scrapped this run \u{00b7} still writing");
        }
        if self.undo_while_recording() {
            return;
        }
        self.nav.dream.note = None;
        match self.step_back() {
            // What a Dream step could not do as asked is said in its place.
            Some(label) => {
                let words = self.nav.dream.note.take().unwrap_or_else(|| format!("undo: {label}"));
                self.flash(words);
            }
            None => {
                crate::debug_log::system("undo: stack empty");
                self.flash("nothing to undo");
            }
        }
    }

    pub(crate) fn perform_redo(&mut self) {
        self.drop_held_edit();
        self.nav.clip_marks.clear();
        self.nav.dream.note = None;
        match self.step_forward() {
            Some(label) => {
                let words = self.nav.dream.note.take().unwrap_or_else(|| format!("redo: {label}"));
                self.flash(words);
            }
            None => self.flash("nothing to redo"),
        }
    }

    /// One step back, without a word on the status bar: the road `u` and
    /// the undo history's jump both take. Answers the step's label, or
    /// `None` when there was nothing to undo.
    pub(crate) fn step_back(&mut self) -> Option<&'static str> {
        // The writes on the tracks the step puts back become a step of
        // their own first — the newest, so it is the one undone; writes on
        // other tracks carry on.
        self.nav.end_writes_for_next(true);
        let step = self.nav.undo_stack.pop_undo()?;
        crate::debug_log::system(&format!("undo: {}", step.label));
        self.apply_slice_from(&step.before, &step.after);
        // A turn undone gives its lanes their control back.
        self.nav.set_turned(&step.turned, false);
        self.open_input_if_armed();
        let label = step.label;
        self.nav.undo_stack.push_redo(step);
        Some(label)
    }

    /// [`Self::step_back`]'s other direction: one redo.
    pub(crate) fn step_forward(&mut self) -> Option<&'static str> {
        // Writes on the tracks the redo puts back end first (their step is
        // a new change, so there is no redo past it); others carry on.
        self.nav.end_writes_for_next(false);
        let step = self.nav.undo_stack.pop_redo()?;
        crate::debug_log::system(&format!("redo: {}", step.label));
        self.apply_slice_from(&step.after, &step.before);
        self.nav.set_turned(&step.turned, true);
        self.open_input_if_armed();
        let label = step.label;
        self.nav.undo_stack.push_undo_only(step);
        Some(label)
    }

    /// Put a brief line on the status bar.
    pub(crate) fn flash(&mut self, message: impl Into<String>) {
        self.status_message = Some((message.into(), std::time::Instant::now()));
    }

    /// Checkpoint the clip list of the track the clip view is looking at —
    /// `None` when it is looking at nothing, which is also when the piano
    /// roll's edits have nothing to land on. Pair with
    /// [`App::commit_viewed_track`].
    pub(crate) fn checkpoint_viewed_track(&mut self) -> Option<StateSlice> {
        let (track_idx, clip_idx) = self.nav.clip_view_target?;
        // The whole song's clips when a linked copy is on another track.
        Some(self.nav.undo_checkpoint(self.nav.clip_edit_scope(track_idx, clip_idx)))
    }

    /// Commit a piano roll edit — after the viewed clip's linked copies
    /// have taken it, so its undo step puts them back too.
    pub(crate) fn commit_viewed_track(
        &mut self,
        before: Option<StateSlice>,
        label: &'static str,
    ) {
        self.spread_viewed_clip();
        if let Some(before) = before {
            self.nav.commit_undo(before, label);
        }
    }

    /// Give the viewed clip's linked copies its music. Returns them.
    pub(crate) fn spread_viewed_clip(&mut self) -> Vec<(usize, usize)> {
        match self.nav.clip_view_target {
            Some((t, c)) => self.nav.spread_link(t, c),
            None => Vec::new(),
        }
    }

    /// [`Self::commit_viewed_track`] for a continuous gesture — an
    /// automation sweep — so a ramp drawn across many columns folds into
    /// one undo step.
    pub(crate) fn commit_viewed_track_coalesced(
        &mut self,
        before: Option<StateSlice>,
        label: &'static str,
        gesture: crate::state::undo::UndoGesture,
    ) {
        self.spread_viewed_clip();
        if let Some(before) = before {
            self.nav.commit_undo_coalesced(before, label, gesture);
        }
    }

    // ── Undo while the transport is recording ──

    /// The looper's undo: peel the newest layer, keep rolling.
    ///
    /// The layers, newest first, are the uncommitted pass in the recorder's
    /// buffer and then the committed takes on the undo stack. A pass with
    /// notes in it is scrapped with [`MixerCommand::DiscardRecording`] — the
    /// audio thread empties the buffer and keeps recording. An empty pass
    /// means the newest layer is the last committed take, which comes off
    /// the stack like any other step.
    ///
    /// The one refinement is the wrap grace: in loop overdub the player does
    /// not hear a flub until it comes round again — *after* it committed —
    /// so by the time they press `u` they are usually a beat into the next
    /// pass, often with the first note of the fix already played. Just past
    /// the wrap, those notes are the fix, not the mistake: the take is
    /// peeled and the young pass is left alone.
    ///
    /// `u` here reaches takes and only takes. Edits made before the
    /// recording are behind a wall until the transport stops — a hot `u`
    /// pressed once too often must not eat the quantize that happened
    /// before the take.
    ///
    /// Returns true when the press was handled here.
    fn undo_while_recording(&mut self) -> bool {
        if !self.recording_rolls() {
            return false;
        }
        if !self.nav.tracks.iter().any(|t| t.armed && t.is_live()) {
            return false;
        }

        // An armed audio track's pass always has something in it: the
        // input never stops arriving.
        let audio_pass = self.nav.tracks.iter().any(|t| t.armed && t.is_audio());
        if (self.live_take_notes > 0 || audio_pass) && !self.in_wrap_grace() {
            let _ = self
                .engine
                .shared
                .mixer_command_tx
                .send(MixerCommand::DiscardRecording);
            self.live_take_notes = 0;
            crate::debug_log::system("undo: discarded in-flight pass");
            self.flash("undo: pass discarded · still recording");
            return true;
        }

        if self.nav.undo_stack.top_is_take() {
            self.step_back();
            crate::debug_log::system("undo: peeled last take");
            self.flash("undo: take removed · still recording");
        } else {
            self.flash("nothing recorded to undo · stop to undo edits");
        }
        true
    }

    /// Whether a take is being made: recording, with the transport
    /// rolling. Armed and stopped records nothing.
    pub(crate) fn recording_rolls(&self) -> bool {
        let transport = &self.engine.transport;
        transport.is_recording() && transport.is_playing()
    }

    /// Whether the playhead is within the first eighth of the loop — the
    /// window where in-flight notes read as the started fix rather than as
    /// the mistake. Never true when not looping: a linear recording has no
    /// wrap for a flub to come back around.
    fn in_wrap_grace(&self) -> bool {
        let transport = &self.engine.transport;
        if !transport.is_looping() {
            return false;
        }
        let len = transport.loop_end() - transport.loop_start();
        len > 0 && (transport.position_ticks() - transport.loop_start()) * 8 < len
    }

    // ── Applying a slice ──

    /// Make the application match a captured slice — state, selection,
    /// audio thread. Direction-blind: undo hands it a `before`, redo an
    /// `after`, and nothing here knows the difference.
    /// Put `slice` back, knowing `from`, the other side of its step: what a
    /// Dream step changed in the library is the difference between the two,
    /// and only that is made to the file (see `phosphor_app::dream::undo`).
    fn apply_slice_from(&mut self, slice: &StateSlice, from: &StateSlice) {
        match (slice, from) {
            (StateSlice::Dream { track_idx, dream, banks }, StateSlice::Dream { banks: was, .. }) => {
                self.restore_dream(*track_idx, dream.clone(), banks, Some(was));
            }
            (StateSlice::Group(slices), StateSlice::Group(froms)) if slices.len() == froms.len() => {
                for (slice, from) in slices.iter().zip(froms) {
                    self.apply_slice_from(slice, from);
                }
            }
            _ => self.apply_slice(slice),
        }
    }

    fn apply_slice(&mut self, slice: &StateSlice) {
        // A step of the song's, not the circles': the fx panel hands the
        // clip view back first, so the step's own tidying of it lands on
        // the track's place and never on the one it lent a circle.
        if !matches!(slice, StateSlice::Playground { .. }) {
            self.nav.drop_loop_fx();
        }
        // So does a Dream layer's rack, for a step that is not the Dream's;
        // a Dream step keeps it, held to what the step leaves (below).
        if !matches!(slice, StateSlice::Dream { .. }) {
            self.nav.drop_layer_rack();
        }
        // An undo or a redo is no hand on a knob: whatever it puts back
        // under a lane leaves the lane playing.
        for track in &mut self.nav.tracks {
            track.automation.forget_seen();
        }
        match slice {
            StateSlice::TrackClips { track_idx, clips } => {
                self.apply_clips_slice(*track_idx, clips);
            }
            StateSlice::Track { track_idx, track } => match track {
                Some(saved) => self.restore_track_from_slice(*track_idx, saved),
                None => self.remove_track(*track_idx),
            },
            StateSlice::TrackFx { track_idx, chain, lfos, lanes } => {
                self.apply_fx_slice(*track_idx, chain);
                self.apply_lfo_slice(*track_idx, lfos);
                self.apply_lanes_slice(*track_idx, lanes);
            }
            StateSlice::TrackAutomation { track_idx, lanes } => self.apply_lanes_slice(*track_idx, lanes),
            StateSlice::TrackMidiFx { track_idx, chain, follow } => {
                let chain = chain.clone();
                self.apply_midi_fx_slice(*track_idx, &chain);
                self.write_follow(*track_idx, *follow);
            }
            StateSlice::Song { tracks, chords, lanes } => {
                self.apply_song_clips(tracks);
                self.apply_chords_slice(chords);
                self.apply_song_lanes(lanes);
            }
            StateSlice::Chords { track } => self.apply_chords_slice(track),
            StateSlice::Playground { circles } => self.apply_playground_slice(circles),
            StateSlice::ClipsAndMidiFx { track_idx, clips, chain, follow } => {
                self.apply_clips_slice(*track_idx, clips);
                let chain = chain.clone();
                self.apply_midi_fx_slice(*track_idx, &chain);
                self.write_follow(*track_idx, *follow);
            }
            StateSlice::PluginSound { track_idx, params, preset, plugin } => {
                let (params, preset, plugin) = (params.clone(), preset.clone(), plugin.clone());
                if let Err(why) = self.swap_plugin_sound(*track_idx, &params, preset, &plugin) {
                    self.flash(why);
                }
            }
            StateSlice::SynthParams { track_idx, params, kit, preset, curves, tables } => {
                if let Some(track) = self.nav.tracks.get_mut(*track_idx) {
                    track.synth_params = params.clone();
                    track.kit = kit.clone();
                    track.preset = preset.clone();
                    track.lfo_curves = curves.clone();
                    track.user_tables = tables.clone();
                }
                self.push_params_to_audio(*track_idx);
                self.reconcile_user_kits();
                self.reconcile_wavetables();
            }
            StateSlice::Sequencer { track_idx, content } => {
                if let Some(content) = content {
                    for sync in self.nav.restore_sequencer_content(*track_idx, content) {
                        let _ = self.engine.shared.mixer_command_tx.send(sync.command());
                    }
                }
            }
            StateSlice::Sampler { track_idx, sampler } => {
                let sampler = sampler.clone();
                self.apply_sampler_slice(*track_idx, &sampler);
            }
            StateSlice::SamplerAndClips { track_idx, sampler, clips } => {
                let sampler = sampler.clone();
                self.apply_sampler_slice(*track_idx, &sampler);
                self.apply_clips_slice(*track_idx, clips);
            }
            StateSlice::SeqChild { track_idx, instrument, params, content } => {
                let mut swapped = false;
                if let Some(track) = self.nav.tracks.get_mut(*track_idx) {
                    swapped = track.instrument_type != *instrument;
                    track.instrument_type = *instrument;
                    track.synth_params = params.clone();
                }
                // The plugin slot follows the track's word, the same road a
                // live child swap takes. A kit knob undone under the same
                // child is only its panel: rebuilding the instrument would
                // cut off whatever it is still ringing.
                if swapped {
                    self.reload_child_instrument(*track_idx);
                } else {
                    self.push_params_to_audio(*track_idx);
                }
                if let Some(content) = content {
                    for sync in self.nav.restore_sequencer_content(*track_idx, content) {
                        let _ = self.engine.shared.mixer_command_tx.send(sync.command());
                    }
                }
                // A panel cursor deeper than the restored child's panel is
                // pointing at a control that no longer exists.
                let len = params.len();
                if len > 0 && self.nav.clip_view.synth_param_cursor >= len {
                    self.nav.clip_view.synth_param_cursor = len - 1;
                }
            }
            StateSlice::TrackMix { track_idx, volume, pan, sends, pre_fader, muted, input, computer, eq } => {
                let eq_moved = self.nav.tracks.get(*track_idx).is_some_and(|t| t.eq != *eq);
                if let Some(track) = self.nav.tracks.get_mut(*track_idx) {
                    track.volume = *volume;
                    track.pan = *pan;
                    track.sends = *sends;
                    track.pre_fader = *pre_fader;
                    track.muted = *muted;
                    track.input = *input;
                    track.computer = computer.clone();
                    track.eq = *eq;
                    // Volume and mute ride the handle's atomics; pan and the
                    // sends go as commands. Same two roads every fader press
                    // takes.
                    track.sync_to_audio();
                }
                self.sync_routing(*track_idx);
                if eq_moved {
                    self.sync_eq(*track_idx);
                }
            }
            StateSlice::TrackName { track_idx, name } => {
                if let Some(track) = self.nav.tracks.get_mut(*track_idx) {
                    track.name = name.clone();
                }
            }
            // The engine's route and the synth's program follow on the next
            // frame, as after any change: see `midi_out`.
            StateSlice::External { track_idx, external } => {
                if let Some(track) = self.nav.tracks.get_mut(*track_idx) {
                    track.external = external.clone();
                }
            }
            // Without the step's other side nothing in the library is
            // known to be this step's to change: the song's copy only.
            StateSlice::Dream { track_idx, dream, banks } => self.restore_dream(*track_idx, dream.clone(), banks, None),
            StateSlice::Tempo { map } => {
                self.nav.tempo = Arc::clone(map);
                self.push_tempo_map();
            }
            // In the order an arranging edit installs itself: the map
            // first, through which clips that follow the tempo are laid.
            StateSlice::Arrangement { tracks, map, chords, lanes } => {
                self.nav.tempo = Arc::clone(map);
                self.push_tempo_map();
                self.apply_song_clips(tracks);
                self.apply_chords_slice(chords);
                self.apply_song_lanes(lanes);
            }
            StateSlice::Frozen { track_idx, frozen, armed } => {
                if let Some(track) = self.nav.tracks.get_mut(*track_idx) {
                    track.frozen = frozen.clone();
                    if track.armed != *armed {
                        track.armed = *armed;
                        track.sync_to_audio();
                    }
                }
                self.sync_frozen();
            }
            StateSlice::TrackGroup { at, strip, held } => {
                let strip = strip.as_deref().cloned();
                self.apply_group_slice(*at, strip.as_ref(), *held);
            }
            StateSlice::Return { slot, at, strip, sends, lfos, lanes } => {
                let strip = strip.as_deref().cloned();
                self.apply_return_slice(*slot, *at, strip.as_ref(), &sends.clone());
                self.follow_return_lfos(*slot, strip.is_some(), &lfos.clone());
                self.follow_return_lanes(*slot, strip.is_some(), &lanes.clone());
            }
            StateSlice::LoopRange { start, end } => {
                self.nav.loop_editor.set_region(*start, *end);
                self.sync_loop_to_transport();
            }
            StateSlice::Group(slices) => {
                for slice in slices {
                    self.apply_slice(slice);
                }
            }
        }
    }

    /// Put a captured insert chain back on a strip.
    ///
    /// Two roads, chosen by whether the chain's *shape* — which effects, in
    /// which order — matches what is installed. Same shape means the step
    /// was knobs and switches, and the differences are written through the
    /// same calls the panel uses: the effects keep running and a delay's
    /// tail survives its own knob being undone. A different shape rebuilds
    /// the chain the way a session load does.
    pub(crate) fn apply_fx_slice(&mut self, track_idx: usize, chain: &[crate::state::FxInstance]) {
        let same_shape = self.nav.tracks.get(track_idx).is_some_and(|t| {
            t.fx_chain.len() == chain.len()
                && t.fx_chain.iter().zip(chain).all(|(a, b)| a.fx_type == b.fx_type)
        });

        if same_shape {
            let mut params = Vec::new();
            let mut switches = Vec::new();
            let mut keys = Vec::new();
            if let Some(track) = self.nav.tracks.get(track_idx) {
                for (slot, wanted) in chain.iter().enumerate() {
                    let current = &track.fx_chain[slot];
                    for (param, &value) in wanted.params.iter().enumerate() {
                        if current.params.get(param).copied() != Some(value) {
                            params.push((slot, param, value));
                        }
                    }
                    if current.bypass != wanted.bypass {
                        switches.push((slot, wanted.bypass));
                    }
                    // Each slot's key, its remembered name with it.
                    if current.key != wanted.key {
                        keys.push((slot, wanted.key.clone()));
                    }
                }
            }
            for (slot, param, value) in params {
                self.write_fx_param(track_idx, slot, param, value);
            }
            for (slot, bypass) in switches {
                self.write_fx_bypass(track_idx, slot, bypass);
            }
            for (slot, key) in keys {
                self.write_key_source(phosphor_app::sidechain::KeyAt { track: track_idx, slot }, key.source, key.pad);
                if let Some(fx) = self.nav.tracks.get_mut(track_idx).and_then(|t| t.fx_chain.get_mut(slot)) {
                    fx.key.source_name = key.source_name;
                }
            }
            return;
        }

        self.clear_chain(track_idx);
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            track.fx_chain = chain.to_vec();
        }
        self.install_chain(track_idx);

        // The cursor and any open panel follow the chain that now exists.
        let len = self.nav.tracks.get(track_idx).map(|t| t.fx_chain.len()).unwrap_or(0);
        self.nav.clip_view.fx_cursor = self.nav.clip_view.fx_cursor.min(len.saturating_sub(1));
        // A panel left open on a slot that is gone closes the one way every
        // panel closes — back to a strip's page, where a strip has one.
        if self.nav.clip_view.fx.slot.is_some_and(|open| open >= len) {
            self.close_fx_panel();
        }
    }

    /// Every instrument track's clips put back, as the section clipboard
    /// and the arranging moves captured them.
    ///
    /// Only the tracks the step changed are rebuilt on the audio thread: a
    /// song-wide step — a linked edit, the brace's scissors — usually
    /// touches a few, and every other track is left playing undisturbed.
    fn apply_song_clips(&mut self, tracks: &[(usize, Vec<crate::state::Clip>)]) {
        for (track_idx, clips) in tracks {
            if self.nav.tracks.get(*track_idx).is_some_and(|t| t.clips == *clips) {
                continue;
            }
            self.apply_clips_slice(*track_idx, clips);
        }
    }

    fn apply_clips_slice(&mut self, track_idx: usize, clips: &[crate::state::Clip]) {
        let Some(track) = self.nav.tracks.get_mut(track_idx) else { return };
        // What the audio thread holds right now is what the UI held a moment
        // ago — the resync needs that count to clear it fully.
        let audio_clip_count = track.clips.len();
        let outgoing = std::mem::replace(&mut track.clips, clips.to_vec());
        // What the clips were playing, carried to the same recordings
        // before the lookup: a render the table no longer has must not
        // leave a synced clip playing at its own speed.
        phosphor_app::stretch::follow::carry_clips(&outgoing, &mut track.clips);
        self.resolve_follows(track_idx);
        self.nav.clamp_clip_selection(track_idx);
        self.nav.sync_clip_view_target();
        self.resync_track_clips_to_audio(track_idx, audio_clip_count);
    }

    /// Rebuild a track from its captured state.
    ///
    /// The capture's `mixer_id` and handle are a dead track's — the audio
    /// thread freed that track when it was deleted — so the rebuild goes
    /// through [`App::create_instrument_track`] for a live identity and then
    /// lays the saved state over it: fields, parameters, clips, inserts,
    /// routing, sequencer. The same order a session load uses, because it is
    /// the same job.
    fn restore_track_from_slice(&mut self, track_idx: usize, saved: &crate::state::TrackState) {
        self.materialize_track(track_idx, saved);
    }

    /// Build a live track from a captured [`TrackState`] at `track_idx` —
    /// the shared machinery under undo's track restore and the duplicate
    /// gesture, which are the same job: a dead state made to sound again
    /// with a fresh audio identity.
    pub(crate) fn materialize_track(&mut self, track_idx: usize, saved: &crate::state::TrackState) {
        use crate::debug_log as dbg;
        if !self.create_track_like(saved) {
            return;
        }

        // The new track went in at the end of the instruments; the saved one
        // may have lived higher up. Put it back where it was so undo does
        // not shuffle the running order.
        let created_idx = self.nav.track_cursor;
        let final_idx = track_idx.min(created_idx);
        if final_idx != created_idx {
            let track = self.nav.tracks.remove(created_idx);
            self.nav.tracks.insert(final_idx, track);
            // The roll's track goes with the move: making the track aimed it
            // at the end of the list, and a roll left there would show
            // whichever track the move put at the end, under this track's
            // tabs. The rows the track passed over each moved down one.
            if let Some((t, clip)) = self.nav.clip_view_target {
                let t = match t {
                    t if t == created_idx => final_idx,
                    t if (final_idx..created_idx).contains(&t) => t + 1,
                    t => t,
                };
                self.nav.clip_view_target = Some((t, clip));
            }
        }
        self.nav.track_cursor = final_idx;

        // The kit, the sequencer and the sounds travel with the track; the
        // fresh engine is handed all of it in one build.
        if let Some(track) = self.nav.tracks.get_mut(final_idx) {
            track.adopt(saved);
        }
        self.nav.repair_group(final_idx);
        self.resolve_follows(final_idx);
        self.install_track(final_idx);

        // Its own slots' keys came back with its chain; now anyone who was
        // keying off it.
        self.reattach_dangling_keys(final_idx);

        dbg::system(&format!(
            "track restored: '{}' at {} with {} clips",
            saved.name, final_idx, saved.clips.len()
        ));
    }

    /// Point any dangling sidechain key — and any wingman — that named this
    /// track back at it.
    ///
    /// A key is stored as a track *identity*, and a track that comes back
    /// from the undo stack comes back with a new one — so the key would stay
    /// broken for the rest of the session without this. The name is only ever
    /// used here, only for keys that no longer resolve to anything, and only
    /// against the name the key was set from; a key that still points at a
    /// live track is left exactly where it is.
    fn reattach_dangling_keys(&mut self, restored: usize) {
        let Some((restored_id, name)) = self
            .nav
            .tracks
            .get(restored)
            .and_then(|t| Some((t.mixer_id?, t.name.clone())))
        else {
            return;
        };
        let live: Vec<usize> = self.nav.tracks.iter().filter_map(|t| t.mixer_id).collect();
        let mut repaired = Vec::new();
        for (index, track) in self.nav.tracks.iter().enumerate() {
            for (slot, key) in phosphor_app::sidechain::keys_of(track) {
                if key.source.is_some_and(|id| !live.contains(&id)) && key.source_name.as_deref() == Some(name.as_str()) {
                    repaired.push((phosphor_app::sidechain::KeyAt { track: index, slot }, key.pad));
                }
            }
        }
        for (at, pad) in repaired {
            self.write_key_source(at, Some(restored_id), pad);
        }
        // A wingman that lit it lights it again, on the same terms: only
        // one whose source is gone, and only by the name it was chosen by.
        for track in &mut self.nav.tracks {
            for slot in track.midi_fx.iter_mut() {
                if let Some(source) = slot.source.as_mut().filter(|s| !live.contains(&s.id) && s.name == name) {
                    source.id = restored_id;
                }
            }
        }
    }
}
