//! App methods: a Dream layer's own effects and sends, in the track's rack.
//!
//! Enter on a layer's `fx` cell hands the rack to that layer (see
//! `phosphor_app::dream::rack`): its effects, then a send a return. The
//! rack's own keys run on it — j/k, Enter opens an effect's panel, b or m
//! bypasses, [ ] reorders, d removes (asks), a opens the effects browser —
//! and every edit lands here: on the song's copy of the patch, as one of
//! the Dream's undo steps, and in the library while the two are in step.
//! A knob or a switch reaches the layer's running effect at once; an effect
//! added, moved or taken away builds the patch again, off the audio thread.
//! Esc gives the layer table back.

use crossterm::event::{KeyCode, KeyEvent};

use phosphor_app::dream::{fx, Layer};
use phosphor_app::state::undo::UndoGesture;
use phosphor_app::state::{FxInstance, RackSlot};
use phosphor_core::fx::ReturnSlot;
use phosphor_core::mixer::MixerCommand;

use super::dream_ops::Tell;
use super::App;

/// Where a layer's sends and effects sit among the undo gestures a Dream
/// layer's cells fold by: past the table's columns and a hardware layer's
/// rows.
const SEND_GESTURE: u8 = 150;
const FX_GESTURE: u8 = 200;

impl App {
    /// Enter on layer `layer`'s `fx` cell: its effects and sends take the
    /// track's rack.
    pub(crate) fn open_layer_rack(&mut self, idx: usize, layer: usize) {
        let Some(l) = self.dream_layer(idx, layer) else { return };
        if self.layer_external(idx, layer).is_some() {
            return self.flash(fx::plugins_refused(l));
        }
        let words = if l.fx.is_empty() {
            format!("layer {}: no effects \u{b7} a adds one \u{b7} esc back", layer + 1)
        } else {
            format!("layer {}'s effects \u{b7} enter opens one \u{b7} esc back", layer + 1)
        };
        self.nav.take_layer_rack(idx, layer);
        self.flash(words);
    }

    /// A key while a layer has the rack. Answers whether it was taken —
    /// every key is, but those the rack does not know.
    pub(crate) fn layer_rack_keys(&mut self, key: KeyEvent) -> bool {
        let Some((idx, layer)) = self.nav.layer_rack() else { return false };
        let on_panel = self.nav.clip_view.focus == crate::state::ClipViewFocus::PianoRoll && self.nav.clip_view.fx.slot.is_some();
        if on_panel {
            self.handle_fx_panel_keys(key);
            return true;
        }
        // The browser over the rack takes its own keys first.
        if self.nav.fx_menu.open {
            return self.handle_fx_chain_keys(key);
        }
        let cursor = self.nav.clip_view.fx_cursor;
        match (self.nav.rack_slot_at(cursor), key.code) {
            (_, KeyCode::Esc | KeyCode::Char('q')) => {
                self.nav.drop_layer_rack();
                self.nav.dream.column = phosphor_app::dream::column::Column::Fx;
                self.flash(format!("layer {} \u{b7} back to the layers", layer + 1));
            }
            (Some(RackSlot::Send(slot)), KeyCode::Char('h') | KeyCode::Left) => self.step_layer_send(idx, layer, slot, -phosphor_app::sends::STEP),
            (Some(RackSlot::Send(slot)), KeyCode::Char('l') | KeyCode::Right) => self.step_layer_send(idx, layer, slot, phosphor_app::sends::STEP),
            (Some(RackSlot::Send(slot)), KeyCode::Char('H')) => self.step_layer_send(idx, layer, slot, -phosphor_app::sends::STRIDE),
            (Some(RackSlot::Send(slot)), KeyCode::Char('L')) => self.step_layer_send(idx, layer, slot, phosphor_app::sends::STRIDE),
            (Some(RackSlot::Send(slot)), KeyCode::Char('d')) => self.set_layer_send(idx, layer, slot, 0.0),
            // A track's send rows take these too; a layer's are turned
            // by hand, and copy with the layer (y on its row).
            (Some(RackSlot::Send(_)), KeyCode::Enter | KeyCode::Char('0'..='9' | 'y')) => {
                self.flash("h/l turns the send \u{b7} H/L by 10% \u{b7} d off");
            }
            (Some(RackSlot::Audio(slot)), KeyCode::Char('y')) => self.copy_fx(slot),
            (here, KeyCode::Char('p')) => {
                let after = match here {
                    Some(RackSlot::Audio(slot)) => slot + 1,
                    _ => self.nav.fx_chain_here().len(),
                };
                self.paste_layer_fx(after);
            }
            (_, KeyCode::Char('Y' | 'P')) => self.flash("a layer's effects copy one at a time \u{b7} y and p"),
            (_, KeyCode::Char('~')) => self.flash("LFOs are a track's \u{b7} a layer's knobs turn by hand"),
            _ => return self.handle_fx_chain_keys(key),
        }
        true
    }

