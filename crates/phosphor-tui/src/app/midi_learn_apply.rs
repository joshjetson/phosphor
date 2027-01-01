//! A learned control, moving.
//!
//! Every move goes through the function the keys use for the same control —
//! `step_mix` for a track's strip, the panel's own setter for an instrument,
//! the transport's own toggles — so a knob on a controller has the keys'
//! undo (a sweep is one step), the keys' readout and the keys' refusals.
//!
//! **Absolute knobs pick up.** A knob that is not where the control is does
//! nothing until it reaches it, the deck's soft takeover
//! ([`phosphor_app::surface::fader::Pickup`]) on the control's own rungs
//! ([`phosphor_app::midi_learn::ladder`]). Until it has, the bottom bar says
//! which way to turn it. A relative encoder has nothing to catch: it steps.
//! A control an automation lane is playing has nothing to catch either:
//! the knob takes it over where it is, from its first message — except
//! while knob moves are being written, when it picks up the value the lane
//! plays, so no jump is written into the song.

use super::*;

use phosphor_app::midi_learn::ladder::{self, Ladder};
use phosphor_app::midi_learn::{Button, Input, Mix, Move, Target};
use phosphor_app::plugins::{self, PluginId};
use phosphor_app::state::FxType;

impl App {
    /// Binding `index`, resolved to `target` for the selected track, sent
    /// `input`.
    pub(crate) fn apply_learned(&mut self, index: usize, target: Target, input: Input) {
        let value = match input {
            Input::Value(value) => value,
            Input::Press => return self.press_learned(target),
            Input::Release => return,
        };
        // A button that sends a control change: pressed is anything but
        // zero, and letting go sends nothing a switch should act on.
        if target.is_button() {
            if value > 0 {
                self.press_learned(target);
            }
            return;
        }
        // A learned knob on a frozen track's patch or plugin asks to
        // unfreeze it; on the mix it is live.
        if target.panel_owner().is_some() && self.ask_unfreeze_to_edit(self.nav.track_cursor) {
            return;
        }
        let Some(binding) = self.nav.midi_learn.map.binding_mut(index) else { return };
        let (step, settled) = binding.watch.read(&mut binding.style, value);
        if settled {
            let _ = self.save_midi_map();
        }
        match (target, step) {
            (Target::Mix(mix), Move::To(position)) => self.move_learned_mix(index, mix, position),
            (Target::Mix(mix), Move::By(clicks)) => {
                self.step_mix(self.nav.track_cursor, mix, clicks);
            }
            (Target::Instrument { param, .. }, Move::To(position)) => {
                self.move_learned_control(index, target, param, position);
            }
            (Target::Instrument { param, .. }, Move::By(clicks)) => self.nudge_learned_control(param, clicks),
            (Target::Plugin { plugin, param }, step) => self.move_learned_plugin(index, target, plugin, param, step),
            (Target::Button(_), _) => {}
        }
    }

    /// A switch, pressed.
    fn press_learned(&mut self, target: Target) {
        let Target::Button(button) = target else { return };
        match button {
            Button::PlayPause => self.toggle_play_pause(),
            Button::Stop => self.handle_space_action(SpaceAction::Stop),
            Button::Record => self.handle_space_action(SpaceAction::ToggleRecord),
            Button::Keep => self.handle_space_action(SpaceAction::KeepPlayed),
            Button::Metronome => {
                self.handle_space_action(SpaceAction::ToggleMetronome);
                let on = self.engine.transport.is_metronome_on();
                self.flash(if on { "metronome on" } else { "metronome off" });
            }
            // The loop switch itself, as Enter in the loop editor throws it —
            // not the space menu's `l`, which opens the editor.
            Button::Loop => {
                self.nav.loop_editor.toggle_enabled();
                self.sync_loop_to_transport();
                self.log_transport_state();
                self.flash(if self.nav.loop_editor.enabled { "loop on" } else { "loop off" });
            }
            Button::NextTrack => self.step_selected_track(1),
            Button::PreviousTrack => self.step_selected_track(-1),
            Button::NextPatch => self.step_dream_live(true),
            Button::PreviousPatch => self.step_dream_live(false),
            Button::LayerHold(layer) => self.hold_dream_live(usize::from(layer)),
        }
    }

