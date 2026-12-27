//! LFOs on the keys: `~` on a control, the `-- LFO --` panel, and the LFO
//! rows under the effects in `[trk fx]`.
//!
//! `~` asks the same question `M` does — what control is under the cursor
//! (see `midi_learn::control_here`) — and puts an LFO on it, or opens the
//! one it has. Every change after that goes through [`App::edit_lfo`]: the
//! frozen-track question, the undo step, the mirror and the engine in one
//! place. An LFO is listed with the effects and undone with them (the
//! `TrackFx` slice), because an LFO on an effect follows that effect.

use super::*;

use phosphor_app::lfo::panel::{self as lfo_panel, Open};
use phosphor_app::lfo::{self, Lfo, Refusal, Target};
use crate::state::undo::{UndoGesture, UndoScope};

use super::midi_learn::Control;

/// How long a message may be to stay whole beside the mode tag on the
/// smallest screen, 60 columns.
const MESSAGE_WIDTH: usize = 44;

/// How long a control's name may be in a message with room to spare.
const NAME_WIDTH: usize = 12;

impl App {
    // ── `~` ──

    /// `~` where the cursor is: an LFO on the control under it, or its
    /// panel when it has one. `false` when there is no control here.
    pub(crate) fn lfo_key(&mut self) -> bool {
        let Some(control) = self.control_here() else { return false };
        let target = match control {
            Control::Switch(_) => return self.refuse_lfo(Refusal::Switch),
            Control::Strip(mix) => match lfo::strip_target(mix) {
                Some(target) => target,
                None => return self.refuse_lfo(Refusal::Eq),
            },
            // Source mode lends the panel to another instrument for a
            // moment; an LFO belongs to the track's own.
            Control::Panel(_) if self.nav.panel_source().is_some() => {
                self.flash_sampler_source_keys();
                return true;
            }
            Control::Panel(param) => Target::Instrument(param),
            Control::Effect { slot, param } => Target::Effect { slot, param },
        };
        let track_idx = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_idx) else { return false };
        if !lfo::takes_lfos(track) {
            return self.refuse_lfo(Refusal::NotATrack);
        }
        if let Some(slot) = track.lfos.slot_of(target) {
            self.nav.lfo.open = Open::on(&self.nav.tracks, track_idx, slot);
            return true;
        }
        if let Err(refusal) = lfo::taper(track, target) {
            return self.refuse_lfo(refusal);
        }
        let Some(slot) = track.lfos.free_slot() else { return self.refuse_lfo(Refusal::Full) };
        let lfo = Lfo::new(target, lfo::fresh_seed());
        let place = lfo::Place::on(track, lfo);
        if self.change_lfos(track_idx, slot, target, "add lfo", None, |lfos| {
            lfos.add_place(place);
        }) {
            // Whole when it fits beside the mode tag on the smallest screen;
            // a long name gives up the way on first (the hint bar says `~`
            // too), and then its own end.
            let said = format!(" wobbles \u{00b7} {}", lfo_panel::summary(&lfo));
            let way_on = " \u{00b7} ~ shapes it";
            let name = self.lfo_name(track_idx, target, usize::MAX);
            let whole = format!("{name}{said}{way_on}");
            if whole.chars().count() <= MESSAGE_WIDTH {
                self.flash(whole);
            } else {
                let room = MESSAGE_WIDTH.saturating_sub(said.chars().count()).max(4);
                self.flash(format!("{}{said}", phosphor_app::state::elide_right(&name, room)));
            }
        }
        true
    }

    fn refuse_lfo(&mut self, refusal: Refusal) -> bool {
        self.flash(refusal.words());
        true
    }

    /// What a control is called, cut to `width` for a message.
    fn lfo_name(&self, track_idx: usize, target: Target, width: usize) -> String {
        let name = self.nav.tracks.get(track_idx).map_or_else(String::new, |t| self.nav.lfo_name(t, target));
        phosphor_app::state::elide_right(&name, width)
    }

    // ── The panel ──

    /// The panel and the row of the track it is on, while its LFO is still
    /// there on the same control — an undo can take it away from under the
    /// panel, or put another track in its row, and the panel then closes.
    pub(crate) fn lfo_panel_here(&mut self) -> Option<(usize, Open)> {
        let open = self.nav.lfo.open?;
        let track = open.track(&self.nav.tracks);
        if track.is_none() {
            self.nav.lfo.open = None;
        }
        Some((track?, open))
    }

    /// One key on the panel. It takes every key while it is up, the way the
    /// MIDI map's list does; undo has already had its turn.
    pub(crate) fn handle_lfo_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        let Some((track, mut open)) = self.lfo_panel_here() else { return };
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Esc if open.held => open.held = false,
            KeyCode::Esc | KeyCode::Char('~') => {
                self.nav.lfo.open = None;
                return;
            }
            KeyCode::Enter => open.held = !open.held,
            KeyCode::Char('j') | KeyCode::Down if !open.held => open.move_row(1),
            KeyCode::Char('k') | KeyCode::Up if !open.held => open.move_row(-1),
            KeyCode::Char('h') | KeyCode::Left => self.turn_lfo(track, open, -1, shift),
            KeyCode::Char('l') | KeyCode::Right => self.turn_lfo(track, open, 1, shift),
            KeyCode::Char('H') => self.turn_lfo(track, open, -1, true),
            KeyCode::Char('L') => self.turn_lfo(track, open, 1, true),
            KeyCode::Char('m') => self.toggle_lfo_mute(track, open.slot),
            KeyCode::Char('d') => self.request_lfo_removal(track, open.slot),
            KeyCode::Char('y') => self.copy_lfo(track, open.slot),
            KeyCode::Char('p') => self.paste_lfo(track, open.slot),
            _ => {}
        }
        if self.nav.lfo.open.is_some() {
            self.nav.lfo.open = Some(open);
        }
    }

    /// The row under the panel's cursor, turned. A run of presses on one
    /// LFO is one undo step.
    fn turn_lfo(&mut self, track: usize, open: Open, steps: i32, stride: bool) {
        let gesture = UndoGesture::Lfo { track_idx: track, slot: open.slot };
        self.edit_lfo(track, open.slot, "turn lfo", Some(gesture), |lfo| lfo_panel::turn(lfo, open.row, steps, stride));
    }

    // ── Changes ──

    /// The one door every change to a track's LFOs goes through: a frozen
    /// track asks first (unless the control is on the strip, which plays
    /// on a frozen track), then the change, place `slot` told to the
    /// engine, and the undo step — folded into the last one when `gesture`
    /// says this is a sweep. `false` when it asked instead.
    fn change_lfos(
        &mut self,
        track_idx: usize,
        slot: usize,
        target: Target,
        label: &'static str,
        gesture: Option<UndoGesture>,
        change: impl FnOnce(&mut lfo::Lfos),
    ) -> bool {
        if !target.is_strip() && self.ask_unfreeze_to_edit(track_idx) {
            return false;
        }
        let before = self.nav.undo_checkpoint(UndoScope::TrackFx { track_idx });
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            change(&mut track.lfos);
        }
        self.sync_lfo(track_idx, slot);
        match gesture {
            Some(gesture) => self.nav.commit_undo_coalesced(before, label, gesture),
            None => self.nav.commit_undo(before, label),
        }
        true
    }

    /// [`Self::change_lfos`] for the LFO in place `slot`.
    fn edit_lfo(
        &mut self,
        track_idx: usize,
        slot: usize,
        label: &'static str,
        gesture: Option<UndoGesture>,
        change: impl FnOnce(&mut Lfo),
    ) -> bool {
        let Some(target) = self.nav.tracks.get(track_idx).and_then(|t| t.lfos.get(slot)).map(|l| l.target) else {
            return false;
        };
        self.change_lfos(track_idx, slot, target, label, gesture, |lfos| {
            if let Some(lfo) = lfos.get_mut(slot) {
                change(lfo);
            }
        })
    }

    /// `m`: the LFO off and on. Off, its control sits on its knob.
    pub(crate) fn toggle_lfo_mute(&mut self, track_idx: usize, slot: usize) {
        if !self.edit_lfo(track_idx, slot, "mute lfo", None, |lfo| lfo.muted = !lfo.muted) {
            return;
        }
        let Some(lfo) = self.nav.tracks.get(track_idx).and_then(|t| t.lfos.get(slot)).copied() else { return };
        let name = self.lfo_name(track_idx, lfo.target, NAME_WIDTH);
        self.flash(if lfo.muted { format!("{name} lfo off \u{00b7} on its knob") } else { format!("{name} lfo on") });
    }

    /// `d`: ask before taking an LFO off its control.
    pub(crate) fn request_lfo_removal(&mut self, track_idx: usize, slot: usize) {
        let Some(lfo) = self.nav.tracks.get(track_idx).and_then(|t| t.lfos.get(slot)).copied() else { return };
        let name = self.lfo_name(track_idx, lfo.target, NAME_WIDTH);
        self.nav.confirm_modal.show(ConfirmKind::RemoveLfo, &format!("Remove the LFO on {name}?  y/n"));
    }

    /// The `y` of that question: the LFO the panel is on, or the row under
    /// the chain's cursor — whichever asked, neither of which the question
    /// can have moved.
    pub(crate) fn remove_lfo_asked(&mut self) {
        let Some((track_idx, slot)) = self.lfo_in_focus() else { return };
        let Some(target) = self.nav.tracks.get(track_idx).and_then(|t| t.lfos.get(slot)).map(|l| l.target) else {
            return;
        };
        let name = self.lfo_name(track_idx, target, NAME_WIDTH);
        if !self.change_lfos(track_idx, slot, target, "remove lfo", None, |lfos| {
            lfos.remove(slot);
        }) {
            return;
        }
        self.nav.lfo.open = None;
        self.nav.clip_view.fx_cursor = self.nav.clip_view.fx_cursor.min(self.nav.rack_len().saturating_sub(1));
        self.flash(format!("LFO off {name} \u{00b7} u brings it back"));
    }

    /// The LFO the keys are on: the panel's, or the chain row's.
    fn lfo_in_focus(&self) -> Option<(usize, usize)> {
        if let Some(open) = self.nav.lfo.open {
            return Some((open.track(&self.nav.tracks)?, open.slot));
        }
        match self.nav.rack_slot_at(self.nav.clip_view.fx_cursor)? {
            crate::state::RackSlot::Lfo(slot) => Some((self.nav.track_cursor, slot)),
            _ => None,
        }
    }

    /// `y`: an LFO's settings — shape, rates, depth, phase, seed — kept for
    /// `p`.
    pub(crate) fn copy_lfo(&mut self, track_idx: usize, slot: usize) {
        let Some(lfo) = self.nav.tracks.get(track_idx).and_then(|t| t.lfos.get(slot)).copied() else { return };
        self.nav.lfo.copied = Some(lfo);
        self.flash("lfo copied \u{00b7} p on another LFO pastes it");
        self.copied(Cut::Key('d'));
    }

    /// `p`: the copied settings onto this LFO. Its control and its mute
    /// stay its own.
    pub(crate) fn paste_lfo(&mut self, track_idx: usize, slot: usize) {
        let Some(copied) = self.nav.lfo.copied else {
            return self.flash("nothing copied \u{00b7} y on an LFO copies it");
        };
        if !self.edit_lfo(track_idx, slot, "paste lfo", None, |lfo| *lfo = copied.on(lfo.target, lfo.muted)) {
            return;
        }
        let Some(target) = self.nav.tracks.get(track_idx).and_then(|t| t.lfos.get(slot)).map(|l| l.target) else { return };
        let name = self.lfo_name(track_idx, target, NAME_WIDTH);
        self.flash(format!("pasted onto {name} \u{00b7} u undoes"));
    }

    // ── The engine ──

    /// Tell the engine LFO `slot` of track `track_idx` as the mirror has it.
    pub(crate) fn sync_lfo(&self, track_idx: usize, slot: usize) {
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        let mut out = Vec::new();
        lfo::place_commands(track, slot, self.slot_lent(track_idx), &mut out);
        self.send_lfo_commands(out);
    }

    /// Tell the engine all eight of a track's LFO places: after an undo.
    pub(crate) fn resync_lfos(&self, track_idx: usize) {
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        let mut out = Vec::new();
        lfo::resync(track, self.slot_lent(track_idx), &mut out);
        self.send_lfo_commands(out);
    }

    /// Whether the track's instrument slot is lent to another instrument
    /// for the moment — a sampler's source mode — when an LFO on one of its
    /// instrument's controls waits (see `lfo::place_commands`).
    fn slot_lent(&self, track_idx: usize) -> bool {
        self.nav.sampler_source.as_deref().is_some_and(|mode| mode.track_idx == track_idx)
    }

    fn send_lfo_commands(&self, commands: Vec<MixerCommand>) {
        for command in commands {
            let _ = self.engine.shared.mixer_command_tx.send(command);
        }
    }

    /// A captured set of LFOs put back on a track, and the engine told.
    pub(crate) fn apply_lfo_slice(&mut self, track_idx: usize, lfos: &lfo::Lfos) {
        let Some(track) = self.nav.tracks.get_mut(track_idx) else { return };
        let before = std::mem::replace(&mut track.lfos, *lfos);
        self.resync_lfos(track_idx);
        // A control that has lost its LFO is set to the mirror's value last:
        // the setting the engine let go of it at may be one the mirror has
        // moved on from in the same undo.
        let mut out = Vec::new();
        if let Some(track) = self.nav.tracks.get(track_idx) {
            lfo::released(&before, track, self.slot_lent(track_idx), &mut out);
        }
        self.send_lfo_commands(out);
        let _ = self.lfo_panel_here();
    }
}
