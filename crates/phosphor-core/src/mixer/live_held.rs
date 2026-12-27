//! Where each live note went, so its end goes there too.
//!
//! Live playing — a controller, the computer keyboard, the mouse on a
//! keyboard on screen, the deck's pads — reaches whichever tracks are the
//! live target at the moment each message lands. Selecting another track
//! moves the target, and a key held across the move would send its
//! note-off to the new track: the instrument that took the strike never
//! hears the release and drones until the song stops. So each track keeps
//! a book of the live keys it struck — a bit per pitch per channel, fixed
//! in size, no allocation — and a key's release, and its own pressure, go
//! to every track holding it, target or not. A sustain pedal held across
//! the move lifts where it went down.
//!
//! That is the Ableton and Logic behaviour: notes held keep sounding where
//! they started, new presses go to the new target. Pitch bend, channel
//! pressure and every other controller go to the target only — a player
//! cannot predict a rule that splits them. A track left behind with its
//! pressure up has it put back once its last key and its pedal are up; one
//! left bent keeps its bend through the release tail and is put back to
//! centre when it next becomes the target, so it is never found bent. The
//! mod wheel is a position the player set, and is left alone.
//!
//! The pedal goes to the target too: notes played on the new track are not
//! held by a pedal pressed on the old one, and lifting it releases both.
//!
//! One book a track, read by every live input: they all arrive through
//! the one ring the mixer drains, so this is the only routing there is.

use phosphor_plugin::MidiEvent;

use crate::clip::RecordBuffer;

/// The controllers that end every note on a channel: all sound off and
/// all notes off. A controller's own panic, kept to its channel.
const ALL_SOUND_OFF: u8 = 120;
const ALL_NOTES_OFF: u8 = 123;
/// Pitch bend's centre, as its two data bytes.
const BEND_CENTRE: (u8, u8) = (0x00, 0x40);

/// The live keys a track struck, the channels its pedal is down on, and
/// the channels a live bend or pressure has left off rest.
#[derive(Debug, Default)]
pub(crate) struct LiveHeld {
    keys: [u128; 16],
    pedal: u16,
    bent: u16,
    pressed: u16,
    /// Whether the track was the target last block, so its arrival as the
    /// target again is seen.
    was_target: bool,
}

impl LiveHeld {
    /// Whether this track takes `ev`, keeping the book as it does.
    /// `target` is whether the track is the live target this block.
    pub(crate) fn admit(&mut self, target: bool, ev: &MidiEvent) -> bool {
        let channel = usize::from(ev.status & 0x0F);
        let chan_bit = 1u16 << channel;
        let key_bit = 1u128 << (ev.data1 & 0x7F);
        match ev.status & 0xF0 {
            0x90 if ev.data2 > 0 => {
                if target {
                    self.keys[channel] |= key_bit;
                }
                target
            }
            // A release goes where the strike went, and only there: a
            // target that never struck the key has nothing to end.
            0x80 | 0x90 => {
                let held = self.keys[channel] & key_bit != 0;
                self.keys[channel] &= !key_bit;
                held
            }
            0xA0 => self.keys[channel] & key_bit != 0,
            0xB0 => match RecordBuffer::sustain(ev.status, ev.data1, ev.data2) {
                Some(true) => {
                    if target {
                        self.pedal |= chan_bit;
                    }
                    target
                }
                Some(false) => {
                    let down = self.pedal & chan_bit != 0;
                    self.pedal &= !chan_bit;
                    target || down
                }
                None if matches!(ev.data1, ALL_SOUND_OFF | ALL_NOTES_OFF) => {
                    let held = self.keys[channel] != 0;
                    self.keys[channel] = 0;
                    target || held
                }
                None => target,
            },
            0xD0 => {
                if target {
                    set(&mut self.pressed, chan_bit, ev.data1 != 0);
                }
                target
            }
            0xE0 => {
                if target {
                    set(&mut self.bent, chan_bit, (ev.data1, ev.data2) != BEND_CENTRE);
                }
                target
            }
            _ => target,
        }
    }

    /// Before this block's live messages: a track becoming the target
    /// again has the bend it was left with put back to centre, ahead of
    /// anything the wheel sends now. Not sooner — a bend reset as the old
    /// track's last key came up would drop the pitch of its release tail —
    /// and not on a channel still holding a key or the pedal, whose bend
    /// is under the player's hand again.
    pub(crate) fn arrive(&mut self, target: bool, out: &mut Vec<MidiEvent>) {
        let arriving = target && !self.was_target;
        self.was_target = target;
        if arriving && self.bent != 0 {
            self.put_back(0xE0, BEND_CENTRE, out);
        }
    }

    /// After this block's live messages, on a track that is not the
    /// target: the channel pressure it was left with goes back to zero,
    /// on each channel whose keys and pedal are all up. A key let go is
    /// pressing nothing, so this changes no tail.
    pub(crate) fn settle(&mut self, target: bool, out: &mut Vec<MidiEvent>) {
        if !target && self.pressed != 0 {
            self.put_back(0xD0, (0, 0), out);
        }
    }

