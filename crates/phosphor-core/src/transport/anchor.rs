//! Where the playhead was, and when: the pair the recorder measures every
//! live note against, published for anyone else who has to place one.
//!
//! The audio thread drains MIDI at the top of each block and places each
//! message back from that block's first tick by its age. The app's capture
//! of what was played (Space+K) reads the same pair, so it places a note
//! exactly as the recorder would — rather than from wherever the playhead
//! happens to be when the screen gets round to looking, which is up to a
//! block later.
//!
//! The two numbers have to be read together, so they are a sequence lock:
//! one writer, the audio thread, does four relaxed-or-release stores and
//! never waits; a reader that catches a write in progress reads again.

use std::sync::atomic::{fence, AtomicI64, AtomicU64, Ordering};

/// A block's first tick and the clock when its MIDI was drained.
#[derive(Debug, Default)]
pub struct Anchor {
    /// Odd while a write is in progress.
    seq: AtomicU64,
    tick: AtomicI64,
    micros: AtomicU64,
}

impl Anchor {
    /// Publish a block's first tick and when its MIDI was drained. Audio
    /// thread: constant time, no allocation, no lock, never waits.
    pub fn publish(&self, tick: i64, micros: u64) {
        let seq = self.seq.load(Ordering::Relaxed);
        self.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        self.tick.store(tick, Ordering::Relaxed);
        self.micros.store(micros, Ordering::Relaxed);
        self.seq.store(seq.wrapping_add(2), Ordering::Release);
    }

    /// The last pair published, read whole; `None` before the first block.
    #[must_use]
    pub fn read(&self) -> Option<(i64, u64)> {
        loop {
            let before = self.seq.load(Ordering::Acquire);
            if before % 2 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let tick = self.tick.load(Ordering::Relaxed);
            let micros = self.micros.load(Ordering::Relaxed);
            fence(Ordering::Acquire);
            if self.seq.load(Ordering::Relaxed) == before {
                return (before > 0).then_some((tick, micros));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn nothing_is_read_before_the_first_block() {
        assert_eq!(Anchor::default().read(), None);
    }

    /// A reader racing the writer only ever sees a pair that was written
    /// together.
    #[test]
    fn the_pair_is_always_read_whole() {
        let anchor = Arc::new(Anchor::default());
        let writer = {
            let anchor = Arc::clone(&anchor);
            std::thread::spawn(move || {
                for i in 1..200_000i64 {
                    anchor.publish(i, i as u64 * 3);
                }
            })
        };
        for _ in 0..200_000 {
            if let Some((tick, micros)) = anchor.read() {
                assert_eq!(micros, tick as u64 * 3, "a torn read");
            }
        }
        writer.join().unwrap();
    }
}
