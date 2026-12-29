//! The sender's book-keeping, apart from any port: which messages are
//! waiting and for when, which notes each port has down, and which ports
//! the clock goes to.
//!
//! Kept free of the operating system so every rule here — order, timing,
//! stuck-note safety, the clock's modes — is tested without a synth. The
//! sender thread ([`super::sender`]) is this with a clock and real ports.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::{is_channel_message, OutEvent, OutKind, ALL_CHANNELS, CLOCK, MAX_PORTS};
use crate::book::NoteBook;

/// When a port is sent the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClockMode {
    /// Never.
    #[default]
    Off,
    /// While the song plays, with Start, Stop and Continue.
    Play,
    /// Always — stopped too, at the song's tempo — so a synth's
    /// tempo-synced LFO and delay keep time while nothing plays.
    Always,
}

/// A port's clock settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClockOut {
    pub mode: ClockMode,
    /// How late the port's device acts on the clock, in microseconds: the
    /// clock leaves this much earlier. Negative sends it later.
    pub offset_us: i32,
}

/// One port's state.
#[derive(Debug, Default, Clone, Copy)]
struct Port {
    book: NoteBook,
    /// The channels with the sustain pedal down.
    pedal: u16,
    /// The channels with the pitch bend away from centre.
    bent: u16,
    clock: ClockOut,
    /// Whether this port's clock is running — after its Start or Continue,
    /// until its Stop.
    running: bool,
}

/// One message waiting. Ordered by when it leaves, then by when it came:
/// two messages for the same moment leave in the order they were made, so
/// an off pushed before a strike at the same instant stays before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Queued {
    at: u64,
    seq: u64,
    port: u8,
    kind: OutKind,
}

impl Ord for Queued {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.at, self.seq).cmp(&(other.at, other.seq))
    }
}

impl PartialOrd for Queued {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Everything waiting to be sent, and every port's state.
pub struct Scheduler {
    queue: BinaryHeap<Reverse<Queued>>,
    seq: u64,
    ports: [Port; MAX_PORTS],
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheduler {
    #[must_use]
    pub fn new() -> Self {
        Self { queue: BinaryHeap::with_capacity(8192), seq: 0, ports: [Port::default(); MAX_PORTS] }
    }

    /// Set where port `slot`'s clock goes.
    pub fn set_clock(&mut self, slot: u8, clock: ClockOut) {
        if let Some(port) = self.ports.get_mut(usize::from(slot)) {
            port.clock = clock;
        }
    }

    /// Port `slot` has gone, or is another port now: what it had down is
    /// nobody's to end any more, and nothing waiting for it is sent.
    pub fn forget(&mut self, slot: u8) {
        self.queue.retain(|Reverse(q)| q.port != slot);
        if let Some(port) = self.ports.get_mut(usize::from(slot)) {
            *port = Port { clock: port.clock, ..Port::default() };
        }
    }

    /// When the next message is due, if one is waiting.
    #[must_use]
    pub fn next_due(&self) -> Option<u64> {
        self.queue.peek().map(|Reverse(q)| q.at)
    }

    /// How many messages are waiting.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.queue.len()
    }

    /// Whether port `slot` has `key` down on `channel`.
    #[must_use]
    pub fn is_down(&self, slot: u8, channel: u8, key: u8) -> bool {
        self.ports.get(usize::from(slot)).is_some_and(|p| p.book.is_down(channel, key))
    }

    /// An event off the ring. A cut and a panic act at once; everything
    /// else waits for its moment. A clock event is queued once for each
    /// port the clock goes to, moved by that port's offset. `send` is how
    /// a message reaches a port, and answers whether it did.
    pub fn arrive(&mut self, event: OutEvent, send: &mut impl FnMut(u8, &[u8]) -> bool) {
        match event.kind {
            OutKind::Cut { channel } => {
                let slot = event.dest;
                self.queue.retain(|Reverse(q)| q.port != slot || !on_channel(q.kind, channel));
                self.release(slot, channel, send);
            }
            OutKind::Panic => {
                self.queue.retain(|Reverse(q)| matches!(q.kind, OutKind::Bytes { bytes, .. } if !is_channel_message(bytes[0])));
                for slot in 0..MAX_PORTS as u8 {
                    self.release(slot, ALL_CHANNELS, send);
                    for channel in 0..16u8 {
                        // All notes off, then all sound off: a synth that
                        // ignores one usually takes the other.
                        send(slot, &[0xB0 | channel, 123, 0]);
                        send(slot, &[0xB0 | channel, 120, 0]);
                    }
                }
            }
            _ if event.dest == CLOCK => {
                for slot in 0..MAX_PORTS as u8 {
                    let clock = self.ports[usize::from(slot)].clock;
                    if clock.mode == ClockMode::Off {
                        continue;
                    }
                    let at = shift(event.at, clock.offset_us);
                    self.enqueue(at, slot, event.kind);
                }
            }
            kind => self.enqueue(event.at, event.dest, kind),
        }
    }