    /// Change the layer that has the rack with `change`, as one Dream undo
    /// step, telling the engine as `tell` says. Answers what `change` did,
    /// `None` when it changed nothing.
    fn edit_rack_layer<R>(
        &mut self,
        label: &'static str,
        gesture: Option<u8>,
        tell: Tell,
        change: impl FnOnce(&mut Layer) -> Option<R>,
    ) -> Option<R> {
        let (idx, layer) = self.nav.layer_rack()?;
        let gesture = gesture.map(|field| UndoGesture::Dream { track_idx: idx, layer, field });
        let mut out = None;
        self.edit_dream(idx, label, gesture, tell, |patch| {
            out = patch.layers.get_mut(layer).and_then(change);
            out.is_some()
        });
        self.nav.follow_layer_rack();
        out
    }

    /// Tell the layer's running patch one thing about effect `slot`.
    fn tell_layer_effect(&self, command: impl FnOnce(usize, usize) -> MixerCommand) {
        let Some((idx, layer)) = self.nav.layer_rack() else { return };
        let Some(track_id) = self.nav.tracks.get(idx).and_then(|t| t.mixer_id) else { return };
        let _ = self.engine.shared.mixer_command_tx.send(command(track_id, layer));
    }

    /// One knob of the layer's effect `slot`: a sweep of one effect's knobs
    /// folds into one undo step, as a track's does.
    pub(crate) fn layer_fx_param(&mut self, slot: usize, param: usize, value: f32) {
        let set = self.edit_rack_layer("adjust layer effect", Some(FX_GESTURE + slot as u8), Tell::Nothing, |l| {
            let stored = l.fx.get_mut(slot)?.params.get_mut(param)?;
            *stored = value;
            Some(())
        });
        if set.is_some() {
            self.tell_layer_effect(|track_id, part| MixerCommand::SetPartEffectParam { track_id, part, slot, param, value });
        }
    }

    /// The layer's effect `slot`'s bypass.
    pub(crate) fn layer_fx_bypass(&mut self, slot: usize, bypass: bool) {
        let set = self.edit_rack_layer("bypass layer effect", None, Tell::Nothing, |l| {
            l.fx.get_mut(slot)?.bypass = bypass;
            Some(())
        });
        if set.is_some() {
            self.tell_layer_effect(|track_id, part| MixerCommand::SetPartEffectBypass { track_id, part, slot, bypass });
        }
    }

    /// The layer's effect `from` moved to `to`.
    pub(crate) fn layer_fx_move(&mut self, from: usize, to: usize) -> bool {
        self.edit_rack_layer("move layer effect", None, Tell::Build, |l| {
            (from < l.fx.len() && to < l.fx.len() && from != to).then(|| {
                let moved = l.fx.remove(from);
                l.fx.insert(to, moved);
            })
        })
        .is_some()
    }

