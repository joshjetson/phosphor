//! Keys → the effect chain, and the panels behind its slots.
//!
//! Every edit goes through [`App::set_fx_param`] or [`App::set_fx_bypass`],
//! which change the mirror and tell the audio thread in the same breath.
//! Nothing here writes a parameter any other way, for the reason the
//! sequencer's ops exist: an edit that changes what is on the screen and not
//! what is in the signal path is the hardest kind of bug to see, because the
//! screen agrees with you.
//!
//! # The grammar
//!
//! ```text
//! chain list   j/k slot · enter open · b bypass · [ ] reorder · d remove · a add
//! eq panel     j/k band · h/l its frequency · H/L strides · 1-8 a band
//!              enter holds the band: j/k a control · h/l turns · H/L strides
//! list panels  j/k picks a knob · h/l adjusts · H/L strides
//!              enter holds it · esc lets go
//! a face       see `crate::app::device_keys`
//! ```
//!
//! The EQ's keys are the same at every width. They used to follow the
//! screen — bands across on a wide one, down on a narrow one, `h` and `j`
//! trading places between them — and a player who moved to a smaller window
//! found their fingers wrong. The panel now draws its bands as one strip
//! whatever the width, `j`/`k` walk it, and `h`/`l` and `H`/`L` are the two
//! things a band is turned for most: its frequency and its gain.
//!
//! A list panel is a *column* of knobs, so there is nothing to the left of a
//! control to move to and `h`/`l` adjust straight away; `enter` still holds,
//! because holding is what stops `j`/`k` walking off the control being
//! turned. Held, `h`/`l` always adjust — that is the fader's contract and it
//! does not move.

use super::*;

use phosphor_app::lfo::panel::Open;
use phosphor_app::state::{FxType, FxView};
use phosphor_dsp::fx::delay::PARAM_COUNT as DELAY_PARAMS;
use phosphor_dsp::fx::eq::{iso_step_down, iso_step_up, PARAM_COUNT};
use phosphor_dsp::fx::limiter::PARAM_COUNT as LIMITER_PARAMS;
use phosphor_dsp::fx::pitch::PARAM_COUNT as PITCH_PARAMS;
use phosphor_dsp::fx::reverb::PARAM_COUNT as REVERB_PARAMS;
use phosphor_dsp::fx::saturator::PARAM_COUNT as SATURATOR_PARAMS;
use phosphor_dsp::fx::tape::PARAM_COUNT as TAPE_PARAMS;
use phosphor_dsp::fx::time_processor::PARAM_COUNT as TIME_PARAMS;
use phosphor_dsp::fx::utility::PARAM_COUNT as UTILITY_PARAMS;
use phosphor_dsp::fx::vintage_sampler::PARAM_COUNT as VINTAGE_PARAMS;

pub(super) mod comp;
mod delay;
mod eq;
mod filter;
mod gate;
mod limiter;
mod pitch;
mod reverb;
mod saturator;
mod slot_key;
mod tape;
mod time;
mod tune;
mod tune_played;
mod utility;
mod vintage;
mod vocoder;

/// How far one press moves a gain, and how far a shifted one does.
///
/// The EQ's published steps: half a decibel is the finest move worth making
/// by ear, and three is the one a mix decision is made in.
pub(super) const GAIN_FINE: f32 = 0.5;
pub(super) const GAIN_COARSE: f32 = 3.0;

