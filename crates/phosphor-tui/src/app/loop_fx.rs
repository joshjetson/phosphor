//! App methods: a circle's own effects — the playground's fx panel.
//!
//! Tab on the circles hands the keys to the panel, on the active circle's
//! chain; Tab again, or Esc from its rack, hands them back. While it has
//! them, the effect layer's own keys run — the rack's, every panel's and
//! face's, the add menu — on the circle's chain (see
//! `phosphor_app::playground::fx_panel`), and every edit lands here: on the
//! circle, as one of the playground's undo steps, and on every player that
//! plays it.
//!
//! A circle's rack has two keys a track's does not: `y`/`p` copy an effect
//! onto another circle, and `B` throws the whole chain's bypass — a DJ's
//! effects button, on the circles too.

use std::borrow::Cow;

use super::*;
use crate::state::undo::{UndoGesture, UndoScope};
use phosphor_app::engine_build::Commands;
use phosphor_app::playground::fx::PLUGINS_REFUSED;
use phosphor_app::playground::PlaygroundState;
use phosphor_app::state::FxType;

/// What the add menu's MIDI rows say on a circle.
const MIDI_REFUSED: &str = "midi effects play a track's notes \u{b7} a loop's effects play its sound";
/// What a loop's knob says to an LFO.
const TRACK_ONLY: &str = "LFOs are a track's \u{b7} a loop's knobs turn by hand";

impl App {
    /// Tab on the circles: the fx panel takes the keys, on the active
    /// circle's chain.
    pub(crate) fn take_loop_fx(&mut self) {
        let Some(index) = self.playground_cursor() else {
            return self.flash("no circle here \u{b7} a adds one");
        };
        let slot = &self.nav.playground.slots[index];
        let words = if slot.fx.is_empty() {
            format!("{} has no effects \u{b7} a adds one \u{b7} tab back", slot.name)
        } else {
            format!("{}'s effects \u{b7} enter opens one \u{b7} tab back", slot.name)
        };
        let id = slot.id;
        self.nav.take_loop_fx(id);
        self.flash(words);
    }