    fn enqueue(&mut self, at: u64, port: u8, kind: OutKind) {
        if usize::from(port) >= MAX_PORTS {
            return;
        }
        self.seq = self.seq.wrapping_add(1);
        self.queue.push(Reverse(Queued { at, seq: self.seq, port, kind }));
    }

    /// Send everything due by `now`, in order. Answers how late the latest
    /// of them left, in microseconds.
    pub fn send_due(&mut self, now: u64, send: &mut impl FnMut(u8, &[u8]) -> bool) -> u64 {
        let mut latest = 0;
        while let Some(Reverse(q)) = self.queue.peek().copied() {
            if q.at > now {
                break;
            }
            self.queue.pop();
            latest = latest.max(now - q.at);
            match q.kind {
                OutKind::Bytes { len, bytes } => self.send_bytes(q.port, &bytes[..usize::from(len)], send),
                OutKind::Release { channel } => self.release(q.port, channel, send),
                // Only ever acted on as they arrive.
                OutKind::Cut { .. } | OutKind::Panic => {}
            }
        }
        latest
    }

    fn send_bytes(&mut self, slot: u8, message: &[u8], send: &mut impl FnMut(u8, &[u8]) -> bool) {
        let Some(&status) = message.first() else { return };
        let port = &mut self.ports[usize::from(slot)];
        match status {
            // The clock's ticks reach a port that only takes it while the
            // song plays only while its clock is running.
            0xF8 if port.clock.mode == ClockMode::Play && !port.running => return,
            0xFA | 0xFB => port.running = true,
            0xFC => port.running = false,
            _ => {}
        }
        if !send(slot, message) || !is_channel_message(status) || message.len() < 2 {
            return;
        }
        let channel = status & 0x0F;
        let bit = 1u16 << channel;
        let value = message.get(2).copied().unwrap_or(0);
        match status & 0xF0 {
            0x80 | 0x90 => port.book.note(status, message[1], value),
            0xB0 if message[1] == 64 => {
                if value >= 64 {
                    port.pedal |= bit;
                } else {
                    port.pedal &= !bit;
                }
            }
            0xE0 => {
                if message[1] == 0 && value == 0x40 {
                    port.bent &= !bit;
                } else {
                    port.bent |= bit;
                }
            }
            _ => {}
        }
    }