impl App {
    /// One key, in the chain list.
    pub(crate) fn handle_fx_chain_keys(&mut self, key: crossterm::event::KeyEvent) -> bool {
        // The effects browser over the chain takes its keys before this is
        // reached (see `handle_fx_browser_key`), wherever it was opened.
        // One cursor walks the combined rack: MIDI slots first — they lead
        // in the signal — then the audio inserts. `rack_slot_at` says which
        // half a position names.
        use crate::state::RackSlot;
        // A circle's rack is its chain alone, and a Dream layer's its chain
        // and its sends: no MIDI slots lead either.
        let on_loop = self.nav.chain_borrowed();
        let midi_len = if on_loop { 0 } else { self.nav.current_track().map_or(0, |t| t.midi_fx.len()) };
        let audio_len = self.nav.fx_chain_here().len();
        let len = self.nav.rack_len();
        let cursor = self.nav.clip_view.fx_cursor.min(len.saturating_sub(1));
        let here = self.nav.rack_slot_at(cursor);
        // The sends block has keys of its own: h/l turn a send.
        if matches!(here, Some(RackSlot::Send(_) | RackSlot::NewReturn)) && self.sends_block_key(here, key) {
            return true;
        }
        match key.code {
            KeyCode::Char('j') | KeyCode::Down if len > 0 => {
                self.nav.clip_view.fx_cursor = (cursor + 1).min(len - 1);
            }
            KeyCode::Char('k') | KeyCode::Up if len > 0 => {
                self.nav.clip_view.fx_cursor = cursor.saturating_sub(1);
            }
            KeyCode::Enter if len > 0 => match here {
                Some(RackSlot::Midi(slot)) => self.open_midi_fx_panel(slot),
                // One kept from before on a hardware synth's track (an
                // old song): said, not opened — `d` still takes it away.
                Some(RackSlot::Audio(_)) if self.nav.current_track().is_some_and(|t| t.external_out().is_some()) => {
                    self.flash(phosphor_app::midi_out::NO_AUDIO);
                }
                Some(RackSlot::Audio(slot)) => self.open_fx_panel(slot),
                Some(RackSlot::Lfo(slot)) => self.nav.lfo.open = Open::on(&self.nav.tracks, self.nav.track_cursor, slot),
                Some(RackSlot::Send(_) | RackSlot::NewReturn) | None => {}
            },
            // `m` and `b` are one switch: every other mutable thing in the
            // application answers to `m`, and a bypassed effect IS a muted
            // effect as far as the player's intent goes.
            KeyCode::Char('b') | KeyCode::Char('m') if len > 0 => match here {
                Some(RackSlot::Midi(slot)) => self.toggle_midi_fx_bypass(slot),
                Some(RackSlot::Audio(slot)) => self.toggle_fx_bypass(slot),
                Some(RackSlot::Lfo(slot)) => self.toggle_lfo_mute(self.nav.track_cursor, slot),
                Some(RackSlot::Send(_) | RackSlot::NewReturn) | None => {}
            },
            KeyCode::Char('[') if len > 1 => match here {
                Some(RackSlot::Audio(slot)) if slot > 0 => {
                    self.move_fx(slot, slot - 1);
                    self.nav.clip_view.fx_cursor = midi_len + slot - 1;
                }
                Some(RackSlot::Midi(_)) | Some(RackSlot::Audio(_)) => {
                    self.flash("midi fx lead the chain \u{2014} order is the signal's");
                }
                // An LFO is listed by its place, and a send by its return's:
                // neither has a place in the chain to move to.
                Some(RackSlot::Lfo(_) | RackSlot::Send(_) | RackSlot::NewReturn) | None => {}
            },
            KeyCode::Char(']') if len > 1 => match here {
                Some(RackSlot::Audio(slot)) if slot + 1 < audio_len => {
                    self.move_fx(slot, slot + 1);
                    self.nav.clip_view.fx_cursor = midi_len + slot + 1;
                }
                Some(RackSlot::Midi(_)) | Some(RackSlot::Audio(_)) => {
                    self.flash("midi fx lead the chain \u{2014} order is the signal's");
                }
                Some(RackSlot::Lfo(_) | RackSlot::Send(_) | RackSlot::NewReturn) | None => {}
            },
            KeyCode::Char('d') if len > 0 => match here {
                Some(RackSlot::Midi(slot)) => self.request_midi_fx_delete(slot),
                Some(RackSlot::Audio(slot)) => self.request_fx_delete(slot),
                Some(RackSlot::Lfo(slot)) => self.request_lfo_removal(self.nav.track_cursor, slot),
                Some(RackSlot::Send(_) | RackSlot::NewReturn) | None => {}
            },
            KeyCode::Char('y') => match here {
                Some(RackSlot::Lfo(slot)) => self.copy_lfo(self.nav.track_cursor, slot),
                Some(RackSlot::Midi(slot)) => self.copy_midi_fx(slot),
                Some(RackSlot::Audio(slot)) if !on_loop => self.copy_fx(slot),
                _ => return false,
            },
            KeyCode::Char('p') => match here {
                Some(RackSlot::Lfo(slot)) => self.paste_lfo(self.nav.track_cursor, slot),
                // A copied device goes to its own place in the chain, so
                // `p` on any MIDI slot pastes it; an audio effect goes after
                // the one under the cursor. An empty rack takes whichever
                // kind was copied, the audio effect first.
                Some(RackSlot::Midi(_)) => self.paste_midi_fx(),
                Some(RackSlot::Audio(slot)) if !on_loop => self.paste_fx(Some(slot)),
                None if !on_loop && self.nav.rack_copied.effect.is_some() => self.paste_fx(None),
                None => self.paste_midi_fx(),
                _ => return false,
            },
            // An effect's presets, as on its panel.
            KeyCode::Char('w' | 'W' | '*') => match here {
                Some(RackSlot::Audio(slot)) => return self.fx_sound_keys(key, slot),
                _ => return false,
            },
            // The whole chain, to put on another strip.
            KeyCode::Char('Y') if !on_loop => self.copy_chain(),
            KeyCode::Char('P') if !on_loop => self.paste_chain(),
            KeyCode::Char('a') => self.nav.open_fx_menu(),
            KeyCode::Char('c')
                if !on_loop
                    && (midi_len > 0
                        || self.nav.current_track().is_some_and(|t| {
                            self.print_follow(t) != phosphor_core::midi_fx::Follow::Off
                        })) =>
            {
                self.commit_midi_fx()
            }
            _ => return false,
        }
        true
    }

