//! Swing as tick arithmetic: where a grid line is pushed, and how every
//! position between the lines follows it.
//!
//! A swing is a *warp* of time. The second line of each pair is pushed
//! late — the MPC's swing — and a tick between two lines moves in
//! proportion, the way a rubber ruler stretches. The warp always rises (a
//! pushed line never reaches the next), so it never puts one note before
//! another that came first: a note can never end after the next strike of
//! its own key starts, and the starts and ends of every note are warped
//! alike.
//!
//! Integer arithmetic throughout: the step sequencer's live player, its
//! bounce and a clip's playback all run these expressions, so "the render
//! swings as it plays" needs no tolerance.

/// Lowest swing: straight.
pub const MIN_SWING: u8 = 50;

/// Highest swing. At 75 the pair is 3:1 — a triplet feel; past it the
/// second note reaches the next line and reads as another rhythm.
pub const MAX_SWING: u8 = 75;

/// The MPC's swing settings, which the capitals step between.
pub const DETENTS: [u8; 7] = [50, 54, 58, 62, 66, 71, 75];

/// How far an MPC swing pushes the second line of each pair late, in
/// ticks: the percentage is where it falls inside the pair, so 50 is
/// straight and 75 puts it three quarters of the way through.
#[must_use]
pub fn swing_ticks(swing: u8, step_ticks: i64) -> i64 {
    let swing = i64::from(swing.clamp(MIN_SWING, MAX_SWING));
    (swing - i64::from(MIN_SWING)) * 2 * step_ticks / 100
}

/// A swing on a grid `step` ticks apart, counted from the clip's first
/// tick: every odd line `push` ticks late.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Warp {
    step: i64,
    push: i64,
}

impl Warp {
    #[must_use]
    pub fn swing(swing: u8, step: i64) -> Self {
        let step = step.max(1);
        Self { step, push: swing_ticks(swing, step) }
    }

    /// Where line `k` lands.
    fn line(&self, k: i64) -> i64 {
        k * self.step + if k.rem_euclid(2) == 1 { self.push } else { 0 }
    }

    /// Where `tick` plays. Between two lines a tick keeps its place in
    /// proportion.
    #[must_use]
    pub fn apply(&self, tick: i64) -> i64 {
        let k = tick.div_euclid(self.step);
        let (from, to) = (self.line(k), self.line(k + 1));
        from + scale(to - from, tick - k * self.step, self.step)
    }

    /// The tick that plays at `at`: [`Self::apply`] the other way. A line
    /// comes back exactly, a tick between lines to within one.
    #[must_use]
    pub fn invert(&self, at: i64) -> i64 {
        // A push is at most half a step, so the span holding `at` starts
        // at the plain division or the line before it.
        let mut k = at.div_euclid(self.step) + 1;
        while self.line(k) > at {
            k -= 1;
        }
        let (from, to) = (self.line(k), self.line(k + 1));
        k * self.step + scale(self.step, at - from, to - from)
    }

    /// The swung line nearest `tick` — where a quantize with swing puts a
    /// note played there. Nearest by where the lines play, so a note
    /// played just after a pushed line goes to it.
    #[must_use]
    pub fn nearest_line(&self, tick: i64) -> i64 {
        let k = (self.invert(tick) as f64 / self.step as f64).round() as i64;
        self.line(k)
    }

    /// Line `k` of a bar `len` ticks long: the bar's end — the next
    /// downbeat — never moves, and no line passes it.
    fn line_in(&self, k: i64, len: i64) -> i64 {
        if k * self.step >= len { len } else { self.line(k).min(len) }
    }

    /// [`Self::apply`] inside one bar `len` ticks long, `tick` from its
    /// start: the pairs count from the downbeat, so a bar of an odd number
    /// of steps (7/8 under an eighth swing) leaves the next bar's pairs as
    /// they were.
    #[must_use]
    pub fn apply_in(&self, tick: i64, len: i64) -> i64 {
        if !(0..len).contains(&tick) {
            return tick;
        }
        let k = tick.div_euclid(self.step);
        let (from, to) = (self.line_in(k, len), self.line_in(k + 1, len));
        let (start, end) = (k * self.step, ((k + 1) * self.step).min(len));
        from + scale(to - from, tick - start, end - start)
    }