    /// The next or previous track, selected as Enter on its label selects
    /// it, so the keyboard plays it: a learned pad's, and ↑/↓ while the
    /// computer keyboard plays.
    pub(crate) fn step_selected_track(&mut self, delta: i32) {
        // Over the rows the pane shows, as j/k walk them: a folded group's
        // tracks are passed over.
        let here = self.nav.track_cursor;
        let next = if delta > 0 { self.nav.next_shown(here) } else { self.nav.prev_shown(here) };
        let idx = next.unwrap_or(here);
        self.select_track(idx);
        self.nav.keep_cursor_in_view();
        let name = self.nav.tracks.get(idx).map_or_else(String::new, |t| t.name.clone());
        self.flash(format!("track {}: {name}", idx + 1));
    }

    /// Where the selected track's strip control is, on its ladder.
    fn mix_rung(&self, mix: Mix) -> Option<i32> {
        let track = self.nav.tracks.get(self.nav.track_cursor)?;
        Some(match mix {
            Mix::Volume => ladder::volume_rung(track.volume_db()),
            Mix::Pan => ladder::pan_rung(track.pan),
            Mix::Send(slot) => ladder::send_rung(track.send(slot)),
            Mix::Eq(knob) => knob.rung(&track.eq),
        })
    }

    /// An absolute knob on the selected track's fader, pan or send.
    fn move_learned_mix(&mut self, index: usize, mix: Mix, position: u8) {
        let ladder = match mix {
            Mix::Volume => Ladder::Volume,
            Mix::Pan => Ladder::Pan,
            Mix::Send(_) => Ladder::Send,
            Mix::Eq(knob) => Ladder::Choices(knob.rungs()),
        };
        let Some(current) = self.mix_rung(mix) else { return };
        let rung_of = |value: f32| match mix {
            Mix::Volume => ladder::volume_rung(phosphor_dsp::meter::db_of(value)),
            Mix::Pan => ladder::pan_rung(value),
            Mix::Send(_) => ladder::send_rung(value),
            // The EQ's knobs take no lanes.
            Mix::Eq(_) => current,
        };
        let Some(wanted) = self.take_over(index, Target::Mix(mix), (position, ladder, current), &rung_of) else { return };
        // Usually one call. A send opening from silence lands on its floor
        // whatever it was asked for, and then the rest of the way.
        let track = self.nav.track_cursor;
        for _ in 0..3 {
            let Some(now) = self.mix_rung(mix) else { return };
            if now == wanted {
                break;
            }
            self.step_mix(track, mix, wanted - now);
        }
        self.leave_held(index, Target::Mix(mix), self.mix_rung(mix));
    }

    /// Where the selected track's instrument control is, and on which
    /// ladder: a selector's choices, or a knob's 128 positions.
    fn control_rung(&self, param: usize) -> Option<(Ladder, i32)> {
        let view = self.nav.panel()?;
        let value = *view.params.get(param)?;
        // The choices the player can reach, so a drum rack's kit knob sweeps
        // past the retired kits as the keys do.
        Some(match phosphor_app::discrete::played_positions(view.instrument, param) {
            Some(choices) => (
                Ladder::Choices(choices.len()),
                phosphor_app::discrete::nearest(&choices, value) as i32,
            ),
            None => (Ladder::Knob, ladder::knob_rung(value)),
        })
    }

    /// An absolute knob on an instrument control.
    fn move_learned_control(&mut self, index: usize, target: Target, param: usize, position: u8) {
        let Some((ladder, current)) = self.control_rung(param) else { return };
        // A selector takes no lane; a knob's value is its place.
        let rung_of = |value: f32| if matches!(ladder, Ladder::Knob) { ladder::knob_rung(value) } else { current };
        let Some(wanted) = self.take_over(index, target, (position, ladder, current), &rung_of) else { return };
        // Caught on the rung it is already on: nothing to write, and a knob
        // touched should not nudge a value it has not moved off.
        if wanted != current {
            let value = match ladder {
                Ladder::Choices(_) => self.nav.panel().and_then(|view| {
                    let choices = phosphor_app::discrete::played_positions(view.instrument, param)?;
                    choices.get(wanted as usize).or_else(|| choices.last()).copied()
                }),
                _ => Some(wanted as f32 / 127.0),
            };
            if let Some(value) = value {
                if self.nav.set_synth_param(param, value).is_some() {
                    self.send_panel_param(param);
                }
            }
        }
        self.leave_held(index, target, self.control_rung(param).map(|(_, rung)| rung));
        self.say_control(param);
    }