    /// Open a MIDI slot's panel in the wide pane.
    fn open_midi_fx_panel(&mut self, slot: usize) {
        let Some(plays) = self.nav.current_track().and_then(|t| t.midi_fx.get(slot)).map(|i| i.fx_type.in_signal_path()) else {
            return;
        };
        self.nav.clip_view.fx.open_midi(slot);
        self.nav.clip_view.clip_tab = ClipTab::Fx;
        self.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        let words = if plays {
            "j/k picks a knob, h/l adjusts \u{00b7} plays live and on playback"
        } else {
            "h/l picks the track whose keys light here"
        };
        self.status_message = Some((words.into(), std::time::Instant::now()));
    }

    pub(crate) fn toggle_midi_fx_bypass(&mut self, slot: usize) {
        let index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(index) else { return };
        let Some(instance) = track.midi_fx.get(slot) else { return };
        let (bypass, label, plays) = (!instance.bypass, instance.fx_type.label(), instance.fx_type.in_signal_path());
        self.set_midi_fx_bypass(index, slot, bypass);
        // The wingman is in no chain: its switch shows or hides its keys.
        let words = match (plays, bypass) {
            (true, _) => format!("{label}: {}", if bypass { "bypassed" } else { "in the chain" }),
            (false, true) => "wingman off \u{00b7} its keys are hidden".to_string(),
            (false, false) => self.wingman_words(index),
        };
        self.status_message = Some((words, std::time::Instant::now()));
    }

    /// The MIDI half of the delete flow: same modal, its own arm.
    fn request_midi_fx_delete(&mut self, slot: usize) {
        let Some(track) = self.nav.current_track() else { return };
        let Some(instance) = track.midi_fx.get(slot) else { return };
        let label = instance.fx_type.label();
        self.nav.clip_view.fx_cursor = slot;
        self.nav.confirm_modal.show(ConfirmKind::DeleteFx, &format!("remove {label} from the midi rack?"));
    }

    /// Open a slot's panel — or its face — in the wide pane, where there is
    /// room for it, and say how its keys go.
    pub(crate) fn open_fx_panel(&mut self, slot: usize) {
        let Some(fx_type) = self.nav.fx_chain_here().get(slot).map(|instance| instance.fx_type) else {
            return;
        };
        self.nav.clip_view.fx.open(slot);
        // A limiter opens on its gain: pushing it until the meter moves is
        // the first thing anyone does with one.
        if fx_type == FxType::Limiter {
            self.nav.clip_view.fx.band = phosphor_dsp::fx::limiter::PARAM_GAIN;
        }
        self.nav.clip_view.clip_tab = ClipTab::Fx;
        self.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        let words: String = if self.nav.face_here().is_some() {
            // Short enough to survive the mode tag at 60 columns.
            "j/k knob \u{00b7} h/l turn \u{00b7} v the panel".into()
        } else {
            match fx_type {
                FxType::Eq => "j/k band, h/l freq, enter holds for the rest".into(),
                FxType::Reverb | FxType::Delay => "j/k picks a knob, h/l adjusts, H/L strides".into(),
                FxType::Tape => "j/k picks a knob, h/l adjusts \u{00b7} speed moves the bump".into(),
                FxType::Compressor => "j/k picks, h/l adjusts \u{00b7} key is the last but one".into(),
                // Short enough to survive the mode tag at 60 columns.
                FxType::VintageSampler => "j/k picks, h/l adjusts \u{00b7} bw down for grit".into(),
                FxType::TimeProcessor => "j/k picks, h/l turns \u{00b7} sound row recalls".into(),
                FxType::PitchShifter => "j/k picks, h/l turns \u{00b7} H/L an octave".into(),
                FxType::Limiter => "h/l pushes the gain \u{00b7} j/k picks a knob".into(),
                FxType::Vocoder => "j/k picks, h/l turns \u{00b7} f holds the voice".into(),
                FxType::Filter | FxType::Saturator => "j/k picks, h/l turns \u{00b7} sound row recalls".into(),
                FxType::Gate => "j/k picks, h/l turns \u{00b7} key row picks a track".into(),
                FxType::Utility => "j/k picks, h/l turns \u{00b7} a wire as it starts".into(),
                // Short enough to survive the mode tag at 60 columns.
                FxType::Tune => "Tune follows your song \u{00b7} n notes \u{00b7} w sounds".into(),
                FxType::Plugin(id) => {
                    let live = self.nav.fx_chain_here().get(slot).and_then(|i| i.plugin.as_ref()?.live);
                    crate::ui::plugin_fx_hint(id, live)
                }
            }
        };
        self.status_message = Some((words, std::time::Instant::now()));
    }