    /// A key while the fx panel has the keys: every key is the panel's.
    pub(crate) fn loop_fx_keys(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let busy = self.nav.fx_menu.open || self.nav.clip_view.fx.locked;
        if key.code == KeyCode::Tab && !busy {
            self.nav.drop_loop_fx();
            self.flash("circles \u{b7} tab: the effects again");
            return true;
        }
        if key.code == KeyCode::Char('~') {
            self.flash(TRACK_ONLY);
            return true;
        }
        let on_panel = self.nav.clip_view.focus == ClipViewFocus::PianoRoll && self.nav.clip_view.fx.slot.is_some();
        if on_panel {
            self.handle_fx_panel_keys(key);
            return true;
        }
        if !self.nav.fx_menu.open {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    self.nav.drop_loop_fx();
                    return true;
                }
                KeyCode::Char('y') => return self.copy_loop_fx(),
                KeyCode::Char('p') => return self.paste_loop_fx(),
                KeyCode::Char('B') => {
                    if let Some(index) = self.nav.loop_fx_index() {
                        self.toggle_circle_fx(index);
                    }
                    return true;
                }
                _ => {}
            }
        }
        self.handle_fx_chain_keys(key);
        true
    }

    /// `edit` on the fx panel's circle, as one undo step called `label`.
    fn edit_loop_fx<R>(&mut self, label: &'static str, edit: impl FnOnce(&mut PlaygroundState, usize, &mut Commands) -> R) -> Option<R> {
        let index = self.nav.loop_fx_index()?;
        Some(self.edit_playground(label, |pg, _, out| edit(pg, index, out)))
    }

    /// One knob of the fx panel's circle's effect `slot`: a sweep of one
    /// effect's knobs folds into one undo step, as a track's does.
    pub(crate) fn loop_fx_param(&mut self, slot: usize, param: usize, value: f32) {
        let (Some(index), Some(circle)) = (self.nav.loop_fx_index(), self.nav.playground_screen.fx.circle()) else { return };
        let before = self.nav.undo_checkpoint(UndoScope::Playground);
        self.play_playground(|pg, _, out| pg.set_fx_param(index, slot, param, value, out));
        self.nav.commit_undo_coalesced(before, "adjust loop effect", UndoGesture::LoopFx { circle, slot });
    }

    pub(crate) fn loop_fx_bypass(&mut self, slot: usize, bypass: bool) {
        self.edit_loop_fx("bypass loop effect", |pg, index, out| pg.set_fx_bypass(index, slot, bypass, out));
    }

    pub(crate) fn loop_fx_move(&mut self, from: usize, to: usize) -> bool {
        self.edit_loop_fx("move loop effect", |pg, index, out| pg.move_fx(index, from, to, out)).unwrap_or(false)
    }

    /// Take effect `slot` off the fx panel's circle. Answers its name.
    pub(crate) fn loop_fx_remove(&mut self, slot: usize) -> Option<Cow<'static, str>> {
        let gone = self.edit_loop_fx("remove loop effect", |pg, index, out| pg.remove_fx(index, slot, out))??;
        Some(gone.fx_type.label())
    }

    /// Enter on the add menu with the fx panel's keys: a built-in effect
    /// onto the circle; the MIDI rows and the plugins say why not.
    pub(crate) fn loop_fx_menu_choose(&mut self) {
        let (cursor, plugins) = (self.nav.fx_menu.cursor, self.nav.fx_menu.on_plugins_row());
        self.nav.fx_menu.open = false;
        match FxType::ALL.get(cursor).filter(|_| !plugins) {
            Some(&fx_type) => {
                let added = self.edit_loop_fx("add loop effect", |pg, index, out| pg.add_fx(index, fx_type, out));
                self.put_loop_fx(added, &fx_type.label());
            }
            None => self.flash(if plugins { PLUGINS_REFUSED } else { MIDI_REFUSED }),
        }
    }

    /// What an effect put on the circle says, and the rack's cursor on it.
    fn put_loop_fx(&mut self, added: Option<Result<usize, String>>, label: &str) {
        match added {
            Some(Ok(at)) => {
                self.nav.clip_view.fx_cursor = at;
                self.flash(format!("{label} added at slot {}", at + 1));
            }
            Some(Err(why)) => self.flash(why),
            None => {}
        }
    }

    /// `y` on the rack: the effect under the cursor copied, settings and
    /// all, for any circle's `p`.
    fn copy_loop_fx(&mut self) -> bool {
        match self.nav.fx_chain_here().get(self.nav.clip_view.fx_cursor).cloned() {
            Some(fx) => {
                self.flash(format!("{} copied \u{b7} p puts it on any circle", fx.fx_type.label()));
                self.nav.playground_screen.fx.clipboard = Some(fx);
            }
            None => self.flash("no effect here \u{b7} a adds one"),
        }
        true
    }

    /// `p` on the rack: the copied effect onto this circle, at its place.
    fn paste_loop_fx(&mut self) -> bool {
        let Some(fx) = self.nav.playground_screen.fx.clipboard.clone() else {
            self.flash("nothing copied \u{b7} y copies an effect");
            return true;
        };
        let label = fx.fx_type.label();
        let added = self.edit_loop_fx("paste loop effect", |pg, index, out| pg.add_fx_instance(index, fx, out));
        self.put_loop_fx(added, &label);
        true
    }

    /// `B`: circle `index`'s whole chain out of its sound, or back in.
    pub(crate) fn toggle_circle_fx(&mut self, index: usize) {
        let name = self.circle_name(index);
        match self.edit_playground("bypass loop effects", |pg, _, out| pg.toggle_fx_bypass(index, out)) {
            Some(true) => self.flash(format!("{name}'s effects are out \u{b7} B puts them back")),
            Some(false) => self.flash(format!("{name}'s effects are in")),
            None => self.flash(format!("{name} has no effects \u{b7} tab, then a, adds one")),
        }
    }
}
