//! MIDI learn: teaching a controller's knobs and pads, and the list of what
//! they have been taught.
//!
//! `M` on a control — an instrument panel's row, a track's fader, pan or
//! send, the transport's record, loop or metronome switch — arms a learn
//! for it. The bottom bar asks for a knob or a pad, and the next one that
//! speaks from any port but the deck's is bound. The list (`spc+c`) shows
//! every switch and strip control, learned or not, and every instrument
//! control that has been; Enter learns the row and `d` forgets it.
//!
//! What a learned control does when it moves is in `midi_learn_apply`. The
//! rules for the table are [`phosphor_app::midi_learn::map`]'s, and what the
//! MIDI callback holds back is [`phosphor_app::midi_learn::route`]'s.

use super::*;

use phosphor_app::midi_learn::map::{accepts, set_aside};
use phosphor_app::midi_learn::{Button, Input, MidiMap, Mix, Source, Target, NO_PORT};
use phosphor_app::state::FxType;
use phosphor_app::surface::pads::Tap;

impl App {
    // ── The control under the cursor ──

    /// The control under the cursor, wherever there is one: a transport
    /// switch, a track's fader, pan or send, a row of the instrument panel
    /// that has the keys, a control of the effect whose panel is open. The
    /// one answer `M` and `~` both ask.
    pub(crate) fn control_here(&self) -> Option<Control> {
        let nav = &self.nav;
        // The mixer's strip control under its cursor, while it is up: a
        // knob there is taught the strip's fader, pan, send or EQ knob,
        // which then follows the selected track as the row's does.
        if nav.mixer.open {
            use phosphor_app::state::mixer_view::MixControl as C;
            return match nav.mix_control() {
                C::Fader => Some(Control::Strip(Mix::Volume)),
                C::Pan => Some(Control::Strip(Mix::Pan)),
                C::Send(place) => nav.return_at_place(place).map(|slot| Control::Strip(Mix::Send(slot))),
                C::Eq(knob) => Some(Control::Strip(Mix::Eq(knob))),
                _ => None,
            };
        }
        match nav.focused_pane {
            Pane::Transport if !nav.transport_ui.editing => match nav.transport_ui.element {
                TransportElement::Record => Some(Control::Switch(Button::Record)),
                TransportElement::Keep => Some(Control::Switch(Button::Keep)),
                TransportElement::Loop => Some(Control::Switch(Button::Loop)),
                TransportElement::Metronome => Some(Control::Switch(Button::Metronome)),
                _ => None,
            },
            Pane::Tracks if nav.track_selected => self.mix_of(nav.track_element).map(Control::Strip),
            // An effect's panel open in the chain: its control under the
            // cursor.
            Pane::ClipView
                if nav.clip_view.focus == ClipViewFocus::PianoRoll
                    && nav.clip_view.clip_tab == ClipTab::Fx
                    && nav.clip_view.fx.midi_slot.is_none() =>
            {
                Some(Control::Effect { slot: nav.clip_view.fx.slot?, param: self.fx_param_here()? })
            }
            // A send row of the rack's sends block: the same send as the
            // track row's cell.
            Pane::ClipView
                if nav.clip_view.focus == ClipViewFocus::FxPanel
                    && nav.clip_view.fx_panel_tab == crate::state::FxPanelTab::TrackFx
                    && matches!(nav.rack_slot_at(nav.clip_view.fx_cursor), Some(crate::state::RackSlot::Send(_))) =>
            {
                match nav.rack_slot_at(nav.clip_view.fx_cursor)? {
                    crate::state::RackSlot::Send(slot) => Some(Control::Strip(Mix::Send(slot))),
                    _ => None,
                }
            }
            Pane::ClipView => {
                let view = nav.panel().filter(|_| self.instrument_panel_has_keys())?;
                let param = nav.clip_view.synth_param_cursor;
                (param < view.params.len()).then_some(Control::Panel(param))
            }
            _ => None,
        }
    }