    /// Close the effect's panel and go back to the chain it was opened from.
    pub(crate) fn close_fx_panel(&mut self) {
        self.nav.clip_view.fx.close();
        // A circle's panel has no instrument behind its effects: back to
        // its rack, on the tab its effects open on. A strip with no clips
        // goes back to its own page.
        if self.nav.strip_view() {
            self.nav.clip_view.clip_tab = ClipTab::Strip;
        } else if !self.nav.chain_borrowed() {
            self.nav.clip_view.clip_tab = ClipTab::InstConfig;
        }
        self.nav.clip_view.focus = ClipViewFocus::FxPanel;
    }

    pub(crate) fn toggle_fx_bypass(&mut self, slot: usize) {
        let Some(instance) = self.nav.fx_chain_here().get(slot) else { return };
        let (bypass, label) = (!instance.bypass, instance.fx_type.label());
        if self.nav.loop_fx().is_some() {
            self.loop_fx_bypass(slot, bypass);
        } else if self.nav.layer_rack().is_some() {
            self.layer_fx_bypass(slot, bypass);
        } else {
            self.set_fx_bypass(self.nav.track_cursor, slot, bypass);
        }
        self.flash(format!("{label}: {}", if bypass { "bypassed" } else { "in the chain" }));
    }

    /// Move a slot along the chain, on both sides.
    ///
    /// Order is the chain's meaning — an EQ before a compressor is a
    /// different sound from one after it — so this is an explicit move and
    /// never anything that could be mistaken for a sort.
    fn move_fx(&mut self, from: usize, to: usize) {
        let chain = self.nav.fx_chain_here();
        if from >= chain.len() || to >= chain.len() {
            return;
        }
        let label = chain[from].fx_type.label();
        let moved = if self.nav.loop_fx().is_some() {
            self.loop_fx_move(from, to)
        } else if self.nav.layer_rack().is_some() {
            self.layer_fx_move(from, to)
        } else {
            self.move_track_fx(from, to)
        };
        if !moved {
            return;
        }
        self.nav.clip_view.fx_cursor = to;
        // The open panel follows its slot rather than staying on a position
        // that now holds something else.
        if self.nav.clip_view.fx.slot == Some(from) {
            self.nav.clip_view.fx.slot = Some(to);
        }
        self.flash(format!("{label} \u{2192} slot {}", to + 1));
    }

