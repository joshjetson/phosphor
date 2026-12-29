//! The MIDI clock: 24 ticks a beat, and Start, Stop, Continue and the song
//! position, for drum machines and sequencers that follow the song.
//!
//! The ticks are placed on the song's own grid — every 40th of the
//! transport's 960 ticks a beat — so they follow the tempo map block by
//! block, and a tick in a block that goes round the loop is placed on the
//! far side of the wrap where it falls, not at the block's edge. The loop's
//! wrap and a jump while playing tell the follower where the song went —
//! Stop, the song position, Continue, on the first tick there — so a drum
//! machine following a three-bar loop, or a loop from bar 5, stays on the
//! song's bar rather than counting its own pattern on. A synth that only reads
//! the clock for its tempo keeps it while stopped, when asked to, from a
//! free-running clock at the song's tempo.
//!
//! * Play from the very start: Start, then the first tick on the downbeat.
//! * Play from anywhere else: the song position of the next sixteenth,
//!   then Continue, then that sixteenth's tick — the follower is never told
//!   a place it has already passed.
//! * Stop: Stop. The playhead moved while stopped: its song position.
//!
//! What goes out is decided here, on the audio thread, and stamped; where
//! it goes — which ports, how early — is the sender's business.

use crate::tempo_map::TempoMap;
use crate::transport::Transport;

/// Song ticks between two clock ticks: 24 a beat.
pub const TICKS_PER_CLOCK: i64 = Transport::PPQ / 24;

/// Song ticks in a MIDI beat — a sixteenth — the unit of the song position.
pub const TICKS_PER_SIXTEENTH: i64 = Transport::PPQ / 4;

/// What one block of the song is, as the clock reads it.
#[derive(Debug, Clone, Copy)]
pub(super) struct ClockBlock<'a> {
    pub(super) playing: bool,
    /// Where the block starts, to the fraction of a tick.
    pub(super) position: f64,
    pub(super) ticks_per_frame: f64,
    /// The song's tempo map, when its tempo changes: the ticks are placed
    /// by its exact arithmetic rather than by the block's average tempo,
    /// so a clock tick is on its frame even in the block a change falls
    /// in. `None` for a song of one tempo, where the average is exact.
    pub(super) map: Option<&'a TempoMap>,
    pub(super) frames: usize,
    pub(super) loop_region: Option<(i64, i64)>,
    pub(super) bpm: f64,
    pub(super) sample_rate: u32,
}

/// The clock's state between blocks.
#[derive(Debug, Default)]
pub(super) struct MidiClock {
    pub(super) on: bool,
    /// Ticks while stopped too.
    pub(super) always: bool,
    /// A Start or Continue has gone out and no Stop since.
    running: bool,
    /// The song tick the next clock tick is due on.
    next: i64,
    /// Where the next block should begin if nothing moved the playhead.
    expect: f64,
    /// The Start, or the position and Continue, still to go out with the
    /// first tick.
    pending: Option<Opening>,
    /// Where the playhead stood stopped, so a move is told.
    parked: Option<i64>,
    /// Frames until the free-running clock's next tick.
    free: f64,
}

#[derive(Debug, Clone, Copy)]
enum Opening {
    Start,
    Continue { sixteenth: u16 },
    /// The song went somewhere else while playing — the loop's wrap, a
    /// jump: Stop, the new position, Continue, all on the first tick
    /// there.
    Relocate { sixteenth: u16 },
}

/// A song position message for `sixteenth`.
#[must_use]
pub fn song_position(sixteenth: u16) -> [u8; 3] {
    [0xF2, (sixteenth & 0x7F) as u8, ((sixteenth >> 7) & 0x7F) as u8]
}

impl MidiClock {
    /// One block: `emit` is handed each message and the frame of the block
    /// it belongs on, fractions and all — a frame below zero never, a frame
    /// past the block's end never.
    pub(super) fn block(&mut self, b: &ClockBlock, emit: &mut impl FnMut(f64, &[u8])) {
        if !self.on {
            if std::mem::take(&mut self.running) {
                emit(0.0, &[0xFC]);
            }
            self.parked = None;
            return;
        }
        if !b.playing {
            self.stopped(b, emit);
            return;
        }
        self.free = 0.0;
        self.parked = None;
        let p = b.position.max(0.0);
        if !self.running {
            self.running = true;
            let start = p.ceil() as i64;
            let first = if start == 0 { 0 } else { ceil_to(start, TICKS_PER_SIXTEENTH) };
            self.next = first;
            self.pending = Some(if first == 0 {
                Opening::Start
            } else {
                Opening::Continue { sixteenth: (first / TICKS_PER_SIXTEENTH).min(0x3FFF) as u16 }
            });
        } else if (p - self.expect).abs() > 2.0 {
            // The playhead was moved under a running clock.
            self.relocate(p.ceil() as i64);
        }
        let tpf = b.ticks_per_frame.max(f64::MIN_POSITIVE);
        let end = p + b.frames as f64 * tpf;
        let span = Span { tpf, map: b.map, rate: b.sample_rate };
        match b.loop_region {
            Some((start, loop_end)) if p < loop_end as f64 && end > loop_end as f64 && loop_end > start => {
                self.ticks(p, loop_end as f64, 0.0, &span, emit);
                let at = span.frames(p, loop_end);
                let after = start as f64 + (end - loop_end as f64);
                self.relocate(start);
                self.ticks(start as f64, after, at, &span, emit);
                self.expect = after;
            }
            _ => {
                self.ticks(p, end, 0.0, &span, emit);
                self.expect = end;
            }
        }
    }