    /// What `M` would learn where the cursor is, if anything can be: a
    /// plugin's control by the plugin's own id for it, an instrument's by
    /// its place on the panel. A built-in effect's controls are not
    /// learned.
    pub(crate) fn learn_target_here(&self) -> Option<Target> {
        match self.control_here()? {
            Control::Switch(button) => Some(Target::Button(button)),
            Control::Strip(mix) => Some(Target::Mix(mix)),
            Control::Panel(param) => {
                let instrument = self.nav.panel()?.instrument;
                match instrument.plugin() {
                    Some(plugin) => plugin_target(plugin, param),
                    None => Some(Target::Instrument { instrument, param }),
                }
            }
            Control::Effect { slot, param } => match self.nav.current_track()?.fx_chain.get(slot)?.fx_type {
                FxType::Plugin(plugin) => plugin_target(plugin, param),
                _ => None,
            },
        }
    }

    /// Wait for a controller's knob or pad to bind to `target`.
    pub(crate) fn arm_learn(&mut self, target: Target) {
        self.nav.midi_learn.armed = Some(target);
        self.sync_learn_route();
    }

    /// Stop waiting.
    pub(crate) fn cancel_learn(&mut self) {
        self.nav.midi_learn.armed = None;
        self.sync_learn_route();
    }

    /// Tell the MIDI callbacks what the map holds and whether a learn is
    /// waiting.
    fn sync_learn_route(&self) {
        self.learn_route.claim(self.nav.midi_learn.map.sources());
        self.learn_route.listen(self.nav.midi_learn.armed.is_some());
    }

    // ── A message from a controller ──

    /// A message off any port but the deck's: the answer to a waiting learn,
    /// or a learned control moving. `true` when it was one of those and has
    /// been dealt with; anything else is a performance and goes on its way.
    pub(crate) fn handle_learn_tap(&mut self, tap: Tap) -> bool {
        if tap.port == NO_PORT {
            return false;
        }
        let Some(port) = self.learn_route.port_name(tap.port) else { return false };
        let Some((source, input)) = Source::of(&port, tap.message.message_type) else { return false };
        if let Some(target) = self.nav.midi_learn.armed {
            // A key let go is not an answer: it is a note that was already
            // down, and it still has to stop.
            if input == Input::Release {
                return false;
            }
            self.learn(source, target);
            return true;
        }
        let instrument = self.nav.panel().map(|view| view.instrument);
        let panel_len = self.nav.panel_len();
        let map = &self.nav.midi_learn.map;
        let found = map
            .find_plugin(&source, &self.nav.plugins_here())
            .or_else(|| map.find(&source, instrument, panel_len));
        match found {
            Some((index, target)) => {
                self.apply_learned(index, target, input);
                self.after_input();
                true
            }
            // Learned, but for nothing on this track — a knob taught only on
            // instruments, over a bus. Still the map's, and still kept from
            // the instrument by the callback; it just has nothing to move.
            None => self.nav.midi_learn.map.knows(&source),
        }
    }

    fn learn(&mut self, source: Source, target: Target) {
        if !accepts(source.kind, target) {
            return self.flash(format!(
                "{} is a pad \u{00b7} turn a knob for {} \u{00b7} esc cancels",
                source.label(),
                self.nav.learn_label(target)
            ));
        }
        let words = format!("{} \u{2192} {}", source.label(), self.nav.learn_label(target));
        self.nav.midi_learn.map.learn(source, target);
        self.nav.midi_learn.armed = None;
        self.sync_learn_route();
        // The save's own complaint, if it had one, is the more important
        // thing to say.
        if self.save_midi_map() {
            self.flash(words);
        }
    }

    // ── The list ──

    /// `spc+c`: the list of what the controllers do.
    pub(crate) fn open_midi_map(&mut self) {
        self.nav.midi_learn.open_list();
    }

