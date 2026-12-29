//! Where an effect's modulator is in its cycle, seated on the song.
//!
//! Shared by the effects that sweep something in time with the music — the
//! time processor's sweep, the filter's LFO — so "a render sweeps as
//! playback did" is written once. Moved here out of the time processor
//! unchanged, operation for operation, which is why it renders bit for bit
//! as it did.
//!
//! While the song plays the phase is seated on the song's position when the
//! song starts, and again whenever the position jumps — a locate, a loop —
//! so a render from a bar sweeps as playback from that bar did. Between
//! those it integrates sample by sample, which is what keeps a render the
//! same render whatever blocks it is cut into. Stopped, it runs free.

use phosphor_plugin::TransportInfo;

/// How far the song's position may differ from where the phase expected it
/// before it is seated on it again: a locate, not a rounding.
const JUMP_SECONDS: f64 = 0.001;

/// How fast a modulator runs: free in hertz, or locked to the song at so
/// many quarter notes a cycle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Rate {
    Hz(f64),
    Beats(f64),
}

/// The song's tempo, or 120 where the transport has none worth reading.
#[must_use]
pub(crate) fn song_tempo(transport: &TransportInfo) -> f64 {
    if transport.tempo_bpm.is_finite() && transport.tempo_bpm > 0.0 { transport.tempo_bpm } else { 120.0 }
}

/// A phase 0 to 1, the whole cycles it has run, and the song it follows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SongPhase {
    phase: f64,
    /// Whole cycles run: a new level for a sample-and-hold each one.
    cycle: i64,
    /// Cycles a sample, settled once a block.
    step: f64,
    /// Where the song was expected to be at the start of the next block.
    expected: f64,
    playing: bool,
}

impl SongPhase {
    pub(crate) const fn new() -> Self {
        Self { phase: 0.0, cycle: 0, step: 0.0, expected: 0.0, playing: false }
    }

    /// Back to the top of the cycle, stopped.
    pub(crate) fn reset(&mut self) {
        self.phase = 0.0;
        self.cycle = 0;
        self.playing = false;
        self.expected = 0.0;
    }

    pub(crate) fn phase(&self) -> f64 {
        self.phase
    }

    pub(crate) fn cycle(&self) -> i64 {
        self.cycle
    }

    /// Cycles a second at `rate` under the song's tempo.
    #[must_use]
    pub(crate) fn hz(rate: Rate, transport: &TransportInfo) -> f64 {
        match rate {
            Rate::Hz(hz) => hz,
            Rate::Beats(beats) => song_tempo(transport) / 60.0 / beats,
        }
    }

    /// The step for this block, ticked at `tick_rate`, and where in the
    /// cycle the song puts the phase. `frames` is how many session samples
    /// (at `host_rate`) the block holds.
    pub(crate) fn resolve(&mut self, rate: Rate, transport: &TransportInfo, tick_rate: f64, host_rate: f64, frames: usize) {
        let hz = Self::hz(rate, transport);
        self.step = hz / tick_rate;
        if transport.playing && (!self.playing || (transport.seconds - self.expected).abs() > JUMP_SECONDS) {
            let cycles = match rate {
                Rate::Beats(beats) => transport.beats / beats,
                Rate::Hz(_) => transport.seconds * hz,
            };
            self.phase = cycles.rem_euclid(1.0);
            self.cycle = cycles.floor() as i64;
        }
        self.playing = transport.playing;
        self.expected = transport.seconds + frames as f64 / host_rate;
    }

    /// One tick on: the phase after it.
    #[inline]
    pub(crate) fn tick(&mut self) -> f64 {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.cycle = self.cycle.wrapping_add(1);
        }
        self.phase
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing_at(beats: f64, bpm: f64) -> TransportInfo {
        TransportInfo { playing: true, beats, seconds: beats * 60.0 / bpm, tempo_bpm: bpm, ..TransportInfo::default() }
    }

    /// A synced phase is seated on the song's beats, so a quarter-note
    /// cycle is at the top of a cycle on every beat, whatever block it
    /// starts in.
    #[test]
    fn a_synced_phase_sits_on_the_beat() {
        let mut clock = SongPhase::new();
        clock.resolve(Rate::Beats(1.0), &playing_at(2.25, 120.0), 48_000.0, 48_000.0, 512);
        assert!((clock.phase() - 0.25).abs() < 1.0e-12);
        assert_eq!(clock.cycle(), 2);
        // Half a second at 120 BPM is a beat: back to a quarter of a cycle.
        for _ in 0..24_000 {
            clock.tick();
        }
        assert!((clock.phase() - 0.25).abs() < 1.0e-9, "{}", clock.phase());
        assert_eq!(clock.cycle(), 3);
    }
}
