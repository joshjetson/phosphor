//! App methods: adding, deleting and naming returns.
//!
//! A return lives in a slot of the mixer's, built with it (see
//! `phosphor_core::mixer`): adding one hands the slot a handle and a chain,
//! deleting one sends `RemoveReturn`, which takes everything the slot held
//! home down the retire channel and closes every send into it. Both are
//! the one road [`App::apply_return_slice`], which undo and redo take as
//! well, so a deleted reverb comes back with its effects and every send
//! that fed it.

use super::*;

use phosphor_app::state::returns::{new_return, RETURNS_FULL};
use phosphor_app::state::{TrackElement, TrackState};
use phosphor_core::fx::ReturnSlot;
use phosphor_core::project::{TrackHandle, TrackKind};

/// The id a return's handle is made with. Ids are only ever seen in a log
/// line: the mixer addresses a return by its slot. Taken from high in the
/// range, clear of the tracks' and of the first strips'.
fn handle_id(slot: ReturnSlot) -> usize {
    usize::MAX - 16 - slot.index()
}

impl App {
    /// A new return, in the lowest free slot, its row under the last one;
    /// the cursor on it and its rack open with the add menu, because adding
    /// a return is choosing what is in it. `Esc` leaves it empty.
    pub(crate) fn add_return(&mut self) -> Option<ReturnSlot> {
        let slot = self.create_return()?;
        let row = self.nav.return_row(slot)?;
        self.nav.focus_pane(Pane::Tracks);
        self.nav.track_cursor = row;
        self.nav.keep_cursor_in_view();
        self.nav.track_selected = true;
        self.nav.track_element = TrackElement::Fx;
        self.nav.open_rack_here();
        let letter = self.nav.return_letter(slot).unwrap_or('?');
        self.flash(format!("return {letter} added \u{00b7} pick its effect, or esc"));
        Some(slot)
    }

    /// A new, empty return in the lowest free slot, as one undo step;
    /// nothing else moves. `None`, said, when there are eight.
    pub(crate) fn create_return(&mut self) -> Option<ReturnSlot> {
        let Some(slot) = self.nav.free_return_slot() else {
            self.flash(RETURNS_FULL);
            return None;
        };
        let before = self.nav.return_slice(slot);
        let at = self.nav.new_return_row();
        self.apply_return_slice(slot, at, Some(&new_return(slot)), &[]);
        let after = self.nav.return_slice(slot);
        self.nav.push_undo_step(before, after, "add return");
        Some(slot)
    }

    /// `Space d` on a return: ask, saying what goes with it. The master
    /// stays, and says where its effects are.
    pub(crate) fn request_return_delete(&mut self) {
        let Some(track) = self.nav.current_track() else { return };
        let Some(slot) = track.return_slot() else {
            self.flash("the master stays \u{00b7} its effects are on its fx cell");
            return;
        };
        let letter = self.nav.return_letter(slot).unwrap_or('?');
        let name = phosphor_app::state::elide_right(&self.nav.return_name(slot).unwrap_or_default(), 8);
        let feeding = self.nav.tracks.iter().filter(|t| t.send(slot) > 0.0).count();
        let who = match feeding {
            0 => String::new(),
            1 => " 1 track sends to it.".to_string(),
            n => format!(" {n} tracks send to it."),
        };
        self.nav.confirm_modal.show(ConfirmKind::DeleteReturn, &format!("Delete return {letter} '{name}'?{who} y/n"));
    }

    /// The return under the cursor deleted, as one undo step.
    pub(crate) fn delete_return_here(&mut self) {
        let Some(slot) = self.nav.current_track().and_then(TrackState::return_slot) else { return };
        let letter = self.nav.return_letter(slot).unwrap_or('?');
        // The lanes on sends into it go with it: writes on those tracks
        // finished first, so the step holds them whole.
        let senders: Vec<usize> = (0..self.nav.tracks.len())
            .filter(|&row| {
                let send = phosphor_app::envelope::Param::Control(phosphor_app::lfo::Target::Send(slot));
                phosphor_app::envelope::find_live(&self.nav.tracks[row], send).is_some()
            })
            .collect();
        self.nav.end_writes_on_tracks(&senders);
        let before = self.nav.return_slice(slot);
        self.apply_return_slice(slot, 0, None, &[]);
        self.follow_return_lfos(slot, false, &[]);
        self.follow_return_lanes(slot, false, &[]);
        let after = self.nav.return_slice(slot);
        self.nav.push_undo_step(before, after, "delete return");
        self.flash(format!("return {letter} deleted (u to undo)"));
    }

