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
//! cannot predict a rule that splits them — and a track left behind with
//! its bend off centre or its pressure up has both put back once its last
//! key and its pedal are up, so it is never found bent next time. The mod
//! wheel is a position the player set, and is left alone.
//!
//! One book a track, read by every live input: they all arrive through
//! the one ring the mixer drains, so this is the only routing there is.

use phosphor_plugin::MidiEvent;

/// The sustain pedal's controller number.
const SUSTAIN: u8 = 64;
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
            0xB0 if ev.data1 == SUSTAIN => {
                if ev.data2 >= 64 {
                    if target {
                        self.pedal |= chan_bit;
                    }
                    target
                } else {
                    let down = self.pedal & chan_bit != 0;
                    self.pedal &= !chan_bit;
                    target || down
                }
            }
            0xB0 if matches!(ev.data1, ALL_SOUND_OFF | ALL_NOTES_OFF) => {
                let held = self.keys[channel] != 0;
                self.keys[channel] = 0;
                target || held
            }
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

    /// On a track that is not the target: put back the bend and pressure
    /// it was left with, on each channel whose keys and pedal are all up.
    /// Pushes at most two events a channel, never past the list's room —
    /// the list is the track's own, sized off the audio thread.
    pub(crate) fn settle(&mut self, target: bool, out: &mut Vec<MidiEvent>) {
        if target || self.bent | self.pressed == 0 {
            return;
        }
        for channel in 0..16u8 {
            let bit = 1u16 << channel;
            if self.keys[usize::from(channel)] != 0 || self.pedal & bit != 0 {
                continue;
            }
            if self.bent & bit != 0 && out.len() < out.capacity() {
                out.push(MidiEvent { sample_offset: 0, status: 0xE0 | channel, data1: BEND_CENTRE.0, data2: BEND_CENTRE.1 });
                self.bent &= !bit;
            }
            if self.pressed & bit != 0 && out.len() < out.capacity() {
                out.push(MidiEvent { sample_offset: 0, status: 0xD0 | channel, data1: 0, data2: 0 });
                self.pressed &= !bit;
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
        a.admit(true, &ev(0xB0, SUSTAIN, 127));
        assert!(a.admit(false, &ev(0xA0, 60, 50)));
        assert!(!b.admit(true, &ev(0xA0, 60, 50)));
        assert!(!a.admit(false, &ev(0xB0, SUSTAIN, 127)), "a pedal pressed after the move reached the old track");
        assert!(b.admit(true, &ev(0xB0, SUSTAIN, 127)));
        assert!(a.admit(false, &ev(0xB0, SUSTAIN, 0)));
        assert!(b.admit(true, &ev(0xB0, SUSTAIN, 0)));
        assert!(!a.admit(false, &ev(0xB0, SUSTAIN, 0)), "a lifted pedal lifted twice");
    }

    #[test]
    fn a_track_left_bent_is_put_back_once_its_keys_and_pedal_are_up() {
        let mut a = LiveHeld::default();
        a.admit(true, &ev(0x90, 60, 100));
        a.admit(true, &ev(0xE0, 0, 0x60));
        a.admit(true, &ev(0xD0, 80, 0));
        let mut out = Vec::with_capacity(8);
        a.settle(true, &mut out);
        assert!(out.is_empty(), "the target's bend was put back under the player's hand");
        a.settle(false, &mut out);
        assert!(out.is_empty(), "the bend was put back under a held key");
        a.admit(false, &ev(0x80, 60, 0));
        a.settle(false, &mut out);
        let sent: Vec<_> = out.iter().map(|e| (e.status, e.data1, e.data2)).collect();
        assert_eq!(sent, [(0xE0, 0x00, 0x40), (0xD0, 0, 0)]);
        out.clear();
        a.settle(false, &mut out);
        assert!(out.is_empty(), "put back twice");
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
