//! A voice's pitch as a face can draw it: what a pitch-correcting effect —
//! Tune — publishes for its curve, its strip and its meter.
//!
//! The same design as [`super::BandMeter`]: the audio thread is the only
//! writer, everything is an atomic, and nothing is allocated once it is
//! built. What is new is the history. The curve needs the last couple of
//! seconds of pitch, one reading per detector hop, and the window and the
//! terminal may both be drawing it — so it is a ring of atomics every
//! reader can walk, rather than the fx tap's single-reader queue
//! ([`super::tap`]), which hands each frame to one reader only and would
//! starve the second. A reader that falls a whole ring behind sees newer
//! readings where older ones were: a curve one frame early at its far
//! edge, never a torn reading, since each one is a single atomic word.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Hops the history holds: at Tune's 2.67 ms hop, 2.7 seconds — the
/// longest curve a face draws.
pub const PITCH_HISTORY: usize = 1024;

/// One hop of the curve: the pitch sung and the pitch put out, as MIDI
/// note numbers with a fraction (69.0 is the reference A), `None` where
/// nothing was pitched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchHop {
    pub input: Option<f32>,
    pub output: Option<f32>,
}

/// What the effect is doing now, for the meter and the strip.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PitchNow {
    /// The note it is correcting to, as a MIDI number, while it corrects.
    pub target: Option<u8>,
    /// How far the voice is from that note before correction, in cents.
    pub cents: f32,
    /// The notes it may correct to now, and the chord's tones among them,
    /// as pitch-class masks (bit 0 = C).
    pub allowed: u16,
    pub chord: u16,
    /// More than one note is sounding: it is passing the sound through.
    pub polyphonic: bool,
    /// The notes held where it plays to played notes, as a pitch-class
    /// mask (0 for none held); `None` where it follows the song.
    pub held: Option<u16>,
}

/// What the UI reads.
#[derive(Debug)]
pub struct PitchMeter {
    hops: [AtomicU64; PITCH_HISTORY],
    /// Hops written since the meter was made or reset.
    written: AtomicU64,
    target: AtomicU32,
    cents: AtomicU32,
    masks: AtomicU32,
    polyphonic: AtomicU32,
    /// The held mask, with [`PLAYED`] set while it plays to played notes.
    held: AtomicU32,
}

/// The bit of the held word that says notes are played to at all.
const PLAYED: u32 = 1 << 16;

impl Default for PitchMeter {
    fn default() -> Self {
        Self::new()
    }
}

/// `None` travels as NaN.
fn pack(hop: PitchHop) -> u64 {
    let bits = |v: Option<f32>| u64::from(v.unwrap_or(f32::NAN).to_bits());
    bits(hop.input) << 32 | bits(hop.output)
}

fn unpack(word: u64) -> PitchHop {
    let value = |bits: u64| Some(f32::from_bits(bits as u32)).filter(|v| v.is_finite());
    PitchHop { input: value(word >> 32), output: value(word & 0xFFFF_FFFF) }
}

const NO_TARGET: u32 = u32::MAX;

impl PitchMeter {
    #[must_use]
    pub fn new() -> Self {
        let empty = pack(PitchHop { input: None, output: None });
        Self {
            hops: std::array::from_fn(|_| AtomicU64::new(empty)),
            written: AtomicU64::new(0),
            target: AtomicU32::new(NO_TARGET),
            cents: AtomicU32::new(0),
            masks: AtomicU32::new(0),
            polyphonic: AtomicU32::new(0),
            held: AtomicU32::new(0),
        }
    }

    /// Forget the curve and what it was doing.
    pub fn reset(&self) {
        self.written.store(0, Ordering::Release);
        self.publish(PitchNow::default());
    }

    /// One hop of the curve. Audio thread, the only writer: two stores.
    pub fn push(&self, hop: PitchHop) {
        let at = self.written.load(Ordering::Relaxed);
        self.hops[(at % PITCH_HISTORY as u64) as usize].store(pack(hop), Ordering::Relaxed);
        self.written.store(at + 1, Ordering::Release);
    }

    /// What it is doing now, once a block.
    pub fn publish(&self, now: PitchNow) {
        self.target.store(now.target.map_or(NO_TARGET, u32::from), Ordering::Relaxed);
        self.cents.store(now.cents.to_bits(), Ordering::Relaxed);
        self.masks.store(u32::from(now.allowed) | u32::from(now.chord) << 16, Ordering::Relaxed);
        self.polyphonic.store(u32::from(now.polyphonic), Ordering::Relaxed);
        self.held.store(now.held.map_or(0, |mask| PLAYED | u32::from(mask)), Ordering::Relaxed);
    }

    #[must_use]
    pub fn now(&self) -> PitchNow {
        let masks = self.masks.load(Ordering::Relaxed);
        let target = self.target.load(Ordering::Relaxed);
        PitchNow {
            target: (target != NO_TARGET).then_some(target as u8),
            cents: f32::from_bits(self.cents.load(Ordering::Relaxed)),
            allowed: masks as u16,
            chord: (masks >> 16) as u16,
            polyphonic: self.polyphonic.load(Ordering::Relaxed) != 0,
            held: Some(self.held.load(Ordering::Relaxed)).filter(|w| w & PLAYED != 0).map(|w| w as u16 & 0x0FFF),
        }
    }

    /// Hops written so far: a face that remembers it knows whether the
    /// curve moved since it last drew.
    #[must_use]
    pub fn written(&self) -> u64 {
        self.written.load(Ordering::Acquire)
    }

    /// The newest hops, oldest first, into `out`: as many as it holds, at
    /// most [`PITCH_HISTORY`]. Answers how many it wrote.
    pub fn history(&self, out: &mut [PitchHop]) -> usize {
        let written = self.written();
        let n = (out.len().min(PITCH_HISTORY) as u64).min(written) as usize;
        for (i, slot) in out[..n].iter_mut().enumerate() {
            let at = written - n as u64 + i as u64;
            *slot = unpack(self.hops[(at % PITCH_HISTORY as u64) as usize].load(Ordering::Relaxed));
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The curve comes back oldest first, the newest last, and wraps
    /// round its ring; `None` survives the trip.
    #[test]
    fn the_history_comes_back_in_order_through_the_wrap() {
        let meter = PitchMeter::new();
        let mut out = [PitchHop { input: None, output: None }; 8];
        assert_eq!(meter.history(&mut out), 0);
        for i in 0..(PITCH_HISTORY + 5) {
            let input = (!i.is_multiple_of(3)).then_some(i as f32);
            meter.push(PitchHop { input, output: Some(i as f32 + 0.5) });
        }
        assert_eq!(meter.history(&mut out), 8);
        let last = PITCH_HISTORY + 4;
        for (k, hop) in out.iter().enumerate() {
            let i = last - 7 + k;
            assert_eq!(hop.output, Some(i as f32 + 0.5));
            assert_eq!(hop.input, (!i.is_multiple_of(3)).then_some(i as f32));
        }
        meter.reset();
        assert_eq!(meter.history(&mut out), 0);
    }

    #[test]
    fn what_it_is_doing_now_comes_through() {
        let meter = PitchMeter::new();
        assert_eq!(meter.now(), PitchNow::default());
        let now = PitchNow { target: Some(64), cents: -18.0, allowed: 0x0AB5, chord: 0x0091, polyphonic: true, held: None };
        meter.publish(now);
        assert_eq!(meter.now(), now);
        // Played notes, some held and none held, each come through as such.
        for held in [Some(0x0091), Some(0)] {
            meter.publish(PitchNow { held, ..now });
            assert_eq!(meter.now().held, held);
        }
    }
}
