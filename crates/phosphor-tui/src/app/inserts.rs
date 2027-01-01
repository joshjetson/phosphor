//! App methods: a strip's insert chain — effects added, chains installed
//! and cleared, controls turned and bypasses thrown, on both sides.

use super::*;
use super::plugin_ops::plugin_failed;

impl App {
    /// Take whatever the FX menu's cursor is on and put it in the chain.
    ///
    /// The UI's mirror and the audio thread's chain move together or not at
    /// all: the effect is built here, on this thread, and handed over as a
    /// command — the same shape `SetInstrument` has, and for the same reason.
    /// Nothing is ever built on the audio thread.
    pub(crate) fn fx_menu_choose(&mut self) {
        use phosphor_app::state::fx_browser::Entry;
        // The playground's fx panel adds to its circle's chain.
        if self.nav.loop_fx().is_some() {
            return self.loop_fx_menu_choose();
        }
        // A Dream layer's rack adds to the layer.
        if self.nav.layer_rack().is_some() {
            return self.layer_fx_menu_choose();
        }
        let entry = self.nav.fx_menu.entry();
        match entry {
            // The plugins open their own list, in the section's column.
            Entry::Plugins => return self.open_plugin_browser(),
            // A MIDI effect goes through its own door, which takes its own
            // undo step.
            Entry::Midi(fx_type) => {
                self.nav.fx_menu.close();
                let before = self.nav.tracks.get(self.nav.track_cursor).map_or(0, |t| t.midi_fx.len());
                self.add_midi_fx(self.nav.track_cursor, fx_type);
                if self.nav.tracks.get(self.nav.track_cursor).is_some_and(|t| t.midi_fx.len() > before) {
                    self.nav.fx_menu.added(entry);
                }
                return;
            }
            // A process runs once, on its own screen.
            Entry::Process(process) => {
                self.nav.fx_menu.close();
                return self.run_process(process);
            }
            Entry::Fx(_) => {}
        }
        let track_idx = self.nav.track_cursor;
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx });
        // A preset row opened under the effect: added with that preset, in
        // the same step.
        let preset = self.nav.fx_menu.preset().map(|(_, sound)| sound.clone());
        let outcome = self.nav.fx_menu_select();
        let added = match outcome {
            phosphor_app::state::FxAdd::Added { slot, fx_type, .. } => Some((slot, fx_type)),
            _ => None,
        };
        let vocoder = added.filter(|&(_, fx)| fx == crate::state::FxType::Vocoder).map(|(slot, _)| slot);
        self.apply_fx_add(outcome);
        if let (Some((slot, _)), Some(preset)) = (added, preset) {
            if let Some(said) = self.lay_fx_sound(track_idx, slot, &preset) {
                self.flash(said);
            }
        }
        // A refusal — chain full, effect not built — changed nothing, and
        // the commit's own no-op check knows it.
        self.nav.commit_undo(before, "add effect");
        // A vocoder on a synth asks for its voice.
        if let Some(slot) = vocoder {
            self.offer_voice_track(slot);
        }
    }

    /// Send an added effect to the audio thread, or say why there is none.
    pub(crate) fn apply_fx_add(&mut self, outcome: phosphor_app::state::FxAdd) {
        use phosphor_app::state::FxAdd;
        let message = match outcome {
            FxAdd::Added { target, slot, fx_type, effect } => {
                // An effect that delays what passes through it says so: the
                // whole mix is held back that much to keep it in time. Read
                // as the compensation reads it — a plugin from its live
                // half, a built-in from its settings.
                use phosphor_app::plugins::latency;
                let instance = self.nav.tracks.iter().find(|t| t.fx_target() == Some(target)).and_then(|t| t.fx_chain.get(slot));
                let rate = self.nav.sample_rate;
                let samples = instance.map_or(0, |i| latency::of_instance(i, i.plugin.as_ref().and_then(|p| p.live), rate));
                let late = latency::words(samples as u32, rate);
                // Started here and sent ready, as every effect is.
                self.send_built(|out| out.push(MixerCommand::AddFx { target, slot, effect }));
                // Where it landed is worth saying: an effect is inserted at
                // its canonical place in the chain rather than appended, so
                // "added reverb" alone would leave the player looking for it
                // at the bottom.
                // A plugin's name can be long; the bar is not.
                let name = phosphor_app::state::elide_right(&fx_type.label(), 24);
                // On a return nothing feeds, that matters more than where
                // it landed: the effect cannot be heard until a send opens,
                // and a player who took the return for the master would
                // otherwise think it broken. The name gives way so the
                // line fits beside the mode tag on the narrowest screen.
                let unfed = match target {
                    phosphor_core::fx::FxTarget::Return(bus) if !self.nav.return_is_fed(bus) => self.nav.return_letter(bus),
                    _ => None,
                };
                match (unfed, late) {
                    (Some(letter), _) => {
                        let name = phosphor_app::state::elide_right(&fx_type.label(), 12);
                        format!("{name} on return {letter} \u{b7} no sends to it yet")
                    }
                    (None, Some(late)) => format!("{name} added at slot {} \u{b7} {late}", slot + 1),
                    (None, None) => format!("{name} added at slot {}", slot + 1),
                }
            }
            FxAdd::ChainFull => format!(
                "chain is full ({} slots) \u{b7} remove one first",
                phosphor_core::fx::MAX_FX_SLOTS
            ),
            FxAdd::NotBuilt(fx_type) => match fx_type.plugin() {
                Some(id) => plugin_failed(id),
                None => format!("{} is not built yet", fx_type.label()),
            },
            FxAdd::Refused(why) => why.to_string(),
            FxAdd::Nothing => return,
        };
        crate::debug_log::log("FX", &message);
        self.status_message = Some((message, std::time::Instant::now()));
    }

    /// Put a whole chain on a strip, on both sides.
    ///
    /// Used by the session loader: the mirror is already in place, and this
    /// sends the audio thread the effects to match it. A slot whose effect
    /// this build cannot make is dropped from the mirror too, so the two
    /// never disagree about which slot is which.
    pub(crate) fn install_chain(&mut self, track_index: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let Some(target) = track.fx_target() else { return };
        let built = self.send_built(|out| engine_build::chain(target, &track.fx_chain, out));
        self.adopt_chain(track_index, built);
    }

    /// Point a strip's mirror at the chain that was just built for it.
    ///
    /// The mirror's meters follow the effects that went into the slots.
    /// Without this a chain that was pasted, reloaded or reinstalled would
    /// leave the panel watching an effect that is no longer in the signal
    /// path — a gain-reduction bar that never moves, which reads as a broken
    /// compressor.
    pub(crate) fn adopt_chain(&mut self, track_index: usize, built: engine_build::ChainBuilt) {
        let engine_build::ChainBuilt { meters, keys, missing } = built;

        // The meters, in slot order. Every slot went out — one that cannot
        // be played as a stand-in that passes sound through — so the mirror
        // and the audio thread number their slots alike, and the slot stays
        // where the player put it, drawn red, rather than vanishing from the
        // song at the next save.
        // A control an LFO is on keeps the player's setting over what the
        // plugin reads back, as an instrument's does (see `install_track`).
        // So does a control an automation lane carries: the plugin's state
        // holds wherever the lane last set it.
        if let Some(track) = self.nav.tracks.get_mut(track_index) {
            let kept = phosphor_app::lfo::bases(track);
            let lanes_kept = phosphor_app::envelope::bases(track);
            for ((slot, meter), key) in track.fx_chain.iter_mut().zip(meters).zip(keys) {
                slot.watch(meter);
                phosphor_app::plugins::build::attach_effect(slot, key, true);
            }
            phosphor_app::lfo::put_bases(track, &kept);
            phosphor_app::envelope::put_bases(track, &lanes_kept);
        }

        if missing > 0 {
            let message = format!(
                "{missing} effect{} can't play \u{00b7} kept in red, passing sound",
                if missing == 1 { "" } else { "s" },
            );
            crate::debug_log::log("FX", &message);
            self.status_message = Some((message, std::time::Instant::now()));
        }
    }

    /// Take every effect off a strip, on both sides.
    ///
    /// Slots are removed from the end so that the indices of the ones still
    /// to go do not move underneath the commands already queued.
    pub(crate) fn clear_chain(&mut self, track_index: usize) {
        let Some(track) = self.nav.tracks.get_mut(track_index) else { return };
        let Some(target) = track.fx_target() else { return };
        let count = track.fx_chain.len();
        track.fx_chain.clear();
        for slot in (0..count).rev() {
            let _ = self
                .engine
                .shared
                .mixer_command_tx
                .send(MixerCommand::RemoveFx { target, slot });
        }
    }

    /// Move one control on one effect, on both sides.
    ///
    /// In the control's own unit — decibels, hertz, milliseconds — because
    /// that is what the insert layer's parameters are and what the mirror
    /// stores. The mirror is written first and the command sent from what it
    /// then holds, so the two cannot disagree about what was set even if the
    /// caller hands over something out of range: whatever the effect clamps
    /// it to is the effect's business, and both sides asked for the same
    /// thing.
    ///
    /// Silently does nothing for a slot that is not there. A panel drawing a
    /// chain it has just edited is one frame behind the edit often enough
    /// that a panic here would be a crash rather than a bug report.
    ///
    /// The panel's keys are the only caller with a keyboard behind them —
    /// see `app::fx_keys` — and the integration tests drive the same route.
    ///
    /// One knob movement, one (coalesced) undo step: a sweep of the same
    /// slot's controls folds into a single step, so `u` takes the player
    /// back to where the sweep began rather than one tick along it.
    pub(crate) fn set_fx_param(&mut self, track_index: usize, slot: usize, param: usize, value: f32) {
        // A turn, which a recording writes into the knob's lane: it does
        // not close the recording, as an edit of the chain does.
        let before = self.nav.undo_checkpoint_turn(
            crate::state::undo::UndoScope::TrackFx { track_idx: track_index },
        );
        self.write_fx_param(track_index, slot, param, value);
        self.nav.commit_undo_coalesced(
            before,
            "adjust effect",
            crate::state::undo::UndoGesture::FxSlot { track_idx: track_index, slot },
        );
    }

    /// [`Self::set_fx_param`] on the chain the panels are on: the cursor
    /// track's, or the playground's fx panel's circle's while it has the
    /// keys — what every panel, face and knob turns through.
    pub(crate) fn set_fx_param_here(&mut self, slot: usize, param: usize, value: f32) {
        if self.nav.loop_fx().is_some() {
            self.loop_fx_param(slot, param, value);
        } else if self.nav.layer_rack().is_some() {
            self.layer_fx_param(slot, param, value);
        } else {
            self.set_fx_param(self.nav.track_cursor, slot, param, value);
        }
    }

    /// An effect's sound recalled — a time processor's sound, a pitch
    /// shifter's, a limiter's style, a compressor's character: each of
    /// `writes` set as [`Self::set_fx_param_here`] sets it. A recall is no
    /// hand on a knob, so the lanes forget what they saw before every write
    /// — each takes an undo step, where turns are landed — and after the
    /// last: the controls it moves stay their lanes'.
    pub(crate) fn recall_fx_params(&mut self, slot: usize, writes: impl IntoIterator<Item = (usize, f32)>) {
        self.recall_fx_writes(writes, |app, control, value| app.set_fx_param_here(slot, control, value));
    }

    /// Each of `writes` put through `write`, the cursor track's lanes
    /// forgetting what they saw before every one and after the last — the
    /// half of [`Self::recall_fx_params`] the library shares, which writes
    /// without an undo step of each write's own because it takes one for
    /// the whole load.
    pub(crate) fn recall_fx_writes(
        &mut self,
        writes: impl IntoIterator<Item = (usize, f32)>,
        mut write: impl FnMut(&mut Self, usize, f32),
    ) {
        let track = self.nav.track_cursor;
        let forget = |app: &mut Self| {
            if let Some(t) = app.nav.tracks.get_mut(track) {
                t.automation.forget_seen();
            }
        };
        for (control, value) in writes {
            forget(self);
            write(self, control, value);
        }
        forget(self);
    }

    /// [`Self::set_fx_param`] without the undo step — the half that undo
    /// itself applies a captured chain through.
    pub(crate) fn write_fx_param(&mut self, track_index: usize, slot: usize, param: usize, value: f32) {
        let Some(track) = self.nav.tracks.get_mut(track_index) else { return };
        let Some(target) = track.fx_target() else { return };
        let Some(instance) = track.fx_chain.get_mut(slot) else { return };
        let rate = self.nav.sample_rate;
        let late = |instance: &phosphor_app::state::FxInstance| phosphor_app::fx::latency_of(instance.fx_type, &instance.params, rate);
        let before = late(instance);
        if let Some(stored) = instance.params.get_mut(param) {
            *stored = value;
        }
        let wait = phosphor_app::fx::change_wait(instance.fx_type, &instance.params, rate);
        // A control that moves the effect's delay goes with the plan for
        // the new delay in one command, the lines told to wait what the
        // effect waits, so the effect and every line held back for it move
        // on the same frame.
        let retimed = (late(instance) != before).then(|| self.fresh_replan()).flatten().map(|mut plan| {
            plan.set_wait(wait);
            plan
        });
        let command = match retimed {
            Some(plan) => MixerCommand::SetFxParamRetimed { target, slot, param, value, plan },
            None => MixerCommand::SetFxParam { target, slot, param, value },
        };
        let _ = self.engine.shared.mixer_command_tx.send(command);
    }

    /// Throw a slot's bypass switch, on both sides. The audio thread
    /// crossfades it; the mirror is what the strip and the session read.
    ///
    /// Thrown from the chain list and from the panel, through the same door
    /// as [`Self::set_fx_param`]. A discrete step, never coalesced: two
    /// throws are two changes of mind, not one sweep.
    pub(crate) fn set_fx_bypass(&mut self, track_index: usize, slot: usize, bypass: bool) {
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackFx { track_idx: track_index },
        );
        self.write_fx_bypass(track_index, slot, bypass);
        self.nav.commit_undo(before, "bypass effect");
    }

    /// [`Self::set_fx_bypass`] without the undo step.
    pub(crate) fn write_fx_bypass(&mut self, track_index: usize, slot: usize, bypass: bool) {
        let Some(track) = self.nav.tracks.get_mut(track_index) else { return };
        let Some(target) = track.fx_target() else { return };
        let Some(instance) = track.fx_chain.get_mut(slot) else { return };
        instance.bypass = bypass;
        let _ = self
            .engine
            .shared
            .mixer_command_tx
            .send(MixerCommand::SetFxBypass { target, slot, bypass });
    }
}

/// The controls `after` holds otherwise than `before`, as writes for
/// [`App::recall_fx_params`].
pub(crate) fn changes(before: &[f32], after: &[f32]) -> Vec<(usize, f32)> {
    after.iter().zip(before).enumerate().filter(|(_, (now, was))| now != was).map(|(control, (&now, _))| (control, now)).collect()
}