    /// End everything port `slot` has down on `channel` (or every
    /// channel): an off for each note, the pedal up and the bend back to
    /// centre where they were moved. Only what this side sent is ended —
    /// never an all-notes-off, which would also cut a note the player is
    /// holding on the synth's own keys.
    fn release(&mut self, slot: u8, channel: u8, send: &mut impl FnMut(u8, &[u8]) -> bool) {
        let Some(port) = self.ports.get_mut(usize::from(slot)) else { return };
        let ends = |c: u8| channel == ALL_CHANNELS || c == channel & 0x0F;
        port.book.release(|c, key| {
            if ends(c) {
                send(slot, &[0x80 | c, key, 0]);
            }
            ends(c)
        });
        for c in 0..16u8 {
            let bit = 1u16 << c;
            if !ends(c) {
                continue;
            }
            if port.pedal & bit != 0 {
                send(slot, &[0xB0 | c, 64, 0]);
                port.pedal &= !bit;
            }
            if port.bent & bit != 0 {
                send(slot, &[0xE0 | c, 0, 0x40]);
                port.bent &= !bit;
            }
        }
    }
}

/// Whether a waiting event is a channel message on `channel` (or on any,
/// for [`ALL_CHANNELS`]) — what a cut takes away. A marker for the port
/// is taken too: it was meant for the route that is going.
fn on_channel(kind: OutKind, channel: u8) -> bool {
    match kind {
        OutKind::Bytes { bytes, .. } => {
            is_channel_message(bytes[0]) && (channel == ALL_CHANNELS || bytes[0] & 0x0F == channel & 0x0F)
        }
        OutKind::Release { channel: c } => channel == ALL_CHANNELS || c == channel,
        OutKind::Cut { .. } | OutKind::Panic => false,
    }
}

/// `at` moved `offset_us` earlier (later when negative), never before 0.
fn shift(at: u64, offset_us: i32) -> u64 {
    if offset_us >= 0 {
        at.saturating_sub(offset_us as u64)
    } else {
        at.saturating_add(u64::from(offset_us.unsigned_abs()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What reached the ports, (slot, bytes).
    #[derive(Default)]
    struct Wire(Vec<(u8, Vec<u8>)>);

    impl Wire {
        fn send(&mut self) -> impl FnMut(u8, &[u8]) -> bool + '_ {
            |slot, bytes| {
                self.0.push((slot, bytes.to_vec()));
                true
            }
        }
    }

    fn note(at: u64, slot: u8, status: u8, key: u8, vel: u8) -> OutEvent {
        OutEvent::bytes(at, slot, &[status, key, vel])
    }

    #[test]
    fn messages_leave_in_time_order_and_ties_in_the_order_made() {
        let mut s = Scheduler::new();
        let mut wire = Wire::default();
        s.arrive(note(300, 0, 0x90, 64, 100), &mut wire.send());
        s.arrive(note(100, 0, 0x80, 60, 0), &mut wire.send());
        s.arrive(note(100, 0, 0x90, 60, 90), &mut wire.send());
        s.send_due(99, &mut wire.send());
        assert!(wire.0.is_empty(), "sent before its moment");
        s.send_due(100, &mut wire.send());
        assert_eq!(wire.0, vec![(0, vec![0x80, 60, 0]), (0, vec![0x90, 60, 90])]);
        s.send_due(1000, &mut wire.send());
        assert_eq!(wire.0.len(), 3);
        assert_eq!(s.next_due(), None);
    }

    #[test]
    fn a_release_ends_only_what_was_sent_and_puts_the_pedal_and_bend_back() {
        let mut s = Scheduler::new();
        let mut wire = Wire::default();
        for e in [
            note(0, 2, 0x93, 40, 100),
            note(0, 2, 0x93, 47, 100),
            note(0, 2, 0x83, 47, 0),
            OutEvent::bytes(0, 2, &[0xB3, 64, 127]),
            OutEvent::bytes(0, 2, &[0xE3, 0, 0x50]),
            OutEvent { at: 10, dest: 2, kind: OutKind::Release { channel: 3 } },
        ] {
            s.arrive(e, &mut wire.send());
        }
        s.send_due(10, &mut wire.send());
        let tail: Vec<_> = wire.0[5..].iter().map(|(_, b)| b.clone()).collect();
        assert_eq!(tail, vec![vec![0x83, 40, 0], vec![0xB3, 64, 0], vec![0xE3, 0, 0x40]]);
        assert!(!s.is_down(2, 3, 40));
        // Nothing left to end: a second release sends nothing.
        s.arrive(OutEvent { at: 20, dest: 2, kind: OutKind::Release { channel: 3 } }, &mut wire.send());
        s.send_due(20, &mut wire.send());
        assert_eq!(wire.0.len(), 8);
    }

    #[test]
    fn a_cut_drops_what_waits_for_the_route_and_ends_what_sounds() {
        let mut s = Scheduler::new();
        let mut wire = Wire::default();
        s.arrive(note(0, 1, 0x90, 60, 100), &mut wire.send());
        s.send_due(0, &mut wire.send());
        // Waiting: an on for the route being cut, and one for another
        // channel of the same port, which stays.
        s.arrive(note(50, 1, 0x90, 62, 100), &mut wire.send());
        s.arrive(note(50, 1, 0x91, 62, 100), &mut wire.send());
        s.arrive(OutEvent { at: 0, dest: 1, kind: OutKind::Cut { channel: 0 } }, &mut wire.send());
        assert_eq!(wire.0.last(), Some(&(1, vec![0x80, 60, 0])));
        s.send_due(100, &mut wire.send());
        assert_eq!(wire.0.last(), Some(&(1, vec![0x91, 62, 100])));
        assert_eq!(wire.0.len(), 3, "the cut route's note still went out");
    }

    #[test]
    fn the_panic_ends_everything_and_says_all_notes_off_everywhere() {
        let mut s = Scheduler::new();
        let mut wire = Wire::default();
        s.arrive(note(0, 4, 0x90, 60, 100), &mut wire.send());
        s.send_due(0, &mut wire.send());
        s.arrive(note(50, 4, 0x90, 61, 100), &mut wire.send());
        s.arrive(OutEvent { at: 0, dest: 0, kind: OutKind::Panic }, &mut wire.send());
        assert!(wire.0.contains(&(4, vec![0x80, 60, 0])));
        assert!(wire.0.contains(&(4, vec![0xBF, 123, 0])) && wire.0.contains(&(0, vec![0xB0, 120, 0])));
        let before = wire.0.len();
        s.send_due(100, &mut wire.send());
        assert_eq!(wire.0.len(), before, "a note waiting before the panic went out after it");
    }

    #[test]
    fn the_clock_goes_only_where_it_is_wanted_moved_by_each_offset() {
        let mut s = Scheduler::new();
        s.set_clock(0, ClockOut { mode: ClockMode::Play, offset_us: 0 });
        s.set_clock(3, ClockOut { mode: ClockMode::Always, offset_us: 2_000 });
        let mut wire = Wire::default();
        // Stopped: the playing-only port hears no ticks, the always port does.
        s.arrive(OutEvent::bytes(10_000, CLOCK, &[0xF8]), &mut wire.send());
        assert_eq!(s.waiting(), 2, "one tick for each of two ports");
        assert_eq!(s.next_due(), Some(8_000), "the offset port's tick is not early");
        s.send_due(10_000, &mut wire.send());
        assert_eq!(wire.0, vec![(3, vec![0xF8])], "the stopped play-only port got a tick");
        // Start: both run; the offset port gets each 2 ms early.
        s.arrive(OutEvent::bytes(20_000, CLOCK, &[0xFA]), &mut wire.send());
        s.arrive(OutEvent::bytes(20_000, CLOCK, &[0xF8]), &mut wire.send());
        assert_eq!(s.next_due(), Some(18_000));
        s.send_due(20_000, &mut wire.send());
        assert_eq!(wire.0[1..], [(3, vec![0xFA]), (3, vec![0xF8]), (0, vec![0xFA]), (0, vec![0xF8])]);
        // Stop: the play-only port's ticks stop with it.
        s.arrive(OutEvent::bytes(30_000, CLOCK, &[0xFC]), &mut wire.send());
        s.arrive(OutEvent::bytes(31_000, CLOCK, &[0xF8]), &mut wire.send());
        s.send_due(40_000, &mut wire.send());
        // The offset port's tick is due at 29 ms, ahead of the other's stop.
        assert_eq!(wire.0[5..], [(3, vec![0xFC]), (3, vec![0xF8]), (0, vec![0xFC])]);
    }

    #[test]
    fn a_port_that_went_takes_its_waiting_messages_and_book_with_it() {
        let mut s = Scheduler::new();
        let mut wire = Wire::default();
        s.arrive(note(0, 5, 0x90, 60, 100), &mut wire.send());
        s.send_due(0, &mut wire.send());
        s.arrive(note(10, 5, 0x80, 60, 0), &mut wire.send());
        s.forget(5);
        assert_eq!(s.waiting(), 0);
        assert!(!s.is_down(5, 0, 60));
    }

    #[test]
    fn a_message_a_port_refused_is_not_in_its_book() {
        let mut s = Scheduler::new();
        s.arrive(note(0, 0, 0x90, 60, 100), &mut |_, _| true);
        s.arrive(note(0, 1, 0x90, 60, 100), &mut |_, _| false);
        s.send_due(0, &mut |slot, _| slot == 0);
        assert!(s.is_down(0, 0, 60));
        assert!(!s.is_down(1, 0, 60));
    }
}