    /// [`Self::apply_in`] the other way.
    #[must_use]
    pub fn invert_in(&self, at: i64, len: i64) -> i64 {
        if !(0..len).contains(&at) {
            return at;
        }
        let mut k = (at.div_euclid(self.step) + 1).min((len - 1).div_euclid(self.step));
        while k > 0 && self.line_in(k, len) > at {
            k -= 1;
        }
        let (from, to) = (self.line_in(k, len), self.line_in(k + 1, len));
        let (start, end) = (k * self.step, ((k + 1) * self.step).min(len));
        start + scale(end - start, at - from, (to - from).max(1))
    }
}

/// `a * b / c` to the nearest tick: rounded both ways, so a tick sent
/// through a warp and back lands within one of where it started.
fn scale(a: i64, b: i64, c: i64) -> i64 {
    let c = i128::from(c.max(1));
    (i128::from(a) * i128::from(b) * 2 + c).div_euclid(2 * c) as i64
}

/// A clip's groove: an MPC swing on a grid, and the whole clip pushed
/// ahead of the beat or laid back behind it. Played, never written: the
/// notes stay where they were drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Groove {
    /// 50 (straight) to 75.
    pub swing: u8,
    /// The grid the swing moves the second line of each pair of: a 1/16
    /// or a 1/8, in ticks.
    pub step: i64,
    /// Milliseconds the clip plays late (or, below zero, early) — kept in
    /// time, not in ticks, so +8 ms is 8 ms at any tempo.
    pub push_ms: i16,
}

impl Groove {
    /// Straight and on the beat, on a grid of `step`.
    #[must_use]
    pub const fn straight(step: i64) -> Self {
        Self { swing: MIN_SWING, step, push_ms: 0 }
    }

    /// Whether it moves nothing.
    #[must_use]
    pub fn is_off(&self) -> bool {
        self.swing <= MIN_SWING && self.push_ms == 0
    }

    fn warp(&self) -> Warp {
        Warp::swing(self.swing, self.step)
    }

    /// The push in ticks at song tick `tick`, at the tempo there.
    fn push_ticks(&self, tick: i64, map: &TempoMap) -> i64 {
        let ticks_per_ms = map.bpm_at(tick) * crate::transport::Transport::PPQ as f64 / 60_000.0;
        (f64::from(self.push_ms) * ticks_per_ms).round() as i64
    }

    /// Where song tick `tick` plays: swung inside its bar, the pairs
    /// counted from the bar's downbeat, then pushed.
    #[must_use]
    pub fn play(&self, tick: i64, map: &TempoMap) -> i64 {
        let bar = map.bar_at(tick);
        let start = map.bar_start(bar);
        let len = map.bar_start(bar + 1) - start;
        start + self.warp().apply_in(tick - start, len) + self.push_ticks(tick, map)
    }

    /// The song tick that plays at `at`: what a note recorded against the
    /// groove is kept as.
    #[must_use]
    pub fn unplay(&self, at: i64, map: &TempoMap) -> i64 {
        let unpushed = at - self.push_ticks(at, map);
        let bar = map.bar_at(unpushed);
        let start = map.bar_start(bar);
        let len = map.bar_start(bar + 1) - start;
        start + self.warp().invert_in(unpushed - start, len)
    }
}

use crate::tempo_map::TempoMap;

#[cfg(test)]
mod tests {
    use super::*;

    const SIXTEENTH: i64 = 240;

    #[test]
    fn straight_swing_moves_nothing() {
        let w = Warp::swing(50, SIXTEENTH);
        for t in [0, 1, 239, 240, 241, 480, 3839] {
            assert_eq!(w.apply(t), t);
        }
    }

    #[test]
    fn full_swing_is_a_triplet_feel_and_the_downbeats_stay() {
        let w = Warp::swing(75, SIXTEENTH);
        assert_eq!(w.apply(0), 0);
        assert_eq!(w.apply(240), 360, "the e of one lands a triplet late");
        assert_eq!(w.apply(480), 480, "the and stays where it is");
        assert_eq!(w.apply(720), 840);
        assert_eq!(swing_ticks(75, SIXTEENTH), 120);
    }

    #[test]
    fn swing_is_exact_integer_ticks_as_the_sequencer_has_it() {
        assert_eq!(swing_ticks(62, SIXTEENTH), 57);
        assert_eq!(Warp::swing(62, SIXTEENTH).apply(240), 240 + 57);
    }

