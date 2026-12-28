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
//! Two ports are only taken for an echo pair once they have shown it: one
//! port's note-on copied by the other, within [`ECHO_WINDOW_MICROS`],
//! [`CONFIRM`] times running, with no note-on of the copying port's own in
//! between. Two players on two identical controllers do not strike the
//! same key at the same velocity three times running inside 20 ms, so
//! their playing is never thinned. Once a pair is confirmed, every channel
//! message the copying port sends that the other delivered first within
//! the window is dropped; a note-on of its own that matches nothing undoes
//! the pair, and it must show itself again. Each message can take away one
//! copy only, so a key played fast on one keyboard is never mistaken for
//! its own echo, and repeats on one port always pass. Until a pair is
//! confirmed its first notes arrive twice; the recorder keeps a strike
//! heard twice in moments as one note, so the take has each once. Clock and
//! the other system messages pass untouched — nothing in Phosphor follows
//! them.

/// How far apart two ports may deliver one message and still be one
/// message: past what a ten-note chord takes down a MIDI cable (about
/// 6.4 ms) with USB's polling on top, and well under the 50 ms a hand
/// takes to play the same key again.
pub const ECHO_WINDOW_MICROS: u64 = 20_000;

/// How many note-ons running one port must copy from another before the
/// two are an echo pair.
pub const CONFIRM: u8 = 3;

/// How many recent messages are kept to match copies against: every
/// message of a dense passage inside the window. Past it the oldest is
/// forgotten, and its copy, should one still come, passes.
const ROOM: usize = 64;

/// How many port pairs are watched at once: more than any studio has.
const PAIRS: usize = 8;

/// A message seen, waiting for a copy.
#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    port: u16,
    key: [u8; 3],
    micros: u64,
    /// Still able to take a copy away: a matched message is spent.
    open: bool,
}

/// Port `copy` repeating port `of`, and how sure that is.
#[derive(Debug, Clone, Copy, Default)]
struct Pair {
    copy: u16,
    of: u16,
    matched: u8,
    used: bool,
}

/// What a message turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// New playing — or a copy from a pair not yet confirmed: let it
    /// through.
    New,
    /// The copy of what port `of` delivered first, from a confirmed echo
    /// pair: drop it.
    Echo { of: u16 },
}

/// The last moments of every port's messages and the pairs of ports seen
/// copying each other. Fixed in size: nothing grows once it is made.
#[derive(Debug)]
pub struct EchoFilter {
    seen: [Seen; ROOM],
    next: usize,
    pairs: [Pair; PAIRS],
}

impl Default for EchoFilter {
    fn default() -> Self {
        Self { seen: [Seen::default(); ROOM], next: 0, pairs: [Pair::default(); PAIRS] }
    }
}

impl EchoFilter {
    /// Whether `bytes`, arriving on `port` at `micros`
    /// ([`crate::clock::now_micros`]), is to be let through. A walk of the
    /// ring — sixty-four comparisons, on a MIDI callback's thread, never
    /// the audio thread's.
    pub fn hear(&mut self, port: u16, bytes: &[u8], micros: u64) -> Heard {
        let Some(key) = key_of(bytes) else { return Heard::New };
        let note_on = key[0] & 0xF0 == 0x90;
        let copy = self.seen.iter_mut().find(|s| {
            s.open && s.port != port && s.key == key && micros.saturating_sub(s.micros) <= ECHO_WINDOW_MICROS
        });
        if let Some(original) = copy {
            original.open = false;
            let of = original.port;
            let pair = self.pair(port, of);
            if pair.matched >= CONFIRM {
                return Heard::Echo { of };
            }
            if note_on {
                pair.matched += 1;
            }
            return Heard::New;
        }
        if note_on {
            // Playing of its own: whatever it seemed to copy, it does not.
            for pair in self.pairs.iter_mut().filter(|p| p.used && p.copy == port) {
                pair.matched = 0;
            }
        }
        self.seen[self.next] = Seen { port, key, micros, open: true };
        self.next = (self.next + 1) % ROOM;
        Heard::New
    }