    /// The song is now at `tick`, not where the clock was counting: the
    /// follower is stopped, told the next sixteenth and continued, on that
    /// sixteenth's tick — the ticks before it are held back, so it is
    /// never told a place the song has passed. A song position is only
    /// honoured while stopped, which is why the Stop: a follower told one
    /// while running mostly ignores it and drifts.
    fn relocate(&mut self, tick: i64) {
        let first = ceil_to(tick, TICKS_PER_SIXTEENTH);
        self.next = first;
        self.pending = Some(Opening::Relocate { sixteenth: (first / TICKS_PER_SIXTEENTH).min(0x3FFF) as u16 });
    }

    /// Every tick from `from` up to `to`, the span starting `at` frames
    /// into the block.
    fn ticks(&mut self, from: f64, to: f64, at: f64, span: &Span<'_>, emit: &mut impl FnMut(f64, &[u8])) {
        while (self.next as f64) < to {
            let frame = at + span.frames(from, self.next).max(0.0);
            match self.pending.take() {
                Some(Opening::Start) => emit(frame, &[0xFA]),
                Some(Opening::Continue { sixteenth }) => {
                    emit(frame, &song_position(sixteenth));
                    emit(frame, &[0xFB]);
                }
                Some(Opening::Relocate { sixteenth }) => {
                    emit(frame, &[0xFC]);
                    emit(frame, &song_position(sixteenth));
                    emit(frame, &[0xFB]);
                }
                None => {}
            }
            emit(frame, &[0xF8]);
            self.next += TICKS_PER_CLOCK;
        }
    }

    fn stopped(&mut self, b: &ClockBlock, emit: &mut impl FnMut(f64, &[u8])) {
        if std::mem::take(&mut self.running) {
            emit(0.0, &[0xFC]);
            self.pending = None;
        }
        // A playhead moved while stopped is told where it is now, so a
        // follower that is shown it is ready.
        let at = b.position.max(0.0) as i64;
        if self.parked.is_some_and(|was| was != at) {
            emit(0.0, &song_position((at / TICKS_PER_SIXTEENTH).min(0x3FFF) as u16));
        }
        self.parked = Some(at);
        if self.always && b.bpm > 0.0 {
            let period = f64::from(b.sample_rate) * 60.0 / (b.bpm * 24.0);
            while self.free < b.frames as f64 {
                emit(self.free, &[0xF8]);
                self.free += period;
            }
            self.free -= b.frames as f64;
        }
    }
}

/// How a block's song time turns into its frames.
struct Span<'a> {
    tpf: f64,
    map: Option<&'a TempoMap>,
    rate: u32,
}

impl Span<'_> {
    /// Frames from song position `from` (fractions allowed) to `tick`:
    /// the map's exact sum where there is one, the one tempo's division
    /// where there is not.
    fn frames(&self, from: f64, tick: i64) -> f64 {
        match self.map {
            Some(map) => {
                let whole = from.floor();
                // The fraction of the tick the block starts inside, at
                // that tick's own tempo.
                let part = (from - whole) * map.frames_to(whole as i64, whole as i64 + 1, self.rate);
                map.frames_to(whole as i64, tick, self.rate) - part
            }
            None => (tick as f64 - from) / self.tpf,
        }
    }
}