    /// Send `rest` as `kind` on each channel the matching off-rest bits
    /// name, whose keys and pedal are all up, and forget the bit. Never
    /// past the list's room: the list is the track's own, sized off the
    /// audio thread.
    fn put_back(&mut self, kind: u8, rest: (u8, u8), out: &mut Vec<MidiEvent>) {
        let bits = if kind == 0xE0 { &mut self.bent } else { &mut self.pressed };
        for channel in 0..16u8 {
            let bit = 1u16 << channel;
            let free = self.keys[usize::from(channel)] == 0 && self.pedal & bit == 0;
            if *bits & bit != 0 && free && out.len() < out.capacity() {
                out.push(MidiEvent { sample_offset: 0, status: kind | channel, data1: rest.0, data2: rest.1 });
                *bits &= !bit;
            }
        }
    }

    /// Forget everything: a panic, which has reset the instrument under
    /// it. A new instrument on the track keeps the book on purpose — a
    /// release reaching an instrument that never struck the key is
    /// harmless, and the track's chord or arpeggiator, which did hear
    /// the strike, still needs it to let go.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

fn set(bits: &mut u16, bit: u16, on: bool) {
    if on {
        *bits |= bit;
    } else {
        *bits &= !bit;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(status: u8, data1: u8, data2: u8) -> MidiEvent {
        MidiEvent { sample_offset: 0, status, data1, data2 }
    }

    #[test]
    fn a_release_follows_its_strike_and_nothing_else() {
        let (mut a, mut b) = (LiveHeld::default(), LiveHeld::default());
        assert!(a.admit(true, &ev(0x90, 60, 100)));
        assert!(!b.admit(false, &ev(0x90, 60, 100)));
        // The target moves to b; the key comes up.
        assert!(a.admit(false, &ev(0x80, 60, 0)), "the release missed the track that struck it");
        assert!(!b.admit(true, &ev(0x80, 60, 0)), "a release reached a track that never struck it");
        // A velocity-zero strike is a release too, and a second one finds
        // nothing left to end.
        assert!(a.admit(true, &ev(0x90, 62, 90)));
        assert!(a.admit(false, &ev(0x90, 62, 0)));
        assert!(!a.admit(false, &ev(0x90, 62, 0)));
    }

    #[test]
    fn pressure_follows_its_key_and_the_pedal_lifts_where_it_went_down() {
        let (mut a, mut b) = (LiveHeld::default(), LiveHeld::default());
        a.admit(true, &ev(0x90, 60, 100));
        a.admit(true, &ev(0xB0, 64, 127));
        assert!(a.admit(false, &ev(0xA0, 60, 50)));
        assert!(!b.admit(true, &ev(0xA0, 60, 50)));
        assert!(!a.admit(false, &ev(0xB0, 64, 127)), "a pedal pressed after the move reached the old track");
        assert!(b.admit(true, &ev(0xB0, 64, 127)));
        assert!(a.admit(false, &ev(0xB0, 64, 0)));
        assert!(b.admit(true, &ev(0xB0, 64, 0)));
        assert!(!a.admit(false, &ev(0xB0, 64, 0)), "a lifted pedal lifted twice");
    }

    #[test]
    fn pressure_goes_back_when_the_keys_are_up_and_the_bend_when_the_track_returns() {
        let mut a = LiveHeld::default();
        let mut out = Vec::with_capacity(8);
        a.arrive(true, &mut out);
        a.admit(true, &ev(0x90, 60, 100));
        a.admit(true, &ev(0xE0, 0, 0x60));
        a.admit(true, &ev(0xD0, 80, 0));
        a.settle(true, &mut out);
        assert!(out.is_empty(), "the target's pressure was put back under the player's hand");
        a.arrive(false, &mut out);
        a.settle(false, &mut out);
        assert!(out.is_empty(), "put back under a held key");
        a.admit(false, &ev(0x80, 60, 0));
        a.arrive(false, &mut out);
        a.settle(false, &mut out);
        let sent: Vec<_> = out.iter().map(|e| (e.status, e.data1, e.data2)).collect();
        assert_eq!(sent, [(0xD0, 0, 0)], "the release tail lost its bend");
        out.clear();
        a.arrive(false, &mut out);
        a.settle(false, &mut out);
        assert!(out.is_empty(), "put back twice");
        // Selected again: the bend goes back before anything is played.
        a.arrive(true, &mut out);
        let sent: Vec<_> = out.iter().map(|e| (e.status, e.data1, e.data2)).collect();
        assert_eq!(sent, [(0xE0, 0x00, 0x40)]);
        out.clear();
        a.arrive(true, &mut out);
        assert!(out.is_empty(), "the bend went back on every block");
    }

    #[test]
    fn a_controllers_all_notes_off_ends_its_channel_everywhere() {
        let (mut a, mut b) = (LiveHeld::default(), LiveHeld::default());
        a.admit(true, &ev(0x90, 60, 100));
        assert!(a.admit(false, &ev(0xB0, ALL_NOTES_OFF, 0)));
        assert!(b.admit(true, &ev(0xB0, ALL_NOTES_OFF, 0)));
        assert!(!a.admit(false, &ev(0x80, 60, 0)));
    }
}
