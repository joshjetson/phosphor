//! MIDI output: notes to hardware synths, and the clock to drum machines.
//!
//! The audio thread decides *what* is sent and *when*; it never sends.
//! A send through the operating system's MIDI service is a system call
//! that can block, so it has no place in a callback with a deadline. The
//! audio thread instead pushes each message, stamped with the moment it
//! should leave ([`crate::clock::now_micros`]), into a fixed-size lock-free
//! ring ([`OutTx`]); a thread of its own ([`sender`]) takes them off,
//! holds each until its moment and sends it.
//!
//! Because every block is rendered a little before it is heard, a message
//! stamped for when its block is heard is always in the future when it is
//! pushed: the sender has time to wait for it, and the hardware sounds as
//! the speakers do.
//!
//! Ports are numbered slots ([`MAX_PORTS`] of them). The front end decides
//! which port a slot is and opens it; the audio thread only ever names a
//! slot, a byte.

pub mod dll;
pub mod ports;
pub mod schedule;
pub mod sender;

use ringbuf::traits::{Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// How many output ports can be open at once.
pub const MAX_PORTS: usize = 16;

/// The destination that means "every port the clock goes to".
pub const CLOCK: u8 = 0xFF;

/// The channel that means "every channel", for a cut.
pub const ALL_CHANNELS: u8 = 0xFF;

/// The ring's room: a busy song's worth of notes and clock for several
/// blocks, with the sender draining it every millisecond.
const RING: usize = 4096;

/// One thing for the sender to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutEvent {
    /// When it should leave, on [`crate::clock::now_micros`]'s clock.
    pub at: u64,
    /// The port slot, or [`CLOCK`].
    pub dest: u8,
    pub kind: OutKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutKind {
    /// A message of one to three bytes.
    Bytes { len: u8, bytes: [u8; 3] },
    /// At its moment, end every note the port has down on `channel` (or
    /// on all of them): offs, the pedal up, the bend back to centre. What
    /// a stop and a mute send, after the notes already on their way.
    Release { channel: u8 },
    /// At once, drop every message still waiting for the port on
    /// `channel` (or all), then release as above: the route is changing
    /// or going, and nothing meant for it may follow.
    Cut { channel: u8 },
    /// [`OutKind::Cut`] on every channel of every port, then all notes off
    /// and all sound off on each: the panic key.
    Panic,
}

impl OutEvent {
    /// A message of one to three bytes for `dest` at `at`.
    #[must_use]
    pub fn bytes(at: u64, dest: u8, message: &[u8]) -> Self {
        let mut bytes = [0u8; 3];
        let len = message.len().min(3);
        bytes[..len].copy_from_slice(&message[..len]);
        Self { at, dest, kind: OutKind::Bytes { len: len as u8, bytes } }
    }
}

/// What both ends of the ring, and the screen, can read: two atomics.
#[derive(Debug, Default)]
pub struct OutShared {
    /// Pushes the ring had no room for, counted rather than waited on.
    dropped: AtomicU64,
    /// Whether the audio thread may push at any moment — the song plays,
    /// a count-in runs, the clock runs while stopped, or it pushed in the
    /// last second. While it is not, the sender sleeps until it is woken.
    busy: AtomicBool,
}

impl OutShared {
    /// How many events a full ring has dropped.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }
}

/// The audio thread's end of the ring.
pub struct OutTx {
    producer: HeapProd<OutEvent>,
    shared: Arc<OutShared>,
    /// Pushes made, full or not: what tells the engine it is still busy.
    pushes: u64,
}

impl OutTx {
    /// Hand `event` to the sender. Never blocks and never allocates; a
    /// full ring drops the event and counts it.
    pub fn push(&mut self, event: OutEvent) {
        self.pushes = self.pushes.wrapping_add(1);
        if self.producer.try_push(event).is_err() {
            self.shared.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// How many events a full ring has dropped.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.shared.dropped()
    }

    /// How many pushes have been made.
    #[must_use]
    pub fn pushes(&self) -> u64 {
        self.pushes
    }

    /// Say whether more may come at any moment. One atomic store.
    pub fn set_busy(&self, busy: bool) {
        self.shared.busy.store(busy, Ordering::Release);
    }

    /// The counters, for the screen to read.
    #[must_use]
    pub fn shared(&self) -> Arc<OutShared> {
        self.shared.clone()
    }
}

/// The sender's end of the ring.
pub struct OutRx {
    consumer: HeapCons<OutEvent>,
    shared: Arc<OutShared>,
}

impl OutRx {
    /// The next event waiting, if any.
    pub fn pop(&mut self) -> Option<OutEvent> {
        use ringbuf::traits::Consumer;
        self.consumer.try_pop()
    }

    /// Whether the audio thread may push at any moment.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.shared.busy()
    }
}

/// A linked pair: the audio thread's end and the sender's.
#[must_use]
pub fn ring() -> (OutTx, OutRx) {
    let (producer, consumer) = HeapRb::<OutEvent>::new(RING).split();
    let shared = Arc::new(OutShared::default());
    (OutTx { producer, shared: shared.clone(), pushes: 0 }, OutRx { consumer, shared })
}

/// Whether a status byte is a channel message — one with a channel in its
/// low four bits — rather than a system one.
#[must_use]
pub const fn is_channel_message(status: u8) -> bool {
    status >= 0x80 && status < 0xF0
}

/// How many data bytes follow a channel message's status.
#[must_use]
pub const fn data_len(status: u8) -> usize {
    match status & 0xF0 {
        0xC0 | 0xD0 => 1,
        _ => 2,
    }
}

/// A bank select and program change for `channel`, as a synth expects
/// them: CC 0, CC 32, then the program — each part only when it is set.
/// Programs are 0-based here, as on the wire.
#[must_use]
pub fn program_messages(channel: u8, msb: Option<u8>, lsb: Option<u8>, program: Option<u8>) -> Vec<[u8; 3]> {
    let ch = channel & 0x0F;
    let mut out = Vec::with_capacity(3);
    if let Some(msb) = msb {
        out.push([0xB0 | ch, 0, msb & 0x7F]);
    }
    if let Some(lsb) = lsb {
        out.push([0xB0 | ch, 32, lsb & 0x7F]);
    }
    if let Some(program) = program {
        out.push([0xC0 | ch, program & 0x7F, 0]);
    }
    out
}

/// What a synth on `channel` is told when its port opens or comes back:
/// all notes off, all sound off, the pedal up and the bend centred. A port
/// that vanished took the offs for its sounding notes with it, so these
/// are the only way to free what it was left holding.
#[must_use]
pub fn channel_reset(channel: u8) -> [[u8; 3]; 4] {
    let ch = channel & 0x0F;
    [[0xB0 | ch, 123, 0], [0xB0 | ch, 120, 0], [0xB0 | ch, 64, 0], [0xE0 | ch, 0, 0x40]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_ring_drops_and_counts_rather_than_waits() {
        let (mut tx, mut rx) = ring();
        for i in 0..RING as u64 + 5 {
            tx.push(OutEvent::bytes(i, 0, &[0xF8]));
        }
        assert_eq!(tx.dropped(), 5);
        assert_eq!(rx.pop().map(|e| e.at), Some(0));
    }

    #[test]
    fn a_program_change_is_preceded_by_its_bank() {
        assert_eq!(program_messages(2, Some(1), Some(5), Some(9)), vec![[0xB2, 0, 1], [0xB2, 32, 5], [0xC2, 9, 0]]);
        assert_eq!(program_messages(0, None, None, Some(0)), vec![[0xC0, 0, 0]]);
        assert!(program_messages(0, None, None, None).is_empty());
    }

    #[test]
    fn channel_messages_are_told_from_system_ones() {
        assert!(is_channel_message(0x90) && is_channel_message(0xEF));
        assert!(!is_channel_message(0xF8) && !is_channel_message(0x40));
        assert_eq!(data_len(0xC3), 1);
        assert_eq!(data_len(0xE0), 2);
    }
}
