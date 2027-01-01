//! The returns as the player sees them: which rows they are, the letter
//! each wears and what each is called.
//!
//! A return is addressed by its slot ([`ReturnSlot`]), which never changes
//! while it lives, so a send always feeds the return it was turned up on.
//! Its *letter* is its place among the returns in the track list, A for the
//! first, as Ableton letters them: delete B and C becomes B. Everything that
//! shows a letter asks here, so the row, the send cells, the hint bar and
//! the sends block can never disagree about which return is "B".

use phosphor_core::fx::{ReturnSlot, MAX_RETURNS};
use phosphor_core::project::TrackKind;

use super::undo::StateSlice;
use super::{NavState, TrackState};

/// The slots of the returns among `tracks`, by place: the first is the one
/// lettered A.
#[must_use]
pub fn slots_of(tracks: &[TrackState]) -> Vec<ReturnSlot> {
    tracks.iter().filter_map(TrackState::return_slot).collect()
}

impl NavState {
    /// Every return, in the order its rows stand: the row's index and the
    /// return's slot.
    pub fn returns(&self) -> impl Iterator<Item = (usize, ReturnSlot)> + '_ {
        self.tracks.iter().enumerate().filter_map(|(row, t)| Some((row, t.return_slot()?)))
    }

    /// The return in place `place` — 0 is the one lettered A — if there are
    /// that many.
    #[must_use]
    pub fn return_at_place(&self, place: usize) -> Option<ReturnSlot> {
        self.returns().nth(place).map(|(_, slot)| slot)
    }

    /// A send as every place names it — the status line, the hint bar, a
    /// tooltip, the sends block's list: `send A → rvb`, the return's letter
    /// by its place, as its row wears it. A walk of the rows for the letter
    /// and the name, once a frame at most.
    #[must_use]
    pub fn send_label(&self, slot: ReturnSlot) -> String {
        let letter = self.return_letter(slot).unwrap_or('?');
        format!("send {letter} \u{2192} {}", self.return_name(slot).unwrap_or_default())
    }

    /// The letter a send into `slot` is called by: its return's place, as
    /// the row wears it, or the slot's own letter when no return is there.
    fn send_letter(&self, slot: ReturnSlot) -> char {
        self.return_letter(slot).unwrap_or_else(|| slot_letter(slot))
    }

    /// What the player calls an LFO's control on `track`: a send by its
    /// return's letter as the row wears it now, the rest as
    /// [`crate::lfo::name`] has them. (Saved songs keep the slot.)
    #[must_use]
    pub fn lfo_name(&self, track: &TrackState, target: crate::lfo::Target) -> String {
        match target {
            crate::lfo::Target::Send(slot) => format!("send {}", self.send_letter(slot).to_ascii_lowercase()),
            target => crate::lfo::name(track, target),
        }
    }

    /// A learned control's name, a send's by its return's letter as the
    /// row wears it now. (The map keeps the slot.)
    #[must_use]
    pub fn learn_label(&self, target: crate::midi_learn::Target) -> String {
        match target {
            crate::midi_learn::Target::Mix(crate::midi_learn::Mix::Send(slot)) => format!("track send {}", self.send_letter(slot)),
            target => target.label(),
        }
    }

    /// How many returns past the first two row `row` sends to: its `+n`.
    /// A walk of the rows — a few dozen at most, once a row drawn.
    #[must_use]
    pub fn more_sends(&self, row: usize) -> usize {
        let Some(track) = self.tracks.get(row).filter(|t| !t.is_bus()) else { return 0 };
        self.returns().skip(2).filter(|&(_, slot)| track.send(slot) > 0.0).count()
    }

    /// Where the return in `slot` stands among the returns, A being 0.
    #[must_use]
    pub fn return_place(&self, slot: ReturnSlot) -> Option<usize> {
        self.returns().position(|(_, s)| s == slot)
    }

    /// The row the return in `slot` is.
    #[must_use]
    pub fn return_row(&self, slot: ReturnSlot) -> Option<usize> {
        self.returns().find(|&(_, s)| s == slot).map(|(row, _)| row)
    }

    /// The letter the return in `slot` wears: its place, A for the first.
    #[must_use]
    pub fn return_letter(&self, slot: ReturnSlot) -> Option<char> {
        self.return_place(slot).map(place_letter)
    }

    /// What the return in `slot` is called on the screen: the name the
    /// player gave it, or what is in it (see [`crate::fx::bus_label`]).
    #[must_use]
    pub fn return_name(&self, slot: ReturnSlot) -> Option<String> {
        let track = &self.tracks[self.return_row(slot)?];
        if !track.name.is_empty() {
            return Some(track.name.clone());
        }
        Some(crate::fx::bus_label(&track.fx_chain, self.return_letter(slot)?).into_owned())
    }

    /// Every track that sends to the return in `slot`, by row, with its
    /// send's gain: who is in the reverb.
    pub fn return_feeds(&self, slot: ReturnSlot) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.tracks.iter().enumerate().filter(move |(_, t)| !t.is_bus() && t.send(slot) > 0.0).map(move |(row, t)| (row, t.send(slot)))
    }

    /// Whether anything reaches the return in `slot`. One nothing feeds is
    /// silent whatever is on it, which a player who took it for the master
    /// has no way to hear — so the screen says so. A send that rests at
    /// nothing but has a lane or an LFO moving it counts as feeding: it
    /// opens while the song plays, and the warning would be false then.
    #[must_use]
    pub fn return_is_fed(&self, slot: ReturnSlot) -> bool {
        self.tracks.iter().any(|t| feeds(t, slot))
    }

    /// The slot a new return takes: the lowest no return holds, or `None`
    /// when there are [`MAX_RETURNS`] already.
    #[must_use]
    pub fn free_return_slot(&self) -> Option<ReturnSlot> {
        ReturnSlot::all().find(|&slot| self.return_row(slot).is_none())
    }

    /// The return in `slot` as an undo step holds it: its row, the strip
    /// (`None` when there is no such return), and every track's send into
    /// it. Adding a return and deleting one are this slice before and
    /// after, so one `u` brings a deleted reverb back with every send that
    /// fed it.
    #[must_use]
    pub fn return_slice(&self, slot: ReturnSlot) -> StateSlice {
        let row = self.return_row(slot);
        StateSlice::Return {
            slot,
            at: row.unwrap_or_else(|| self.new_return_row()),
            strip: row.map(|row| Box::new(self.tracks[row].with_plugins_read())),
            sends: self.send_column(slot),
            lfos: self.send_lfos(slot),
            lanes: self.send_lanes(slot),
        }
    }

    /// Every track with an automation lane on its send into `slot`, and
    /// all its lanes.
    #[must_use]
    pub fn send_lanes(&self, slot: ReturnSlot) -> Vec<(usize, crate::envelope::Lanes)> {
        let param = crate::envelope::Param::Control(phosphor_core::modulation::Target::Send(slot));
        self.tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.automation.find(param).is_some())
            .map(|(row, t)| (row, t.automation.clone()))
            .collect()
    }

    /// Every track with an LFO on its send into `slot`, and all its LFOs.
    #[must_use]
    pub fn send_lfos(&self, slot: ReturnSlot) -> Vec<(usize, crate::lfo::Lfos)> {
        let target = phosphor_core::modulation::Target::Send(slot);
        self.tracks.iter().enumerate().filter(|(_, t)| t.lfos.slot_of(target).is_some()).map(|(row, t)| (row, t.lfos)).collect()
    }

    /// Every track's open send into `slot`, by row.
    #[must_use]
    pub fn send_column(&self, slot: ReturnSlot) -> Vec<(usize, f32)> {
        self.tracks.iter().enumerate().filter(|(_, t)| t.send(slot) > 0.0).map(|(row, t)| (row, t.send(slot))).collect()
    }

    /// Where a new return's row goes: after the last return, before the
    /// master.
    #[must_use]
    pub fn new_return_row(&self) -> usize {
        self.tracks.iter().position(TrackState::is_master).unwrap_or(self.tracks.len())
    }

    /// Every track's send into `slot`, as `sends` has them and closed
    /// where it does not name a track: what putting a return back, or
    /// taking it away, leaves the sends column at.
    pub fn set_send_column(&mut self, slot: ReturnSlot, sends: &[(usize, f32)]) {
        for track in &mut self.tracks {
            track.set_send(slot, 0.0);
        }
        for &(row, gain) in sends {
            if let Some(track) = self.tracks.get_mut(row) {
                track.set_send(slot, gain);
            }
        }
    }

    /// A return as the row it is, `strip` its content: the state half of
    /// adding one or bringing one back. The caller gives the engine the
    /// strip — its handle, its chain — and the sends. Answers the row it
    /// stands on.
    pub fn put_return(&mut self, slot: ReturnSlot, at: usize, strip: &TrackState, handle: std::sync::Arc<phosphor_core::project::TrackHandle>) -> usize {
        let mut track = new_return(slot);
        track.handle = Some(handle);
        track.adopt(strip);
        track.kind = TrackKind::Return(slot);
        let at = at.min(self.new_return_row());
        self.tracks.insert(at, track);
        at
    }

    /// The return in `slot` taken out of the list, the cursor kept on a
    /// row that still exists. Answers the row it stood on. Every send into
    /// it closes.
    pub fn take_return(&mut self, slot: ReturnSlot) -> Option<usize> {
        let row = self.return_row(slot)?;
        self.tracks.remove(row);
        self.set_send_column(slot, &[]);
        if self.track_cursor > row {
            self.track_cursor -= 1;
        }
        self.track_cursor = self.track_cursor.min(self.tracks.len().saturating_sub(1));
        self.track_element = super::TrackElement::Label;
        self.element_locked = false;
        Some(row)
    }

    /// What row `row` is called where it is named: a track or a group by
    /// its own name, a return by what is in it, the master as the master.
    #[must_use]
    pub fn strip_name(&self, row: usize) -> String {
        let Some(track) = self.tracks.get(row) else { return String::new() };
        match track.return_slot() {
            Some(slot) => self.return_name(slot).unwrap_or_default(),
            None if track.is_master() => "master".into(),
            None => track.name.clone(),
        }
    }

    /// What row `row` wears at its left and is named by: a track's — or a
    /// group's — number, 1 for the first; a return's letter among the
    /// returns, so "send A" and the row lettered A are the same A; and M for
    /// the master. Numbers for tracks and letters for returns, as Ableton
    /// has them, so the two can never be taken for each other.
    #[must_use]
    pub fn row_tag(&self, row: usize) -> String {
        match self.tracks.get(row).map(|t| (t.return_slot(), t.is_master())) {
            Some((Some(slot), _)) => self.return_letter(slot).unwrap_or('?').to_string(),
            Some((None, true)) => "M".into(),
            _ => track_number(row),
        }
    }
}