    /// [`Self::move_fx`] on the cursor track's chain, as one undo step.
    fn move_track_fx(&mut self, from: usize, to: usize) -> bool {
        let index = self.nav.track_cursor;
        let undo_before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: index });
        let Some(track) = self.nav.tracks.get_mut(index) else { return false };
        let Some(target) = track.fx_target() else { return false };
        let slot = track.fx_chain.remove(from);
        track.fx_chain.insert(to, slot);
        track.follow_chain(phosphor_app::lfo::ChainEdit::Move { from, to });
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::MoveFx { target, from, to });
        self.nav.commit_undo(undo_before, "move effect");
        true
    }

    /// How many MIDI slots lead the rack the panels are on: none on a
    /// circle's.
    fn midi_rack_len(&self) -> usize {
        if self.nav.chain_borrowed() {
            return 0;
        }
        self.nav.current_track().map_or(0, |t| t.midi_fx.len())
    }

    /// Ask before taking an effect out. `u` brings it back, settings and
    /// all, but the modal stays: a chain is work, and a `d` that lands one
    /// row off should have to say what it is about to take.
    fn request_fx_delete(&mut self, slot: usize) {
        let Some(instance) = self.nav.fx_chain_here().get(slot) else { return };
        let label = instance.fx_type.label();
        self.nav.clip_view.fx_cursor = self.midi_rack_len() + slot;
        self.nav.confirm_modal.show(ConfirmKind::DeleteFx, &format!("remove {label} from slot {}?", slot + 1));
    }

    /// Take the effect out of the slot under the cursor, on both sides.
    /// The cursor walks the combined rack, so this routes to whichever half
    /// it is standing in.
    pub(crate) fn remove_fx_at_cursor(&mut self) {
        let index = self.nav.track_cursor;
        let cursor = self.nav.clip_view.fx_cursor;
        match self.nav.rack_slot_at(cursor) {
            Some(crate::state::RackSlot::Midi(slot)) => {
                self.remove_midi_fx(index, slot);
                let len = self.nav.rack_len();
                self.nav.clip_view.fx_cursor = cursor.min(len.saturating_sub(1));
                if self.nav.clip_view.fx.midi_slot == Some(slot) {
                    self.close_fx_panel();
                }
                self.status_message = Some(("midi effect removed (u to undo)".into(), std::time::Instant::now()));
            }
            Some(crate::state::RackSlot::Audio(slot)) => {
                // The audio path, with the mapped index.
                self.remove_audio_fx_at(index, slot);
            }
            // An LFO row asks its own question (`RemoveLfo`); a send is
            // closed by its own keys.
            Some(crate::state::RackSlot::Lfo(_) | crate::state::RackSlot::Send(_) | crate::state::RackSlot::NewReturn) | None => {}
        }
    }

    fn remove_audio_fx_at(&mut self, index: usize, slot: usize) {
        let removed = if self.nav.loop_fx().is_some() {
            self.loop_fx_remove(slot)
        } else if self.nav.layer_rack().is_some() {
            self.layer_fx_remove(slot)
        } else {
            self.remove_track_fx(index, slot)
        };
        let Some(label) = removed else { return };
        let len = self.nav.fx_chain_here().len();
        let midi_len = self.midi_rack_len();
        self.nav.clip_view.fx_cursor = (midi_len + slot.min(len.saturating_sub(1))).min(self.nav.rack_len().saturating_sub(1));
        // A panel open on the slot that just went is a panel showing an
        // effect that no longer exists.
        match self.nav.clip_view.fx.slot {
            Some(open) if open == slot => self.close_fx_panel(),
            Some(open) if open > slot => self.nav.clip_view.fx.slot = Some(open - 1),
            _ => {}
        }
        self.flash(format!("{label} removed (u to undo)"));
    }

    /// Take effect `slot` off track `index`'s chain as one undo step.
    /// Answers what it was called.
    fn remove_track_fx(&mut self, index: usize, slot: usize) -> Option<std::borrow::Cow<'static, str>> {
        let undo_before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: index });
        let track = self.nav.tracks.get_mut(index)?;
        if slot >= track.fx_chain.len() {
            return None;
        }
        let target = track.fx_target()?;
        let label = track.fx_chain.remove(slot).fx_type.label();
        track.follow_chain(phosphor_app::lfo::ChainEdit::Remove(slot));
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::RemoveFx { target, slot });
        self.nav.commit_undo(undo_before, "remove effect");
        Some(label)
    }

    // ── The panel ──

    /// One key, in an effect's panel or face.
    pub(crate) fn handle_fx_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        if self.nav.clip_view.fx.midi_slot.is_some() {
            self.handle_midi_fx_panel_keys(key);
            return;
        }
        if !self.nav.clip_view.fx.locked && self.device_keys(key) {
            return;
        }
        // The sound keys every device answers: `w` presets, `W` save, `*`
        // star — on the panel and the face alike.
        let slot = self.nav.clip_view.fx.slot;
        if !self.nav.clip_view.fx.locked && slot.is_some_and(|slot| self.fx_sound_keys(key, slot)) {
            return;
        }
        // What every built-in effect's panel shows of the signal through
        // it, on its face or its panel.
        if key.code == KeyCode::Char('i') && !matches!(self.open_fx_type(), Some(FxType::Plugin(_)) | None) {
            return self.step_analyser_view();
        }
        // The EQ's band switch, the same on its face and its panel, held
        // or not.
        if key.code == KeyCode::Char('o') && self.open_fx_type() == Some(FxType::Eq) {
            return self.toggle_eq_band();
        }
        if self.nav.face_here().is_some() {
            self.handle_face_keys(key);
            return;
        }
        match self.open_fx_type() {
            Some(FxType::Reverb) => self.handle_knob_panel_keys(key, REVERB_PARAMS, Self::adjust_reverb_control),
            Some(FxType::Delay) => self.handle_knob_panel_keys(key, DELAY_PARAMS, Self::adjust_delay_control),
            Some(FxType::Compressor) => self.handle_comp_panel_keys(key),
            Some(FxType::Tape) => self.handle_knob_panel_keys(key, TAPE_PARAMS, Self::adjust_tape_control),
            Some(FxType::VintageSampler) => self.handle_knob_panel_keys(key, VINTAGE_PARAMS, Self::adjust_vintage_control),
            Some(FxType::TimeProcessor) => self.handle_knob_panel_keys(key, TIME_PARAMS, Self::adjust_time_control),
            Some(FxType::PitchShifter) => self.handle_knob_panel_keys(key, PITCH_PARAMS, Self::adjust_pitch_control),
            Some(FxType::Limiter) => self.handle_limiter_panel_keys(key),
            Some(FxType::Vocoder) => self.handle_vocoder_panel_keys(key),
            Some(FxType::Filter) => self.handle_filter_panel_keys(key),
            Some(FxType::Saturator) => self.handle_knob_panel_keys(key, SATURATOR_PARAMS, Self::adjust_saturator_control),
            Some(FxType::Gate) => self.handle_gate_panel_keys(key),
            Some(FxType::Utility) => self.handle_knob_panel_keys(key, UTILITY_PARAMS, Self::adjust_utility_control),
            Some(FxType::Tune) => self.handle_tune_panel_keys(key),
            Some(FxType::Plugin(id)) => self.handle_plugin_fx_keys(key, id),
            Some(FxType::Eq) => self.handle_eq_panel_keys(key),
            None => {}
        }
    }

    /// The type of the effect whose panel is open, if one is.
    pub(crate) fn open_fx_type(&self) -> Option<FxType> {
        self.nav.open_fx_type()
    }

    /// The control of the open effect's panel the cursor is on, as the
    /// effect numbers its parameters: the EQ's band and row, a list's row.
    /// On the EQ's face it is the knob under the cursor, so typing a value,
    /// `~` and `M` all land where the cursor shows.
    /// `None` on the compressor's key rows, which choose a track rather
    /// than set a parameter, on the EQ face's band knob, which picks rather
    /// than sets, and with no audio effect's panel open.
    pub(crate) fn fx_param_here(&self) -> Option<usize> {
        let view = &self.nav.clip_view.fx;
        Some(match self.open_fx_type()? {
            FxType::Eq if self.nav.face_here().is_some() => match view.face_knob {
                0 => return None,
                knob if knob == crate::ui::fx::EQ_FACE_KNOBS.len() - 1 => PARAM_COUNT - 1,
                knob => view.band.min(FxView::TRIM - 1) * FxView::CONTROLS + knob - 1,
            },
            FxType::Eq if view.band >= FxView::TRIM => PARAM_COUNT - 1,
            FxType::Eq => view.band * FxView::CONTROLS + view.control,
            FxType::Reverb => view.band.min(REVERB_PARAMS - 1),
            FxType::Delay => view.band.min(DELAY_PARAMS - 1),
            FxType::Tape => view.band.min(TAPE_PARAMS - 1),
            FxType::VintageSampler => view.band.min(VINTAGE_PARAMS - 1),
            FxType::TimeProcessor => view.band.min(TIME_PARAMS - 1),
            FxType::PitchShifter => view.band.min(PITCH_PARAMS - 1),
            // The listen row is not a control.
            FxType::Limiter => Some(view.band).filter(|&row| row < LIMITER_PARAMS)?,
            FxType::Compressor => Some(view.band).filter(|&row| row < phosphor_dsp::fx::compressor::PARAM_COUNT)?,
            // Nor is the vocoder's key row.
            FxType::Vocoder => Some(view.band).filter(|&row| row < phosphor_dsp::fx::vocoder::PARAM_COUNT)?,
            FxType::Filter => Some(view.band).filter(|&row| row < phosphor_dsp::fx::filter::PARAM_COUNT)?,
            FxType::Saturator => view.band.min(SATURATOR_PARAMS - 1),
            // Nor are the gate's key and listen rows.
            FxType::Gate => Some(view.band).filter(|&row| row < phosphor_dsp::fx::gate::PARAM_COUNT)?,
            FxType::Utility => view.band.min(UTILITY_PARAMS - 1),
            // The strip's cursor is its note's own control.
            FxType::Tune => view.band.min(phosphor_dsp::fx::tune::PARAM_COUNT - 1),
            FxType::Plugin(_) => view.band,
        })
    }

    /// The slot's parameters, if a panel is open on one.
    pub(crate) fn fx_params(&self) -> Option<&[f32]> {
        let slot = self.nav.clip_view.fx.slot?;
        Some(self.nav.fx_chain_here().get(slot)?.params.as_slice())
    }

    /// How many knobs the open effect's panel lists, the compressor's key
    /// rows among them: what a face pages through.
    pub(crate) fn fx_row_count(&self) -> usize {
        match self.open_fx_type() {
            Some(FxType::Reverb) => REVERB_PARAMS,
            Some(FxType::Delay) => DELAY_PARAMS,
            Some(FxType::Compressor) => crate::ui::fx::COMP_ROWS,
            Some(FxType::Tape) => TAPE_PARAMS,
            Some(FxType::VintageSampler) => VINTAGE_PARAMS,
            Some(FxType::TimeProcessor) => TIME_PARAMS,
            Some(FxType::PitchShifter) => PITCH_PARAMS,
            Some(FxType::Limiter) => crate::ui::fx::LIMITER_ROWS,
            Some(FxType::Vocoder) => crate::ui::fx::VOC_ROWS,
            Some(FxType::Filter) => crate::ui::fx::FILTER_ROWS,
            Some(FxType::Saturator) => SATURATOR_PARAMS,
            Some(FxType::Gate) => crate::ui::fx::GATE_ROWS,
            Some(FxType::Utility) => UTILITY_PARAMS,
            Some(FxType::Tune) => crate::ui::fx::TUNE_ROWS,
            _ => 0,
        }
    }

    /// Turn the open list effect's row under the cursor, by its own law.
    pub(crate) fn adjust_fx_row(&mut self, delta: i32, coarse: bool) {
        match self.open_fx_type() {
            Some(FxType::Reverb) => self.adjust_reverb_control(delta, coarse),
            Some(FxType::Delay) => self.adjust_delay_control(delta, coarse),
            Some(FxType::Compressor) => self.adjust_comp_control(delta, coarse),
            Some(FxType::Tape) => self.adjust_tape_control(delta, coarse),
            Some(FxType::VintageSampler) => self.adjust_vintage_control(delta, coarse),
            Some(FxType::TimeProcessor) => self.adjust_time_control(delta, coarse),
            Some(FxType::PitchShifter) => self.adjust_pitch_control(delta, coarse),
            Some(FxType::Limiter) => self.adjust_limiter_control(delta, coarse),
            Some(FxType::Vocoder) => self.adjust_vocoder_control(delta, coarse),
            Some(FxType::Filter) => self.adjust_filter_control(delta, coarse),
            Some(FxType::Saturator) => self.adjust_saturator_control(delta, coarse),
            Some(FxType::Gate) => self.adjust_gate_control(delta, coarse),
            Some(FxType::Utility) => self.adjust_utility_control(delta, coarse),
            Some(FxType::Tune) => self.adjust_tune_control(delta, coarse),
            _ => {}
        }
    }
}

