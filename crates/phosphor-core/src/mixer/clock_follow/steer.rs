//! Keeping the rolling song on the master's beat, and the player's own
//! play and stop while the master runs.

use super::{loop_of, ticks_per_frame, Follow, FollowBlock};
use crate::mixer::audio_clips::fold;
use crate::tempo_map::TempoMap;
use crate::transport::Transport;

/// The correction steps, as a share of the tempo, and how far out (in
/// milliseconds) the song must be to take each: each closes what it is
/// taken for in about a quarter of a second, so the song comes into step
/// roughly as fast from any distance. A step gives way to the one below
/// once the song is within half its reach, and the smallest to none within
/// [`SETTLED_MS`]. Every reach is widened with the clock's jitter (see
/// [`JITTER_REF_US`]): the master's place wobbles with it, and a step
/// taken for a wobble is a tempo change for nothing.
const STEPS: [f64; 5] = [0.0, 0.002, 0.005, 0.015, 0.04];
const REACH_MS: [f64; 5] = [0.0, 0.75, 1.5, 4.0, 10.0];
const SETTLED_MS: f64 = 0.15;

/// The jitter, as a spread in microseconds, at which the reaches stand as
/// written: a clock more jittery than this has them widened in proportion.
const JITTER_REF_US: f64 = 800.0;

/// Further out than a beat, and the song is put where the master is at
/// once: after a long dropout the master went on at another tempo.
const JUMP_TICKS: f64 = Transport::PPQ as f64;

/// The master's tempo moves the song's only when it has moved this far, in
/// hundredths of a BPM, widened with the jitter as the reaches are: a
/// reading's last digit wobbling is not a change.
const SLACK: u32 = 2;

/// How much a clock's jitter widens the reaches and the slack: not at all
/// up to [`JITTER_REF_US`], in proportion past it.
fn widen(jitter: Option<f64>) -> f64 {
    jitter.map_or(1.0, |j| (j / JITTER_REF_US).max(1.0))
}

/// The slack for a clock of `jitter`: see [`SLACK`].
pub(super) fn slack(jitter: Option<f64>) -> u32 {
    (f64::from(SLACK) * widen(jitter)).round() as u32
}

impl Follow {
    /// The player's play and stop. The song rolls only when the master
    /// says so or a join comes in: a play the front end let through is
    /// taken back at once — before a frame of this block is made — and
    /// becomes a join on the next bar line; a stop leaves the song sitting
    /// out while the count goes on.
    pub(super) fn players_keys(&mut self, transport: &Transport, master: Option<f64>, b: &FollowBlock) {
        // A roll waiting on its frame partway through this callback is not
        // a stop.
        if self.rolling && !transport.is_playing() && self.lead == 0 {
            self.rolling = false;
        }
        if !self.rolling && transport.is_playing() {
            transport.pause();
            if let Some(m) = master.filter(|_| self.join_at.is_none()) {
                self.join_at = Some(self.join_target(m, transport, b.bars));
            }
        }
        let Some(m) = master else {
            self.join_at = None;
            return;
        };
        let Some(at) = self.join_at else { return };
        if m + b.frames as f64 * ticks_per_frame(transport.tempo_centi(), b.rate) >= at {
            // The bar line falls inside this block: the song comes in a
            // moment before it, on the master's beat.
            transport.set_position(self.playhead_for(m, transport));
            transport.play();
            self.song = m;
            self.rolling = true;
            self.join_at = None;
            self.step = 0;
        }
    }

    /// Where a join comes in, in the master's count. Once the song has
    /// rolled with the master, or been told where it is, on the song's next
    /// bar line where it would have been. Against a master that never said
    /// where it is — a clock and nothing else, or one joined halfway — the
    /// song comes in at its own playhead, on the master's next bar line as
    /// its ticks count them.
    fn join_target(&mut self, m: f64, transport: &Transport, bars: &TempoMap) -> f64 {
        if self.anchored {
            return m + self.to_bar_line(m, transport, bars);
        }
        let here = transport.position_ticks();
        let bar = bars.signature_at(here).bar_ticks() as f64;
        let at = (m / bar).ceil() * bar;
        self.offset = here as f64 - at;
        self.anchored = true;
        at
    }

    /// Where the song's playhead is for the master's place `m`: the
    /// place moved by the last roll's offset, round the loop when it is on.
    pub(super) fn playhead_for(&self, m: f64, transport: &Transport) -> i64 {
        fold((m + self.offset).round().max(0.0) as i64, loop_of(transport))
    }

    /// How far the song has to go from the master's place `m` to its next
    /// bar line — or to the loop's end, which is one too.
    fn to_bar_line(&self, m: f64, transport: &Transport, bars: &TempoMap) -> f64 {
        let here = self.playhead_for(m, transport);
        let line = match loop_of(transport) {
            Some((_, end)) if here < end => bars.bar_at_or_after(here).min(end),
            _ => bars.bar_at_or_after(here),
        };
        (line - here) as f64
    }

    /// Keep the rolling song on the master's beat, the master at `m` as
    /// this block is heard.
    pub(super) fn steer(&mut self, transport: &Transport, m: f64, rate: u32) {
        let Some(base) = self.base else { return };
        let error = m - self.song;
        if error.abs() > JUMP_TICKS {
            let exact = transport.position_exact(rate);
            let to = (exact + error).round();
            transport.set_position(to as i64);
            self.song += to - exact;
            self.step = 0;
        }
        let wide = widen(self.follower.clock.jitter());
        let reach = |i: usize| REACH_MS[i] * wide;
        let ms = (m - self.song) / ticks_per_frame(base, 1000);
        let size = usize::from(self.step.unsigned_abs());
        let sign = if ms < 0.0 { -1 } else { 1 };
        let out = (0..REACH_MS.len()).rev().find(|&i| ms.abs() > reach(i)).unwrap_or(0);
        if out > size || (size > 0 && sign != self.step.signum()) {
            // Further out than this step reaches, or the other way now.
            self.step = sign * out as i8;
        } else if size > 1 && ms.abs() < reach(size) / 2.0 {
            self.step -= self.step.signum();
        } else if size == 1 && ms.abs() < SETTLED_MS * wide {
            // In step. The smallest step was needed because the master's
            // tempo sits between two hundredths: the song's moves a
            // hundredth its way, so the next is needed later.
            let est = self.follower.clock.centibpm().unwrap_or(base);
            let nudged = base.saturating_add_signed(i32::from(self.step.signum()));
            if nudged.abs_diff(est) <= slack(self.follower.clock.jitter()) {
                self.base = Some(nudged);
            }
            self.step = 0;
        }
        let base = self.base.unwrap_or(base);
        let share = STEPS[usize::from(self.step.unsigned_abs())] * f64::from(self.step.signum());
        let tempo = (f64::from(base) * (1.0 + share)).round() as u32;
        if tempo != transport.tempo_centi() {
            transport.set_tempo_centi(tempo);
        }
    }
}