/// The number a track in row `row` wears: its place, 1 for the first. The
/// tracks stand above the returns and the master, so the row is the place.
/// Two digits at most — the room a header gives it — so past 99 the number
/// names a row on the screen, as the letters past Z used to.
#[must_use]
pub fn track_number(row: usize) -> String {
    let n = row + 1;
    if n < 100 { n.to_string() } else { format!("{:02}", n % 100) }
}

/// Whether `track` reaches the return in `slot`: a send open into it, or
/// one a lane or an LFO moves, which opens while the song plays. A return
/// or the master feeds none.
#[must_use]
pub fn feeds(track: &TrackState, slot: ReturnSlot) -> bool {
    let target = phosphor_core::modulation::Target::Send(slot);
    let param = crate::envelope::Param::Control(target);
    !track.is_bus() && (track.send(slot) > 0.0 || track.automation.find(param).is_some() || track.lfos.slot_of(target).is_some())
}

/// The letter of place `place` among the returns: A, B, C…
#[must_use]
pub fn place_letter(place: usize) -> char {
    char::from(b'A' + (place % 26) as u8)
}

/// A return slot's own letter, A for the first: what a saved key — a
/// learned knob, an LFO — names it by. Not the letter the screen shows,
/// which is the return's place among the live ones.
#[must_use]
pub fn slot_letter(slot: ReturnSlot) -> char {
    place_letter(slot.index())
}

/// A new return's strip, in `slot`: empty, named by what is in it, at
/// unity — a return's level is a rule about returns, not about sources.
#[must_use]
pub fn new_return(slot: ReturnSlot) -> TrackState {
    // The palette walked from A's and B's own colours, never the master's.
    const COLOURS: [usize; MAX_RETURNS] = [5, 6, 4, 3, 2, 1, 0, 5];
    let mut track = TrackState::new("", COLOURS[slot.index()], false, TrackKind::Return(slot), Vec::new());
    track.volume = 1.0;
    track
}

/// What an add says when every slot is taken.
pub const RETURNS_FULL: &str = "8 returns is the most \u{00b7} delete one to add another";