    #[test]
    fn a_note_just_after_a_pushed_line_quantizes_onto_it() {
        let w = Warp::swing(75, SIXTEENTH);
        assert_eq!(w.nearest_line(370), 360);
        assert_eq!(w.nearest_line(250), 360, "late of the plain line, the swung line is nearer by feel");
        assert_eq!(w.nearest_line(430), 480);
        assert_eq!(w.nearest_line(-10), 0);
    }

    #[test]
    fn a_played_tick_comes_back_where_it_was_played() {
        let maps = [TempoMap::default(), odd_bar()];
        for map in &maps {
            for swing in [54, 62, 71, 75] {
                for step in [240, 480] {
                    let g = Groove { swing, step, push_ms: 5 };
                    for t in (0..6 * BAR).step_by(7) {
                        let back = g.play(g.unplay(t, map), map);
                        assert!((back - t).abs() <= 1, "{swing}% on {step}: {t} came back as {back}");
                    }
                    let straight = Groove { push_ms: 0, ..g };
                    for t in [0, step, 2 * step, 3 * step, 5 * BAR] {
                        assert_eq!(straight.unplay(straight.play(t, map), map), t, "a grid line is exact");
                    }
                }
            }
        }
    }

    #[test]
    fn a_groove_with_no_swing_and_no_push_is_off() {
        assert!(Groove::straight(240).is_off());
        assert!(!Groove { push_ms: -4, ..Groove::straight(240) }.is_off());
    }

    const BAR: i64 = 3840;

    /// Four bars of 4/4, a bar of 7/8 (seven eighths), then 4/4 again.
    fn odd_bar() -> TempoMap {
        use crate::tempo_map::{MeterPoint, Signature, TempoPoint};
        TempoMap::new(
            vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }],
            vec![
                MeterPoint { tick: 0, sig: Signature::COMMON },
                MeterPoint { tick: 4 * BAR, sig: Signature::new(7, 8).unwrap() },
                MeterPoint { tick: 4 * BAR + 7 * 480, sig: Signature::COMMON },
            ],
        )
    }

    #[test]
    fn the_pairs_start_again_at_every_bar_so_an_odd_bar_flips_nothing_after_it() {
        let map = odd_bar();
        let g = Groove { swing: 66, ..Groove::straight(480) };
        let bar6 = 4 * BAR + 7 * 480;
        // Bar 6's downbeat and its "and"s on the beat stay put; its
        // off-eighths are pushed, as in every 4/4 bar before the 7/8.
        for beat in 0..4 {
            let on = bar6 + beat * 960;
            assert_eq!(g.play(on, &map), on, "bar 6 beat {} moved", beat + 1);
            assert_eq!(g.play(on + 480, &map) - (on + 480), g.play(480, &map) - 480, "bar 6's pairs are not bar 1's");
        }
        // Inside the 7/8 the seventh eighth is a pair's first: it stays.
        assert_eq!(g.play(4 * BAR + 6 * 480, &map), 4 * BAR + 6 * 480);
    }

    #[test]
    fn the_push_is_milliseconds_at_any_tempo() {
        use crate::tempo_map::{MeterPoint, Signature, TempoPoint};
        let g = Groove { push_ms: 30, ..Groove::straight(240) };
        let at = |centibpm: u32| {
            let map = TempoMap::new(vec![TempoPoint { tick: 0, centibpm, ramp: false }], vec![MeterPoint { tick: 0, sig: Signature::COMMON }]);
            g.play(960, &map) - 960
        };
        // 30 ms is 57.6 ticks at 120 bpm and 28.8 at 60.
        assert_eq!(at(12_000), 58);
        assert_eq!(at(6_000), 29);
        assert_eq!(Groove { push_ms: -30, ..g }.play(0, &TempoMap::default()), -58, "an early push plays before the clip's start");
    }

    #[test]
    fn the_warp_always_rises_so_no_note_passes_another() {
        for swing in MIN_SWING..=MAX_SWING {
            for step in [160, 240, 480] {
                let w = Warp::swing(swing, step);
                let mut last = i64::MIN;
                for t in -2000..4000 {
                    let at = w.apply(t);
                    assert!(at >= last, "{swing}% fell at {t}: {at} after {last}");
                    last = at;
                }
            }
        }
    }
}