    /// A relative encoder on an instrument control: a selector a choice per
    /// click, a knob a 127th of its travel.
    fn nudge_learned_control(&mut self, param: usize, clicks: i32) {
        let Some(view) = self.nav.panel() else { return };
        if phosphor_app::discrete::is_discrete(view.instrument, param) {
            for _ in 0..clicks.unsigned_abs() {
                self.nav.nudge_synth_param(param, clicks.signum() as f32);
            }
        } else {
            self.nav.nudge_synth_param(param, clicks as f32 / 127.0);
        }
        self.send_panel_param(param);
        self.say_control(param);
    }

    /// A plugin's control, found by the plugin's own id: the selected
    /// track's instrument's when that is the plugin, else the first insert
    /// holding it, moved the way the panel's own keys move it.
    fn move_learned_plugin(&mut self, index: usize, target: Target, plugin: PluginId, param: u32, step: Move) {
        let Some(layout) = plugins::layout(plugin) else { return };
        let Some(control) = layout.index_of(param) else { return };
        let Some(track) = self.nav.current_track() else { return };
        if track.instrument_type == Some(InstrumentType::Plugin(plugin)) {
            return match step {
                Move::To(position) => self.move_learned_control(index, target, control, position),
                Move::By(clicks) => self.nudge_learned_control(control, clicks),
            };
        }
        let Some(slot) = track.fx_chain.iter().position(|s| s.fx_type == FxType::Plugin(plugin)) else { return };
        let Some(&plain) = track.fx_chain[slot].params.get(control) else { return };
        let p = &layout.params[control];
        let plain = f64::from(plain);
        // A stepped control climbs its positions; any other its knob's 128.
        let stride = p.stride(127.0);
        let (ladder, current) = if p.steps > 1 {
            (Ladder::Choices(p.steps as usize), ((plain - p.min) / stride).round() as i32)
        } else {
            (Ladder::Knob, ladder::knob_rung(p.normalise(plain)))
        };
        let track_idx = self.nav.track_cursor;
        let value = match step {
            Move::To(position) => {
                // A stepped control takes no lane; a knob's value is its
                // place along the plugin's range.
                let rung_of = |value: f32| if p.steps > 1 { current } else { ladder::knob_rung(p.normalise(f64::from(value))) };
                let Some(wanted) = self.take_over(index, target, (position, ladder, current), &rung_of) else { return };
                (wanted != current).then(|| p.min + f64::from(wanted) * stride)
            }
            Move::By(clicks) => Some(plain + f64::from(clicks) * stride),
        };
        if let Some(value) = value {
            let value = value.clamp(p.min.min(p.max), p.max.max(p.min));
            self.set_fx_param(track_idx, slot, control, value as f32);
        }
        let now = self.nav.current_track().and_then(|t| t.fx_chain.get(slot)?.params.get(control).copied());
        if let Some(now) = now {
            let rung = if p.steps > 1 { ((f64::from(now) - p.min) / stride).round() as i32 } else { ladder::knob_rung(p.normalise(f64::from(now))) };
            self.leave_held(index, target, Some(rung));
            let key = self.nav.current_track().and_then(|t| t.fx_chain.get(slot)?.plugin.as_ref()?.live);
            let reading = crate::ui::plugin_value_text(key, control, p, f64::from(now));
            self.flash(format!("{}: {reading}", p.name));
        }
    }

    /// The bottom bar's word on a control a knob just moved — the panel may
    /// be nowhere on screen.
    fn say_control(&mut self, param: usize) {
        let Some(view) = self.nav.panel() else { return };
        let instrument = view.instrument;
        let name = phosphor_app::param_names::control_name(instrument, view.params, param)
            .unwrap_or_else(|| "control".into());
        // Read as the panel reads it, so the bottom bar and the panel say the
        // same thing.
        let reading = crate::ui::selector_label(&self.nav, Some(instrument), view.params, param)
            .unwrap_or_else(|| crate::ui::value_text(Some(instrument), view.params, param, view.plugin));
        self.flash(format!("{name}: {reading}"));
    }