    /// The list's keys. It takes every key while it is up, the preset
    /// browser's way: a letter that fell through would land on whatever is
    /// underneath.
    pub(crate) fn handle_midi_map_keys(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            KeyCode::Esc => self.nav.midi_learn.list_open = false,
            KeyCode::Char('j') | KeyCode::Down => self.nav.midi_learn.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.midi_learn.move_cursor(-1),
            KeyCode::Enter => {
                if let Some(target) = self.nav.midi_learn.row() {
                    self.arm_learn(target);
                }
            }
            KeyCode::Char('d') => self.request_forget_midi_row(),
            _ => {}
        }
    }

    /// `d` on a row: ask first. A mapping is a preference rather than song
    /// data, so it is not on the undo stack and the question is the only
    /// way back.
    fn request_forget_midi_row(&mut self) {
        let Some(target) = self.nav.midi_learn.row() else { return };
        let Some(source) = self.nav.midi_learn.map.source_for(target) else {
            return self.flash(format!("nothing is learned for {}", self.nav.learn_label(target)));
        };
        let message = format!("Forget this mapping? {} \u{2192} {}  y/n", source.label(), self.nav.learn_label(target));
        self.nav.confirm_modal.show(ConfirmKind::ForgetMidiMapping, &message);
    }

    /// The `y` of that question: the row still under the list's cursor,
    /// which the question cannot have moved.
    pub(crate) fn forget_midi_row(&mut self) {
        let Some(target) = self.nav.midi_learn.row() else { return };
        if self.nav.midi_learn.map.forget(target) {
            self.sync_learn_route();
            // The row may have been the last of the learned instrument
            // controls, and the cursor must stay on the list.
            self.nav.midi_learn.move_cursor(0);
            if self.save_midi_map() {
                let label = self.nav.learn_label(target);
                self.flash(format!("forgotten: {label}"));
            }
        }
    }

    // ── The file ──

    /// Read the map from its file. A file that is not there is an empty map;
    /// one that will not parse is said out loud and left alone.
    pub(crate) fn load_midi_map(&mut self) {
        let Some(path) = self.midi_map_file.clone() else { return };
        match MidiMap::load(&path) {
            Ok(loaded) => {
                self.nav.midi_learn.map = loaded.map;
                self.midi_map_unreadable = false;
                if loaded.skipped > 0 {
                    self.flash(format!(
                        "midi map: {} mapping{} this version does not know, left out",
                        loaded.skipped,
                        if loaded.skipped == 1 { "" } else { "s" }
                    ));
                }
            }
            Err(error) => {
                self.nav.midi_learn.map = MidiMap::default();
                self.midi_map_unreadable = true;
                self.flash(format!("midi map: {} would not read ({error}) \u{00b7} ignored", path.display()));
            }
        }
        self.sync_learn_route();
    }

    /// Write the map, after setting aside a file that would not read — the
    /// player's hand edits are worth more than a fresh map is. `false` when
    /// it could not be written, which the bottom bar has said.
    pub(crate) fn save_midi_map(&mut self) -> bool {
        let Some(path) = self.midi_map_file.clone() else { return true };
        if self.midi_map_unreadable && path.exists() {
            match set_aside(&path) {
                Ok(aside) => {
                    self.midi_map_unreadable = false;
                    tracing::info!("unreadable midi map kept as {}", aside.display());
                }
                Err(error) => {
                    self.flash(format!("midi map not saved: {error}"));
                    return false;
                }
            }
        }
        match self.nav.midi_learn.map.save(&path) {
            Ok(()) => true,
            Err(error) => {
                self.flash(format!("midi map not saved: {error}"));
                false
            }
        }
    }
}

/// A control the cursor can be on. See [`App::control_here`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    /// A transport switch.
    Switch(Button),
    /// The selected track's fader, pan or a send.
    Strip(Mix),
    /// Control `n` of the instrument panel that has the keys.
    Panel(usize),
    /// Control `param` of the effect in insert `slot` of the selected
    /// track's chain.
    Effect { slot: usize, param: usize },
}

/// Control `index` of `plugin`'s panel, as a learn names it: by the
/// plugin's own id for it.
fn plugin_target(plugin: phosphor_app::plugins::PluginId, index: usize) -> Option<Target> {
    let layout = phosphor_app::plugins::layout(plugin)?;
    Some(Target::Plugin { plugin, param: layout.params.get(index)?.id })
}