/// `tick` rounded up to the next multiple of `step`.
fn ceil_to(tick: i64, step: i64) -> i64 {
    (tick + step - 1).div_euclid(step) * step
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// 120 bpm: 960 ticks a beat, two beats a second.
    fn tpf(bpm: f64) -> f64 {
        bpm * Transport::PPQ as f64 / (60.0 * f64::from(RATE))
    }

    fn block(playing: bool, position: f64, bpm: f64, frames: usize, looped: Option<(i64, i64)>) -> ClockBlock<'static> {
        ClockBlock { playing, position, ticks_per_frame: tpf(bpm), map: None, frames, loop_region: looped, bpm, sample_rate: RATE }
    }

    /// Run blocks of `frames` from `position`, as the transport would move,
    /// and gather (absolute frame, message).
    fn run(clock: &mut MidiClock, mut position: f64, bpm: f64, frames: usize, blocks: usize, looped: Option<(i64, i64)>) -> Vec<(f64, Vec<u8>)> {
        let mut out = Vec::new();
        for i in 0..blocks {
            let base = (i * frames) as f64;
            clock.block(&block(true, position, bpm, frames, looped), &mut |f, m| out.push((base + f, m.to_vec())));
            position += frames as f64 * tpf(bpm);
            if let Some((s, e)) = looped {
                if position >= e as f64 {
                    position = s as f64 + (position - e as f64);
                }
            }
        }
        out
    }

    fn ticks(out: &[(f64, Vec<u8>)]) -> Vec<f64> {
        out.iter().filter(|(_, m)| m[0] == 0xF8).map(|(f, _)| *f).collect()
    }

    #[test]
    fn playing_from_the_top_starts_on_the_downbeat_with_evenly_spaced_ticks() {
        let mut clock = MidiClock { on: true, ..MidiClock::default() };
        let out = run(&mut clock, 0.0, 120.0, 512, 200, None);
        assert_eq!(out[0], (0.0, vec![0xFA]));
        assert_eq!(out[1], (0.0, vec![0xF8]));
        // 120 bpm, 24 a beat: a tick every 1000 frames at 48 kHz.
        let t = ticks(&out);
        let worst = t.windows(2).map(|w| (w[1] - w[0] - 1000.0).abs()).fold(0.0, f64::max);
        assert!(worst < 1e-6, "tick spacing off by {worst} frames");
        assert_eq!(t.len(), 200 * 512 / 1000 + 1);
    }

    #[test]
    fn playing_from_the_middle_continues_from_the_next_sixteenth() {
        let mut clock = MidiClock { on: true, ..MidiClock::default() };
        // A little after beat 2's second sixteenth.
        let out = run(&mut clock, 960.0 + 250.0, 120.0, 512, 20, None);
        assert_eq!(out[0].1, song_position(6).to_vec());
        assert_eq!(out[1].1, vec![0xFB]);
        // The first tick is on that sixteenth, 230 ticks on.
        assert!((out[2].0 - 230.0 / tpf(120.0)).abs() < 1e-6);
    }

    #[test]
    fn a_loop_wrap_inside_a_block_keeps_the_ticks_on_the_beat() {
        let mut clock = MidiClock { on: true, ..MidiClock::default() };
        // One bar looped, blocks that do not divide it.
        let out = run(&mut clock, 0.0, 120.0, 441, 1000, Some((0, 3840)));
        let t = ticks(&out);
        let worst = t.windows(2).map(|w| (w[1] - w[0] - 1000.0).abs()).fold(0.0, f64::max);
        assert!(worst < 1e-6, "tick spacing across the wrap off by {worst} frames");
        // Start, then Stop, the position and Continue at each wrap: a bar
        // at 120 is 96,000 frames, so 1,000 blocks of 441 go round four times.
        let wraps = out.iter().filter(|(_, m)| m[0] == 0xFC).count();
        assert_eq!(wraps, 4);
        assert_eq!(out.iter().filter(|(_, m)| m[0] != 0xF8).count(), 1 + 3 * wraps);
    }

    /// A follower as the MIDI spec has one: Start puts it at 0, a song
    /// position (taken while stopped) at that sixteenth, Continue runs it,
    /// and each tick moves it on a 24th of a beat. Answers, for each tick,
    /// where the follower stood and the frame the tick came on.
    fn follow(out: &[(f64, Vec<u8>)]) -> Vec<(i64, f64)> {
        let (mut at, mut running, mut heard) = (0i64, false, Vec::new());
        for (frame, m) in out {
            match m[0] {
                0xFA => (at, running) = (0, true),
                0xFB => running = true,
                0xFC => running = false,
                0xF2 if !running => at = (i64::from(m[1]) | (i64::from(m[2]) << 7)) * TICKS_PER_SIXTEENTH,
                0xF8 if running => {
                    heard.push((at, *frame));
                    at += TICKS_PER_CLOCK;
                }
                _ => {}
            }
        }
        heard
    }

    /// A three-bar loop from bar 2 against a follower: at every tick, three
    /// times round, the follower is where the song is.
    #[test]
    fn a_follower_stays_on_the_song_across_a_loop_wrap() {
        let mut clock = MidiClock { on: true, ..MidiClock::default() };
        let (start, end) = (3840, 15360);
        // Three bars are 288,000 frames: 2,200 blocks of 441 go round three
        // times.
        let out = run(&mut clock, start as f64, 120.0, 441, 2200, Some((start, end)));
        assert_eq!(out.iter().filter(|(_, m)| m[0] == 0xFC).count(), 3);
        let heard = follow(&out);
        assert!(heard.len() > 900);
        for (at, frame) in heard {
            let raw = start as f64 + frame * tpf(120.0);
            let song = if raw >= end as f64 { start as f64 + (raw - start as f64) % (end - start) as f64 } else { raw };
            assert!((at as f64 - song).abs() < 1e-6, "the follower at {at}, the song at {song:.3}");
        }
    }

    /// A jump while playing, to a place between sixteenths: the follower
    /// lands on the next sixteenth with the song, not on the clock's count.
    #[test]
    fn a_follower_stays_on_the_song_across_a_jump() {
        let mut clock = MidiClock { on: true, ..MidiClock::default() };
        let mut out = run(&mut clock, 0.0, 120.0, 512, 50, None);
        let from = 50.0 * 512.0;
        for i in 0..50 {
            let p = 7700.0 + (i * 512) as f64 * tpf(120.0);
            clock.block(&block(true, p, 120.0, 512, None), &mut |f, m| out.push((from + (i * 512) as f64 + f, m.to_vec())));
        }
        let heard = follow(&out);
        for (at, frame) in heard {
            let song = if frame < from { frame * tpf(120.0) } else { 7700.0 + (frame - from) * tpf(120.0) };
            assert!((at as f64 - song).abs() < 1e-6, "the follower at {at}, the song at {song:.3}");
        }
        let relocate: Vec<_> = out.iter().filter(|(_, m)| m[0] != 0xF8).map(|(_, m)| m.clone()).collect();
        assert_eq!(relocate[1..], [vec![0xFC], song_position(33).to_vec(), vec![0xFB]]);
    }

    #[test]
    fn a_tempo_change_moves_the_spacing_with_it() {
        let mut clock = MidiClock { on: true, ..MidiClock::default() };
        let mut out = run(&mut clock, 0.0, 120.0, 500, 20, None);
        let position = 20.0 * 500.0 * tpf(120.0);
        let mut later = Vec::new();
        for i in 0..20 {
            let base = 10_000.0 + (i * 500) as f64;
            let p = position + (i * 500) as f64 * tpf(90.0);
            clock.block(&block(true, p, 90.0, 500, None), &mut |f, m| later.push((base + f, m.to_vec())));
        }
        out.extend(later);
        let t = ticks(&out);
        let spacing: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
        // 90 bpm: a tick every 1333.3 frames.
        assert!((spacing.last().unwrap() - 1333.333).abs() < 0.01);
        assert!(spacing.iter().all(|&s| s > 999.99 && s < 1333.34), "a tick out of place at the change");
    }

    #[test]
    fn stop_and_a_move_while_stopped_are_told() {
        let mut clock = MidiClock { on: true, ..MidiClock::default() };
        run(&mut clock, 0.0, 120.0, 512, 3, None);
        let mut out = Vec::new();
        clock.block(&block(false, 1500.0, 120.0, 512, None), &mut |f, m| out.push((f, m.to_vec())));
        clock.block(&block(false, 1500.0, 120.0, 512, None), &mut |f, m| out.push((f, m.to_vec())));
        clock.block(&block(false, 3840.0, 120.0, 512, None), &mut |f, m| out.push((f, m.to_vec())));
        assert_eq!(out, vec![(0.0, vec![0xFC]), (0.0, song_position(16).to_vec())]);
    }

    #[test]
    fn the_free_clock_runs_at_the_tempo_while_stopped() {
        let mut clock = MidiClock { on: true, always: true, ..MidiClock::default() };
        let mut out = Vec::new();
        for i in 0..100 {
            let base = (i * 256) as f64;
            clock.block(&block(false, 0.0, 120.0, 256, None), &mut |f, m| out.push((base + f, m.to_vec())));
        }
        let t = ticks(&out);
        assert_eq!(t.len(), 26);
        assert!(t.windows(2).all(|w| (w[1] - w[0] - 1000.0).abs() < 1e-6));
    }

    #[test]
    fn turning_the_clock_off_while_running_stops_the_follower() {
        let mut clock = MidiClock { on: true, ..MidiClock::default() };
        run(&mut clock, 0.0, 120.0, 512, 2, None);
        clock.on = false;
        let mut out = Vec::new();
        clock.block(&block(true, 2000.0, 120.0, 512, None), &mut |f, m| out.push((f, m.to_vec())));
        assert_eq!(out, vec![(0.0, vec![0xFC])]);
    }
}
