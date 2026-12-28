//! The same playing heard on two ports, taken once.
//!
//! Phosphor listens to every MIDI input at once. A keyboard on USB whose
//! five-pin MIDI OUT is also cabled into an audio interface's MIDI IN
//! arrives twice: on its own port, and a millisecond later — one message's
//! time down the cable — as the very same bytes on the interface's port.
//! Every note sounds twice and records twice, and since a track lets a
//! key's release through once, the second copy of each note hangs on to
//! the next release or the clip's end.
//!
//! So a channel message whose bytes another port delivered within
//! [`ECHO_WINDOW_MICROS`] is that message's copy and is dropped. Each
//! message can take away one copy only, so a key played fast on one
//! keyboard is never mistaken for its own echo, and a port is never the
//! echo of itself: repeats on one port always pass. Clock and the other
//! system messages pass untouched — nothing in Phosphor follows them.

/// How far apart two ports may deliver one message and still be one
/// message: past what a ten-note chord takes down a MIDI cable (about
/// 6.4 ms) with USB's polling on top, and well under the 50 ms a hand
/// takes to play the same key again.
pub const ECHO_WINDOW_MICROS: u64 = 20_000;

/// How many recent messages are kept to match copies against: every
/// message of a dense passage inside the window. Past it the oldest is
/// forgotten, and its copy, should one still come, passes.
const ROOM: usize = 64;

/// A message seen, waiting for a copy.
#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    port: u16,
    key: [u8; 3],
    micros: u64,
    /// Still able to take a copy away: a matched message is spent.
    open: bool,
}

/// What a message turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// New playing: let it through.
    New,
    /// The copy of what port `of` delivered first: drop it.
    Echo { of: u16 },
}

/// The last moments of every port's messages, to tell a copy from new
/// playing. A fixed ring: nothing grows once it is made.
#[derive(Debug)]
pub struct EchoFilter {
    seen: [Seen; ROOM],
    next: usize,
}

impl Default for EchoFilter {
    fn default() -> Self {
        Self { seen: [Seen::default(); ROOM], next: 0 }
    }
}

impl EchoFilter {
    /// Whether `bytes`, arriving on `port` at `micros`
    /// ([`crate::clock::now_micros`]), is new playing or another port's
    /// copy. A walk of the ring — sixty-four comparisons, on a MIDI
    /// callback's thread, never the audio thread's.
    pub fn hear(&mut self, port: u16, bytes: &[u8], micros: u64) -> Heard {
        let Some(key) = key_of(bytes) else { return Heard::New };
        let copy = self.seen.iter_mut().find(|s| {
            s.open && s.port != port && s.key == key && micros.saturating_sub(s.micros) <= ECHO_WINDOW_MICROS
        });
        if let Some(original) = copy {
            original.open = false;
            return Heard::Echo { of: original.port };
        }
        self.seen[self.next] = Seen { port, key, micros, open: true };
        self.next = (self.next + 1) % ROOM;
        Heard::New
    }
}

/// What two copies of a channel message share: its bytes, with a release
/// told by key alone — one port may send a note-on at velocity zero where
/// the other sends a note-off, or a different release velocity. `None`
/// for system messages, which are never matched.
fn key_of(bytes: &[u8]) -> Option<[u8; 3]> {
    let status = *bytes.first()?;
    if !(0x80..0xF0).contains(&status) {
        return None;
    }
    let data1 = bytes.get(1).copied().unwrap_or(0);
    let data2 = bytes.get(2).copied().unwrap_or(0);
    let release = status & 0xF0 == 0x80 || (status & 0xF0 == 0x90 && data2 == 0);
    Some(if release { [0x80 | (status & 0x0F), data1, 0] } else { [status, data1, data2] })
}

#[cfg(test)]
mod tests {
    use super::*;

    const USB: u16 = 0;
    const DIN: u16 = 1;

    #[test]
    fn a_copy_on_another_port_is_dropped_and_names_the_first() {
        let mut f = EchoFilter::default();
        assert_eq!(f.hear(USB, &[0x90, 60, 100], 1_000), Heard::New);
        assert_eq!(f.hear(DIN, &[0x90, 60, 100], 1_960), Heard::Echo { of: USB });
        // The release, sent as a zero-velocity note-on down the cable.
        assert_eq!(f.hear(USB, &[0x80, 60, 64], 300_000), Heard::New);
        assert_eq!(f.hear(DIN, &[0x90, 60, 0], 301_000), Heard::Echo { of: USB });
    }

    #[test]
    fn fast_repeats_on_one_keyboard_all_pass_and_each_takes_one_copy() {
        let mut f = EchoFilter::default();
        // A trill on one key, 15 ms a note, each echoed a millisecond on.
        let mut passed = 0;
        for i in 0..8u64 {
            let at = i * 15_000;
            let (on, off) = ([0x90, 60, 90], [0x80, 60, 0]);
            for (bytes, t) in [(on, at), (off, at + 7_000)] {
                passed += usize::from(f.hear(USB, &bytes, t) == Heard::New);
                assert!(matches!(f.hear(DIN, &bytes, t + 1_000), Heard::Echo { .. }), "a copy got through at {t}");
            }
        }
        assert_eq!(passed, 16, "the player's own notes were taken for copies");
    }

    #[test]
    fn the_same_port_is_never_its_own_echo_nor_is_a_late_or_different_message() {
        let mut f = EchoFilter::default();
        assert_eq!(f.hear(USB, &[0xB0, 1, 64], 0), Heard::New);
        assert_eq!(f.hear(USB, &[0xB0, 1, 64], 500), Heard::New, "a repeat on one port was dropped");
        assert_eq!(f.hear(DIN, &[0x90, 62, 100], 1_000), Heard::New);
        assert_eq!(f.hear(USB, &[0x90, 62, 101], 1_500), Heard::New, "another velocity is other playing");
        assert_eq!(f.hear(USB, &[0x91, 62, 100], 1_600), Heard::New, "another channel is other playing");
        assert_eq!(f.hear(USB, &[0x90, 62, 100], 1_000 + ECHO_WINDOW_MICROS + 1), Heard::New, "too late to be a copy");
        assert_eq!(f.hear(DIN, &[0xF8], 2_000), Heard::New);
        assert_eq!(f.hear(USB, &[0xF8], 2_100), Heard::New, "a system message was matched");
    }
}