    /// The layer's effect `slot` taken away. Answers its name.
    pub(crate) fn layer_fx_remove(&mut self, slot: usize) -> Option<std::borrow::Cow<'static, str>> {
        self.edit_rack_layer("remove layer effect", None, Tell::Build, |l| {
            (slot < l.fx.len()).then(|| l.fx.remove(slot).fx_type.label())
        })
    }

    /// Enter in the effects browser while a layer has the rack: a built-in
    /// effect onto it, at its canonical place; the rest say why not.
    pub(crate) fn layer_fx_menu_choose(&mut self) {
        let entry = self.nav.fx_menu.entry();
        if let Some(why) = self.nav.fx_entry_refusal(entry) {
            return self.flash(why);
        }
        let phosphor_app::state::fx_browser::Entry::Fx(fx_type) = entry else { return };
        self.nav.fx_menu.close();
        let instance = FxInstance::new(fx_type, phosphor_app::fx::default_params(fx_type));
        self.put_on_layer("add layer effect", |l| fx::add(l, instance));
        if self.nav.clip_view.fx_cursor < self.nav.fx_chain_here().len() {
            self.nav.fx_menu.added(entry);
        }
    }

    /// `p`: the effect `y` copied — off a track or a layer — onto this
    /// layer at slot `at`.
    fn paste_layer_fx(&mut self, at: usize) {
        let Some(copied) = self.nav.rack_copied.effect.clone() else {
            return self.flash("nothing copied \u{b7} y on an effect copies it");
        };
        self.put_on_layer("paste layer effect", |l| fx::put(l, at, copied));
    }

    /// An effect put on the layer by `put`, as one step that builds the
    /// patch again: the rack's cursor on it, and where it went said — or
    /// why it could not go.
    fn put_on_layer(&mut self, label: &'static str, put: impl FnOnce(&mut Layer) -> Result<usize, String>) {
        let mut why = None;
        let at = self.edit_rack_layer(label, None, Tell::Build, |l| put(l).map_err(|e| why = Some(e)).ok());
        match (at, why) {
            (Some(at), _) => {
                self.nav.clip_view.fx_cursor = at;
                let name = self.nav.fx_chain_here().get(at).map(|f| f.fx_type.label()).unwrap_or_default();
                let layer = self.nav.layer_rack().map_or(0, |(_, l)| l + 1);
                self.flash(format!("{name} on layer {layer}, slot {} \u{b7} u undoes", at + 1));
            }
            (None, Some(why)) => self.flash(why),
            (None, None) => {}
        }
    }

    /// A layer's send into the return in `slot`, `steps` presses on.
    fn step_layer_send(&mut self, idx: usize, layer: usize, slot: ReturnSlot, steps: i32) {
        let Some(place) = self.nav.return_place(slot) else { return };
        let now = self.dream_layer(idx, layer).map_or(0.0, |l| fx::send(l, place));
        self.set_layer_send(idx, layer, slot, phosphor_app::sends::stepped(now, steps));
    }

    /// A layer's send into the return in `slot` set to linear `gain`, as one
    /// undo step a gesture, said as a track's send is.
    fn set_layer_send(&mut self, idx: usize, layer: usize, slot: ReturnSlot, gain: f32) {
        use phosphor_app::sends;
        let Some(place) = self.nav.return_place(slot) else { return };
        let gesture = UndoGesture::Dream { track_idx: idx, layer, field: SEND_GESTURE + place as u8 };
        self.edit_dream(idx, "layer send", Some(gesture), Tell::Controls, |patch| {
            let Some(l) = patch.layers.get_mut(layer) else { return false };
            let before = fx::send(l, place);
            fx::set_send(l, place, gain);
            fx::send(l, place) != before
        });
        let label = self.nav.send_label(slot);
        let gain = self.dream_layer(idx, layer).map_or(0.0, |l| fx::send(l, place));
        self.flash(phosphor_app::state::elide_right(&format!("layer {} {label}: {}", layer + 1, sends::said(gain)), 60));
    }
}