    /// The pickup, for binding `index` holding `target` on the selected
    /// track, now at `current`. The rung the knob asks for once it is in
    /// control; `None` while it is still on its way, with the way said.
    ///
    /// A control an automation lane plays is taken over at once, where the
    /// knob is, from its first message — the lane overridden, as Ableton
    /// does: there is no setting under the lane for the knob to catch.
    /// While knob moves are being written, though, a jump would be written
    /// into the song: the knob picks up the value the lane plays first
    /// (Ableton's pick-up), `rung_of` placing that value on the ladder.
    fn take_over(
        &mut self,
        index: usize,
        target: Target,
        (position, ladder, current): (u8, Ladder, i32),
        rung_of: &dyn Fn(f32) -> i32,
    ) -> Option<i32> {
        let track = self.nav.track_cursor;
        if let Some(lane) = self.lane_param(target).filter(|&p| self.nav.lane_plays(track, p)) {
            let heard = self.nav.automation.record.writing().then(|| self.nav.heard_now(track, lane)).flatten();
            let binding = self.nav.midi_learn.map.binding_mut(index)?;
            match heard.map(rung_of) {
                // Caught when the move from where the knob was passes the
                // value heard — a knob already writing always does.
                Some(heard) => {
                    binding.pickup.release();
                    if !binding.pickup.follow(position, |p| ladder.rung_at(p), heard) {
                        return self.say_pick_up(target, ladder.rung_at(position), heard);
                    }
                }
                None => binding.pickup.take(position),
            }
            self.nav.take_over_lane(track, lane);
            return Some(ladder.rung_at(position));
        }
        let binding = self.nav.midi_learn.map.binding_mut(index)?;
        // Another track, another instrument's control, or the value moved
        // by something else since the knob let go of it: catch it again.
        if binding.held.is_some_and(|held| held != (track, target, current)) {
            binding.pickup.release();
        }
        if binding.pickup.follow(position, |p| ladder.rung_at(p), current) {
            return Some(ladder.rung_at(position));
        }
        binding.held = Some((track, target, current));
        self.say_pick_up(target, ladder.rung_at(position), current)
    }

    /// The bottom bar's way to the value a knob on `target` has to catch:
    /// it asks for rung `asks`, the control is on `at`. Answers nothing to
    /// write.
    fn say_pick_up(&mut self, target: Target, asks: i32, at: i32) -> Option<i32> {
        let way = if asks < at { "up" } else { "down" };
        self.flash(format!("{} \u{00b7} turn {way} to pick it up", self.nav.learn_label(target)));
        None
    }

    /// The control `target` moves on the selected track, as a lane names
    /// it: a strip control, the instrument's, or an insert plugin's.
    fn lane_param(&self, target: Target) -> Option<phosphor_app::envelope::Param> {
        use phosphor_app::lfo::Target as Control;
        let control = match target {
            Target::Mix(Mix::Volume) => Control::Volume,
            Target::Mix(Mix::Pan) => Control::Pan,
            Target::Mix(Mix::Send(slot)) => Control::Send(slot),
            Target::Instrument { param, .. } => Control::Instrument(param),
            Target::Plugin { plugin, param } => {
                let control = plugins::layout(plugin)?.index_of(param)?;
                let track = self.nav.current_track()?;
                if track.instrument_type == Some(InstrumentType::Plugin(plugin)) {
                    Control::Instrument(control)
                } else {
                    let slot = track.fx_chain.iter().position(|s| s.fx_type == FxType::Plugin(plugin))?;
                    Control::Effect { slot, param: control }
                }
            }
            Target::Mix(Mix::Eq(_)) | Target::Button(_) => return None,
        };
        Some(phosphor_app::envelope::Param::Control(control))
    }

    /// What the knob left the control at, so a change from anywhere else is
    /// noticed and the knob made to catch it again.
    fn leave_held(&mut self, index: usize, target: Target, rung: Option<i32>) {
        let track = self.nav.track_cursor;
        if let (Some(binding), Some(rung)) = (self.nav.midi_learn.map.binding_mut(index), rung) {
            binding.held = Some((track, target, rung));
        }
    }
}