    /// The LFOs on sends into `slot`, after the return there came or went:
    /// gone with a deleted return — an LFO left on a send to nothing would
    /// drive whatever return took the slot next — and, with one back, every
    /// track in `lfos` given its LFOs as they were. A session load leaves
    /// them alone: its tracks' LFOs are the file's.
    pub(crate) fn follow_return_lfos(&mut self, slot: ReturnSlot, present: bool, lfos: &[(usize, phosphor_app::lfo::Lfos)]) {
        if present {
            for (row, kept) in lfos {
                self.apply_lfo_slice(*row, kept);
            }
            return;
        }
        let target = phosphor_app::lfo::Target::Send(slot);
        for (row, mut kept) in self.nav.send_lfos(slot) {
            while let Some(place) = kept.slot_of(target) {
                kept.remove(place);
            }
            self.apply_lfo_slice(row, &kept);
        }
    }

    /// The automation lanes on sends into `slot`, as [`Self::follow_return_lfos`]
    /// keeps the LFOs: gone with a deleted return, back with it.
    pub(crate) fn follow_return_lanes(&mut self, slot: ReturnSlot, present: bool, lanes: &[(usize, phosphor_app::envelope::Lanes)]) {
        if present {
            for (row, kept) in lanes {
                self.apply_lanes_slice(*row, kept);
            }
            return;
        }
        let param = phosphor_app::envelope::Param::Control(phosphor_app::lfo::Target::Send(slot));
        for (row, mut kept) in self.nav.send_lanes(slot) {
            kept.retain(|lane| lane.param != param);
            self.apply_lanes_slice(row, &kept);
        }
    }

    /// Make the return in `slot` what a slice says: `strip` on row `at`,
    /// or no return at all, and the sends into it as `sends` has them. The
    /// one road for adding, deleting, undoing, redoing and opening a
    /// return.
    pub(crate) fn apply_return_slice(&mut self, slot: ReturnSlot, at: usize, strip: Option<&TrackState>, sends: &[(usize, f32)]) {
        // Whatever is in the slot now goes first: the engine takes it home
        // and closes every send into it.
        if self.nav.return_row(slot).is_some() {
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::RemoveReturn { slot });
            self.nav.take_return(slot);
        }
        if let Some(strip) = strip {
            let kind = TrackKind::Return(slot);
            let handle = std::sync::Arc::new(TrackHandle::new(handle_id(slot), kind));
            let row = self.nav.put_return(slot, at, strip, handle.clone());
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::AddTrack { kind, handle });
            // Its routing and its EQ, where either is not what a new slot
            // already has.
            if strip.pan != 0.0 || strip.pre_fader {
                self.sync_routing(row);
            }
            self.sync_eq(row);
            self.install_chain(row);
        }
        // A return taken away takes every send into it — the engine closed
        // its own copies with `RemoveReturn` — and one put back gets them
        // as they were, one command a strip that sends to it.
        self.nav.set_send_column(slot, if strip.is_some() { sends } else { &[] });
        if strip.is_some() {
            for &(row, _) in sends {
                let Some(track) = self.nav.tracks.get(row) else { continue };
                if let Some(track_id) = track.mixer_id.filter(|_| !track.is_bus()) {
                    let gains = track.sends;
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetSends { track_id, gains });
                }
            }
        }
        // A Dream layer sends by the return's letter, and the letters after
        // this one have moved.
        self.retell_dreams();
        self.nav.keep_cursor_in_view();
    }
}