    /// The pair of `copy` repeating `of`, made if it is new — in the place
    /// of the least sure pair when all are taken.
    fn pair(&mut self, copy: u16, of: u16) -> &mut Pair {
        let at = self
            .pairs
            .iter()
            .position(|p| p.used && (p.copy, p.of) == (copy, of))
            .or_else(|| self.pairs.iter().position(|p| !p.used))
            .unwrap_or_else(|| (0..PAIRS).min_by_key(|&i| self.pairs[i].matched).unwrap_or(0));
        let pair = &mut self.pairs[at];
        if !(pair.used && (pair.copy, pair.of) == (copy, of)) {
            *pair = Pair { copy, of, matched: 0, used: true };
        }
        pair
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

    /// A keyboard played on USB and echoed down a cable, note by note: the
    /// first notes' copies pass while the pair shows itself, then every
    /// copy — strikes and releases — is dropped, naming the first port.
    fn play(f: &mut EchoFilter, key: u8, at: u64) -> [Heard; 4] {
        [
            f.hear(USB, &[0x90, key, 100], at),
            f.hear(DIN, &[0x90, key, 100], at + 960),
            f.hear(USB, &[0x80, key, 64], at + 200_000),
            f.hear(DIN, &[0x90, key, 0], at + 201_000),
        ]
    }

    #[test]
    fn an_echo_pair_is_caught_once_it_has_shown_itself() {
        let mut f = EchoFilter::default();
        // Each of the first notes' strikes is heard twice; the release of
        // the note that makes the pair sure is already heard once.
        for n in 0..u64::from(CONFIRM) {
            assert_eq!(play(&mut f, 60, n * 300_000)[..2], [Heard::New; 2], "note {n} was dropped before the pair was sure");
        }
        let echo = Heard::Echo { of: USB };
        assert_eq!(play(&mut f, 62, 1_000_000), [Heard::New, echo, Heard::New, echo]);
    }

    #[test]
    fn fast_repeats_on_one_keyboard_all_pass_and_each_takes_one_copy() {
        let mut f = EchoFilter::default();
        for n in 0..u64::from(CONFIRM) {
            play(&mut f, 48, n * 300_000);
        }
        // A trill on one key, 15 ms a note, each echoed a millisecond on.
        let mut passed = 0;
        for i in 0..8u64 {
            let at = 2_000_000 + i * 15_000;
            for (bytes, t) in [([0x90, 60, 90], at), ([0x80, 60, 0], at + 7_000)] {
                passed += usize::from(f.hear(USB, &bytes, t) == Heard::New);
                assert!(matches!(f.hear(DIN, &bytes, t + 1_000), Heard::Echo { .. }), "a copy got through at {t}");
            }
        }
        assert_eq!(passed, 16, "the player's own notes were taken for copies");
    }

    /// Two players on two identical boxes: a coincidence or two is not a
    /// pair, and a note of the second box's own undoes what there was.
    #[test]
    fn two_players_hitting_the_same_key_together_both_land() {
        let mut f = EchoFilter::default();
        for round in 0..5u64 {
            let at = round * 400_000;
            assert_eq!(f.hear(USB, &[0x99, 36, 120], at), Heard::New);
            assert_eq!(f.hear(DIN, &[0x99, 36, 120], at + 3_000), Heard::New, "round {round}: a player's hit was dropped");
            // The second player goes on alone.
            assert_eq!(f.hear(DIN, &[0x99, 38, 90], at + 100_000), Heard::New);
        }
    }

    #[test]
    fn a_note_of_its_own_undoes_a_confirmed_pair() {
        let mut f = EchoFilter::default();
        for n in 0..u64::from(CONFIRM) {
            play(&mut f, 60, n * 300_000);
        }
        assert_eq!(f.hear(DIN, &[0x90, 70, 80], 2_000_000), Heard::New);
        assert_eq!(play(&mut f, 62, 3_000_000)[1], Heard::New, "the pair was kept after the port played on its own");
    }

    #[test]
    fn the_same_port_is_never_its_own_echo_nor_is_a_late_or_different_message() {
        let mut f = EchoFilter::default();
        for n in 0..u64::from(CONFIRM) {
            play(&mut f, 50, n * 300_000);
        }
        let t = 5_000_000;
        assert_eq!(f.hear(USB, &[0xB0, 1, 64], t), Heard::New);
        assert_eq!(f.hear(USB, &[0xB0, 1, 64], t + 500), Heard::New, "a repeat on one port was dropped");
        assert_eq!(f.hear(USB, &[0x90, 62, 100], t + 1_000), Heard::New);
        assert_eq!(f.hear(DIN, &[0x90, 62, 101], t + 1_500), Heard::New, "another velocity is other playing");
        assert_eq!(f.hear(USB, &[0x90, 64, 100], t + 2_000), Heard::New);
        assert_eq!(f.hear(DIN, &[0x90, 64, 100], t + 2_000 + ECHO_WINDOW_MICROS + 1), Heard::New, "too late to be a copy");
        assert_eq!(f.hear(USB, &[0xF8], t + 3_000), Heard::New);
        assert_eq!(f.hear(DIN, &[0xF8], t + 3_100), Heard::New, "a system message was matched");
    }
}