// ── The panels that are a column of knobs ──

impl App {
    /// One key, in a panel that is a column of knobs: the reverb's, the
    /// delay's, the tape's and the vintage sampler's. `count` is how many
    /// knobs it has and `adjust` turns the one under the cursor.
    ///
    /// A column rather than a grid, so `j`/`k` pick and `h`/`l` turn.
    /// `enter` still holds, and holding is not decoration: it is what stops
    /// `j`/`k` walking off the control a hand is in the middle of turning.
    /// One handler for all of them, so the grammar cannot drift apart.
    fn handle_knob_panel_keys(&mut self, key: crossterm::event::KeyEvent, count: usize, adjust: fn(&mut Self, i32, bool)) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('H') => adjust(self, -1, true),
            KeyCode::Char('L') => adjust(self, 1, true),
            KeyCode::Char('h') | KeyCode::Left => adjust(self, -1, shift),
            KeyCode::Char('l') | KeyCode::Right => adjust(self, 1, shift),
            KeyCode::Char('j') | KeyCode::Down => {
                self.nav.clip_view.fx.move_cursor(1, count);
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.nav.clip_view.fx.move_cursor(-1, count);
            }
            KeyCode::Enter => self.toggle_fx_hold(),
            KeyCode::Esc | KeyCode::Char('q') => {
                if self.nav.clip_view.fx.locked {
                    self.nav.clip_view.fx.locked = false;
                    self.status_message = None;
                } else {
                    self.close_fx_panel();
                }
            }
            KeyCode::Char('b') | KeyCode::Char('m') => {
                let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
                self.toggle_fx_bypass(slot);
            }
            _ => {}
        }
    }

    /// Enter on a list panel: hold the knob, or let it go.
    fn toggle_fx_hold(&mut self) {
        if self.nav.clip_view.fx.locked {
            self.nav.clip_view.fx.locked = false;
            self.status_message = None;
        } else {
            self.nav.clip_view.fx.locked = true;
            self.status_message = Some(("held: h/l adjusts, H/L strides, esc lets go".into(), std::time::Instant::now()));
        }
    }

    /// How many knobs the open MIDI effect's panel has; zero with none open.
    pub(crate) fn midi_fx_param_count(&self) -> usize {
        self.nav
            .clip_view
            .fx
            .midi_slot
            .and_then(|slot| self.nav.current_track()?.midi_fx.get(slot).map(|i| i.fx_type))
            .map_or(0, |t| t.params().len())
    }

    /// The MIDI-effect panel: a knob list, the reverb panel's manners.
    fn handle_midi_fx_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        if let Some(slot) = self.open_wingman_slot() {
            return self.handle_wingman_panel_keys(key, slot);
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let count = self.midi_fx_param_count();
        match key.code {
            KeyCode::Char('H') => self.adjust_midi_fx_control(-1, true),
            KeyCode::Char('L') => self.adjust_midi_fx_control(1, true),
            KeyCode::Char('h') | KeyCode::Left => self.adjust_midi_fx_control(-1, shift),
            KeyCode::Char('l') | KeyCode::Right => self.adjust_midi_fx_control(1, shift),
            KeyCode::Char('j') | KeyCode::Down => {
                self.nav.clip_view.fx.move_cursor(1, count);
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.nav.clip_view.fx.move_cursor(-1, count);
            }
            KeyCode::Enter => self.toggle_fx_hold(),
            KeyCode::Esc | KeyCode::Char('q') => {
                if self.nav.clip_view.fx.pad_learn.is_some() {
                    self.nav.clip_view.fx.pad_learn = None;
                    self.flash("pad learn cancelled \u{00b7} the pads are as they were");
                } else if self.nav.clip_view.fx.locked {
                    self.nav.clip_view.fx.locked = false;
                    self.status_message = None;
                } else {
                    self.close_fx_panel();
                }
            }
            KeyCode::Char('b') | KeyCode::Char('m') => {
                let slot = self.nav.clip_view.fx.midi_slot.unwrap_or(0);
                self.toggle_midi_fx_bypass(slot);
            }
            KeyCode::Char(c @ '1'..='4') => {
                let slot = self.nav.clip_view.fx.midi_slot.unwrap_or(0);
                self.apply_arp_preset(slot, c as usize - '1' as usize);
            }
            KeyCode::Char(c @ ('g' | 'G' | 'x' | 'r')) => {
                let slot = self.nav.clip_view.fx.midi_slot.unwrap_or(0);
                self.tonnetz_key(slot, c);
            }
            KeyCode::Char('e') => {
                let slot = self.nav.clip_view.fx.midi_slot.unwrap_or(0);
                let is_chord = self
                    .nav
                    .current_track()
                    .and_then(|t| t.midi_fx.get(slot))
                    .is_some_and(|i| i.fx_type == crate::state::MidiFxType::Chord);
                if is_chord {
                    self.open_prog_editor(slot);
                }
            }
            _ => {}
        }
    }

    /// One of the arp's factory feels, as one undo step.
    /// `pub(crate)` with a test alias below, so the battery can press the
    /// number keys' handler directly.
    pub(crate) fn apply_arp_preset(&mut self, slot: usize, index: usize) {
        use crate::state::{MidiFxType, ARP_PRESETS};
        let track_idx = self.nav.track_cursor;
        let is_arp =
            self.nav.tracks.get(track_idx).and_then(|t| t.midi_fx.get(slot)).is_some_and(|i| i.fx_type == MidiFxType::Arp);
        if !is_arp {
            return;
        }
        let Some(&(name, settings)) = ARP_PRESETS.get(index) else { return };
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMidiFx { track_idx });
        for (param, value) in settings {
            self.write_midi_fx_param(track_idx, slot, param, value);
        }
        self.nav.commit_undo(before, "arp preset");
        self.flash(format!("arp: {name}"));
    }

    /// Turn the MIDI-effect control under the cursor. Selectors — style,
    /// rate, octaves, latch — step by one and stop at the ends; the
    /// percentages stride under shift.
    fn adjust_midi_fx_control(&mut self, direction: i32, stride: bool) {
        let track_idx = self.nav.track_cursor;
        let Some(slot) = self.nav.clip_view.fx.midi_slot else { return };
        let row = self.nav.clip_view.fx.band;
        let Some(instance) = self.nav.tracks.get(track_idx).and_then(|t| t.midi_fx.get(slot)) else {
            return;
        };
        let fx_type = instance.fx_type;
        let Some(info) = fx_type.params().get(row) else { return };
        let current = instance.params.get(row).copied().unwrap_or(info.default);
        // Ranges up to ten wide are selectors; the rest are values.
        let step = if info.max - info.min <= 10.0 {
            1.0
        } else if stride {
            10.0
        } else {
            1.0
        };
        let value = (current + step * direction as f32).clamp(info.min, info.max);
        self.set_midi_fx_param(track_idx, slot, row, value);
        let shown = fx_type.value_text(row, value);
        self.flash(format!("{}: {shown}", info.name));
    }
}

/// A frequency moved along the ISO sixth-octave centres, so the readout is
/// always a number a manual would print: one centre a press, an octave of
/// them a stride.
fn iso_step(hz: f32, delta: i32, coarse: bool) -> f32 {
    let mut next = f64::from(hz);
    for _ in 0..if coarse { 6 } else { 1 } {
        next = if delta > 0 { iso_step_up(next) } else { iso_step_down(next) };
    }
    next as f32
}

/// A value moved `presses` steps along a table of round values, from the
/// nearest step to where it is: from between two, a press up lands on the
/// step above and a press down on the one below. The pitch shifter's glide
/// and Tune's speed walk their tables this way.
fn table_step(table: &[f32], value: f32, presses: i32) -> f32 {
    let above = table.iter().position(|&s| s >= value).unwrap_or(table.len() - 1) as i32;
    let between_going_up = table[above as usize] != value && presses > 0;
    table[(above + presses - i32::from(between_going_up)).clamp(0, table.len() as i32 - 1) as usize]
}

/// A counted control moved one place along its own list, stopping at both
/// ends.
fn step_list(current: f32, delta: i32, len: usize) -> f32 {
    (current.round() as i32 + delta).clamp(0, len as i32 - 1) as f32
}
