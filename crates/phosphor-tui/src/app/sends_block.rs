//! Keys → the sends block at the foot of a track's `[trk fx]` rack: one row
//! a return, and `+ new return` — sends set from the place a track's
//! effects are, rather than three cells on its row.
//!
//! A send row turns as a list panel's knob does: `h`/`l` 1%, `H`/`L` 10%,
//! `Enter` or a digit types the amount, `d` closes it. `y`/`p` copy a
//! track's whole set of sends to another. `~` and `M` reach a send row as
//! they reach the row's cells (see `App::control_here`).

use super::*;

use crate::state::RackSlot;
use phosphor_app::sends::{STEP, STRIDE};

impl App {
    /// One key on the sends block. Answers whether it was the block's.
    pub(crate) fn sends_block_key(&mut self, here: Option<RackSlot>, key: crossterm::event::KeyEvent) -> bool {
        let track = self.nav.track_cursor;
        match (here, key.code) {
            (Some(RackSlot::Send(slot)), KeyCode::Char('h') | KeyCode::Left) => self.step_send(track, slot, -STEP),
            (Some(RackSlot::Send(slot)), KeyCode::Char('l') | KeyCode::Right) => self.step_send(track, slot, STEP),
            (Some(RackSlot::Send(slot)), KeyCode::Char('H')) => self.step_send(track, slot, -STRIDE),
            (Some(RackSlot::Send(slot)), KeyCode::Char('L')) => self.step_send(track, slot, STRIDE),
            (Some(RackSlot::Send(slot)), KeyCode::Enter) => self.ask_send_amount(track, slot, None),
            (Some(RackSlot::Send(slot)), KeyCode::Char(c)) if c.is_ascii_digit() => self.ask_send_amount(track, slot, Some(c)),
            (Some(RackSlot::Send(slot)), KeyCode::Char('d')) => self.set_send(track, slot, 0.0),
            (Some(RackSlot::NewReturn), KeyCode::Enter | KeyCode::Char('a')) => self.new_return_from_rack(),
            (Some(RackSlot::Send(_) | RackSlot::NewReturn), KeyCode::Char('y')) => self.copy_sends(),
            (Some(RackSlot::Send(_) | RackSlot::NewReturn), KeyCode::Char('p')) => self.paste_sends(),
            _ => return false,
        }
        true
    }

    /// `+ new return`: a return made from the track's own rack — Logic's
    /// "pick a bus and the aux appears" — the cursor on this track's send
    /// into it, ready for `l`.
    fn new_return_from_rack(&mut self) {
        let Some(slot) = self.create_return() else { return };
        let place = self.nav.return_place(slot).unwrap_or(0);
        self.nav.clip_view.fx_cursor = self.nav.sends_start() + place;
        let letter = self.nav.return_letter(slot).unwrap_or('?');
        self.flash(format!("return {letter} added \u{00b7} l sends to it \u{00b7} its fx on its row"));
    }

    /// `y` on the sends block: every send of this track.
    fn copy_sends(&mut self) {
        let Some(track) = self.nav.current_track() else { return };
        // The name cut first, so the line keeps to the narrowest screen.
        let name = phosphor_app::state::elide_right(&self.nav.strip_name(self.nav.track_cursor), 12);
        let sends = track.sends;
        self.nav.rack_copied.sends = Some(sends);
        let open = sends.iter().filter(|&&g| g > 0.0).count();
        self.flash(format!("{open} sends of {name} copied \u{00b7} p pastes them"));
    }

    /// `p` on the sends block: the copied sends onto this track, as one
    /// undo step.
    fn paste_sends(&mut self) {
        let Some(sends) = self.nav.rack_copied.sends else {
            return self.flash("nothing copied \u{00b7} y on a track's sends copies them");
        };
        let index = self.nav.track_cursor;
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMix { track_idx: index });
        let Some(track) = self.nav.tracks.get_mut(index) else { return };
        for slot in phosphor_core::fx::ReturnSlot::all() {
            track.set_send(slot, sends[slot.index()]);
        }
        self.nav.commit_undo(before, "paste sends");
        self.sync_routing(index);
        let name = self.nav.strip_name(index);
        self.flash(format!("sends pasted on {name} (u to undo)"));
    }
}
