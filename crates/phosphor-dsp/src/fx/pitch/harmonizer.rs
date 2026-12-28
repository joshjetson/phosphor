//! The harmonizer: the studio harmonizer, its splices matched as the
//! de-glitched designs after the 1975 original's were. A delay line read at a different rate
//! from the one it is written at — two heads half a window apart, each
//! swept through the window and faded out as it wraps — a musical delay
//! after it, feedback round both, and a detuned pair either side.
//!
//! ```text
//! in ─(+)─ ring ─ two heads swept at r (and r·2^∓c/1200 left/right) ─ delay ─┬─ out
//!      └──────────────────────────── × feedback ────────────────────────────┘
//! ```
//!
//! # Why a swept line and not grains
//!
//! The first harmonizers read a RAM delay at a second clock, and that is
//! what this is: a head's delay shrinks (or grows) by `r − 1` a sample, so
//! it reads at exactly `r`, and it jumps back across the window — under a
//! raised cosine, against the other head at its quietest — only when it
//! reaches the end. So splices come round as often as the shift needs,
//! `|r − 1|` windows a second: a few a second a semitone away, none at all
//! at no shift. Blind grains at a fixed rate measured otherwise: their
//! steady crossfade pulled each new grain's phase back onto the old one's,
//! and a voice detuned 20 cents came out at the input's own pitch.
//!
//! # Where a head lands
//!
//! A head that jumps back exactly a window, whatever the waveform is doing
//! there, puts a held note on a grid: each jump steps the note's phase by
//! the same amount, so what comes out is lines `2·|r − 1| / window` apart
//! around the note, and the strongest is rarely the note itself. Measured,
//! a 220 Hz tone a fourth up came out at 287.2 Hz rather than 293.7, an
//! octave down at 120 Hz rather than 110, and a decibel or two quiet where
//! the two heads crossed out of phase. So a head that wraps lands where
//! the waveform already matches the head sounding at full weight — the
//! 1981 glitch minimiser's idea, through tape's own `search` — up to a
//! period of 29.4 Hz further back than the window's end, never nearer, so
//! nothing is read before it is written and the declared latency holds.
//! Both heads then read the same waveform in step, the note sits on its
//! pitch, and the crossfade sums to its level. Of the places that match,
//! the nearest its own place is taken, so a held note lands within a
//! period of it — measured, its wet 2 to 7 ms behind the declared latency
//! where tape's sits 5 ms ahead to 1 behind; landing nearer would cost
//! latency. A strike — a hit, a pluck — is joined unsearched a sample
//! past its place, so a drum lands on time. A search costs what one of
//! tape's joins costs, in scratch sized when the engine is built, set
//! going a few milliseconds before the wrap and done a share a sample (see
//! `search`), and comes round only as often as a head wraps: a few times
//! a second a few semitones away.
//!
//! # The loop
//!
//! Fed back, each pass through the loop is shifted again, so a note falls
//! (or climbs) a step every trip round: the endlessly dropping snare. The
//! loop's gain is the feedback alone — the heads' weights sum to one and
//! the delay's read is the house's stable Lagrange tap — linear inside the
//! loop, as the house rule for crossfades in feedback loops asks, and
//! capped below one, so it always dies away. What comes back is bent
//! gently under half of full scale (see [`returned`]), as an analogue
//! return path saturates: at no shift the loop is a comb, and without it a
//! held note at 95% would build to twenty times its level. The delay is the effect, so
//! it is never compensated; the declared latency is the heads' alone. The
//! line's shortest read is one sample, which the declared latency counts.

use crate::clock_kernel::{Kernel, KERNEL, REACH};
use crate::delay_line::Line;
use crate::oversample::Decimator;

use super::ring::Ring;
use super::search::Search;

/// Session samples the delay line holds back at its shortest read.
pub(super) const LINE_MIN: usize = 1;

/// The readers, in order: the centre, the lower (left) and the upper
/// (right) of the detuned pair.
const CENTRE: usize = 0;
const LOWER: usize = 1;
const UPPER: usize = 2;

/// The most the loop gives back, half of full scale (−6 dBFS).
const RETURN_CEILING: f64 = 0.5;

/// What the loop gives back of `x`, the feedback already applied: `x`
/// itself while it is quiet, bending smoothly towards the ceiling as it
/// grows. At no shift the loop is a plain comb whose peaks would build to
/// twenty times the input at 95%; bent like this, a full-scale input comes
/// out at most half as loud again, and every echo still dies away.
#[inline]
fn returned(x: f64) -> f64 {
    RETURN_CEILING * (x / RETURN_CEILING).tanh()
}

/// One reader: where head A sits in the window, 0 to 1 (head B half a
/// window on); how much further back than its place in the window each
/// head reads, from where its last jump landed; and how far it has faded
/// over to a direct read at the heads' home while it goes back there.
#[derive(Debug, Clone, Copy)]
struct Reader {
    phase: f64,
    later: [f64; 2],
    homing: f64,
}

/// At home, head A reads exactly the latency behind and head B is silent.
const HOME: Reader = Reader { phase: 0.5, later: [0.0; 2], homing: 0.0 };

/// Head A and head B, by their place in [`Reader::later`].
const HEAD_A: usize = 0;
const HEAD_B: usize = 1;

/// The harmonizer engine.
pub(super) struct Harmonizer {
    /// The input with the feedback added, at the inner rate.
    looped: Ring,
    /// Inner samples the window spans, and the shortest delay in it.
    window: f64,
    floor: f64,
    readers: [Reader; 3],
    /// How far the detuned pair is in, 0 to 1.
    pair: f64,
    /// How far a fade — a reader going home, the pair in or out — moves
    /// an inner sample.
    fade_step: f64,
    lines: [Line; 2],
    /// The last frame out of the delay, which the next frame feeds back.
    last: [f64; 2],
    down: [Decimator; 2],
    kernel: &'static Kernel,
    /// Where each reader's wrapping heads land: within `2 × reach` inner
    /// samples further back than the window's end, the match judged over
    /// the `compare` inner samples both heads have just read, the search
    /// set going `lead` inner samples before the wrap.
    landings: [Landing; 3],
    reach: f64,
    compare: usize,
    lead: usize,
    /// Inner samples of history the loop's ring holds and a start copies.
    history: usize,
}

impl Harmonizer {
    /// An engine whose heads sweep `window` inner samples, at home reading
    /// `behind` inner samples late, its delay up to `longest` session
    /// samples, its fades `fade` inner samples long, its heads landing
    /// within `2 × reach` inner samples past the window, found by a
    /// search reading every `step`-th inner sample, set going `lead`
    /// inner samples ahead. Allocates.
    pub(super) fn new(window: usize, behind: usize, longest: usize, fade: usize, (reach, step, lead): (usize, usize, usize)) -> Self {
        // The span a search compares over: a period of the lowest note it
        // can find a match for.
        let compare = 2 * reach;
        // The oldest a search or a landed head reads: the window's far
        // end, the whole span past it, the stretch compared, the kernel's
        // reach either side, and how much further back the heads have
        // gone by the time a search set going early is done.
        let history = behind + window / 2 + 2 * reach + compare + 2 * REACH + 64 + 2 * lead;
        Self {
            looped: Ring::new(history),
            window: window as f64,
            floor: behind as f64 - window as f64 / 2.0,
            readers: [HOME; 3],
            pair: 0.0,
            fade_step: 1.0 / fade.max(1) as f64,
            lines: [Line::new(longest + 4), Line::new(longest + 4)],
            last: [0.0; 2],
            down: [Decimator::new(); 2],
            kernel: &KERNEL,
            landings: std::array::from_fn(|_| Landing { search: Search::decimated(reach, compare, window / 2 + 2 * reach + 4, step), pending: None }),
            reach: reach as f64,
            compare,
            lead,
            history,
        }
    }

    /// Start from the input's own recent history, the heads at home and
    /// nothing in the loop: the first instant reads what the input was, not
    /// silence. Call before the next frame goes into `input`.
    pub(super) fn start(&mut self, input: &Ring) {
        self.looped.take_recent(input, self.history);
        self.readers = [HOME; 3];
        self.landings.iter_mut().for_each(Landing::cancel);
        self.pair = 0.0;
        self.lines.iter_mut().for_each(Line::clear);
        self.last = [0.0; 2];
        self.down = [Decimator::new(); 2];
    }

    /// One frame: `input` in, the wet out — shifted at `rate`, the pair
    /// spread by `spread` (one: no pair), `feedback` of the last frame
    /// added in, delayed `delay` session samples more.
    #[inline]
    pub(super) fn next(&mut self, input: [f64; 2], rate: f64, spread: f64, feedback: f64, delay: f64) -> [f64; 2] {
        if feedback == 0.0 {
            self.looped.push(input[0], input[1]);
        } else {
            let [left, right] = self.last.map(|last| returned(feedback * last));
            self.looped.push(input[0] + left, input[1] + right);
        }
        let first = self.looped.written() - 2;
        let mut inner = [[0.0; 2]; 2];
        for (phase, out) in inner.iter_mut().enumerate() {
            *out = self.read((first + phase as u64) as f64, rate, spread);
        }
        let shifted = [0, 1].map(|c| self.down[c].downsample(inner[0][c], inner[1][c]));
        for ((line, &value), last) in self.lines.iter_mut().zip(&shifted).zip(&mut self.last) {
            line.write(value);
            // Written, then read: a read of `1 + n` back is the frame `n`
            // before this one, and the line's shortest read is two.
            *last = line.tap_cubic((LINE_MIN + 1) as f64 + delay);
        }
        self.last
    }

    /// One inner sample at inner time `t`: the centre, and the pair either
    /// side faded in by how far it is in.
    #[inline]
    fn read(&mut self, t: f64, rate: f64, spread: f64) -> [f64; 2] {
        let centre = self.voice(CENTRE, t, rate);
        let wanted = if spread == 1.0 { 0.0 } else { 1.0 };
        self.pair = if self.pair < wanted { (self.pair + self.fade_step).min(1.0) } else { (self.pair - self.fade_step).max(0.0) };
        if self.pair == 0.0 {
            // Out: the pair rides with the centre, so it comes back in
            // reading exactly what the centre reads.
            self.readers[LOWER] = self.readers[CENTRE];
            self.readers[UPPER] = self.readers[CENTRE];
            self.landings[LOWER].cancel();
            self.landings[UPPER].cancel();
            return centre;
        }
        let lower = self.voice(LOWER, t, rate / spread)[0];
        let upper = self.voice(UPPER, t, rate * spread)[1];
        let half = 0.5 * self.pair;
        [half.mul_add(lower - centre[0], centre[0]), half.mul_add(upper - centre[1], centre[1])]
    }

    /// One reader's two heads at inner time `t`, swept on at `ratio`; at a
    /// ratio of exactly one, faded over to a read at home and sent there.
    #[inline]
    fn voice(&mut self, which: usize, t: f64, ratio: f64) -> [f64; 2] {
        let (window, floor, kernel, step) = (self.window, self.floor, self.kernel, self.fade_step);
        let reader = &mut self.readers[which];
        let a = reader.phase;
        let b = opposite(a);
        let weight = (std::f64::consts::PI * a).sin().powi(2);
        let place = |phase: f64, later: f64| t - floor - window * phase - later;
        let at = |phase: f64, later: f64| self.looped.read(place(phase, later), kernel);
        let (head_a, head_b) = (at(a, reader.later[HEAD_A]), at(b, reader.later[HEAD_B]));
        let mut out = [0, 1].map(|c| weight.mul_add(head_a[c] - head_b[c], head_b[c]));
        // Away from home at no shift: fade to the read at home, then go
        // there, where head A reads exactly that.
        let homing = ratio == 1.0 && a != 0.5;
        if homing || reader.homing > 0.0 {
            reader.homing = if homing { (reader.homing + step).min(1.0) } else { (reader.homing - step).max(0.0) };
            let home = at(0.5, 0.0);
            out = [0, 1].map(|c| reader.homing.mul_add(home[c] - out[c], out[c]));
            if reader.homing >= 1.0 {
                *reader = HOME;
                self.landings[which].cancel();
            }
        }
        // The next wrap, a few milliseconds off: its landing searched for
        // from now, a share a sample. The phase moves `(1 − ratio) /
        // window` a sample; a head going down wraps from 0 to 1, going up
        // from 1 to 0, and its new sweep, run back to now, sits a whole
        // window from where it is.
        let speed = (1.0 - ratio) / window;
        let landing = &mut self.landings[which];
        if speed != 0.0 && !landing.search.busy() {
            let until = |phase: f64| if speed < 0.0 { phase / -speed } else { (1.0 - phase) / speed };
            let (head, phase) = if until(reader.phase) <= until(opposite(reader.phase)) { (HEAD_A, reader.phase) } else { (HEAD_B, opposite(reader.phase)) };
            let samples = until(phase);
            if samples <= self.lead as f64 {
                let anew = phase - speed.signum();
                let sounding = place(opposite(phase), reader.later[1 - head]);
                landing.prepare((head, speed < 0.0), sounding, place(anew, 0.0), (self.reach, self.compare), samples.ceil() as usize);
            }
        }
        landing.advance(&self.looped);
        // The delay shrinks by `ratio − 1` a sample, so the head reads at
        // `ratio`; past an end of the window it wraps, where its weight is
        // nothing, landing where it matches the other head, which is at
        // its fullest there. A sweep moves a phase far less than half a
        // window a sample, so at most one head wraps.
        let swept = reader.phase - (ratio - 1.0) / window;
        let next = swept - swept.floor();
        let wrapped = if swept.floor() != 0.0 {
            Some((HEAD_A, next))
        } else if (a < 0.5) != (next < 0.5) {
            Some((HEAD_B, opposite(next)))
        } else {
            None
        };
        reader.phase = next;
        if let Some((head, phase)) = wrapped {
            let other = 1 - head;
            let sounding = place(opposite(phase), reader.later[other]);
            reader.later[head] = landing.land(&self.looped, (head, ratio > 1.0), sounding, place(phase, 0.0), (self.reach, self.compare));
        }
        out
    }
}

/// The other head's place in the window, half a window on.
#[inline]
fn opposite(phase: f64) -> f64 {
    if phase < 0.5 { phase + 0.5 } else { phase - 0.5 }
}

/// Where one reader's wrapping heads land, and the search for it, set
/// going ahead of the wrap.
///
/// A head lands where the waveform best matches the head sounding at full
/// weight, over the `compare` inner samples both have just read,
/// somewhere in the `2 × reach` (and a sample) further back than its
/// place, never nearer: of the matches whose peak is inside the span —
/// one on its end would not be a whole number of periods on — those
/// within the margin of the best, the nearest its place. So a held note
/// lands within a period of its place and a strike on it: the heads
/// wander no later than they must, and the wet keeps the time it was
/// declared at.
///
/// Both heads read at the same rate whatever the glide does, so the lag
/// between the sounding head and the landing place stays what it is from
/// any moment to the wrap: the search can start a few milliseconds early
/// on the heads as they are then, and its share of the work is done a
/// sample at a time until the wrap.
struct Landing {
    search: Search,
    /// The wrap the search under way is for, and the place it lands from
    /// as the heads stood when it began.
    pending: Option<(Wrap, f64)>,
}

/// A wrap: which head, and whether it is sweeping down (shifting up) —
/// a glide through no shift turns the sweep round, and the wrap searched
/// for is then not the one that comes.
type Wrap = (usize, bool);

impl Landing {
    /// Set a search going for `wrap`, the other head sounding at
    /// `sounding` and the landing's place `nominal` as they stand now,
    /// the wrap `lead` inner samples off.
    fn prepare(&mut self, wrap: Wrap, sounding: f64, nominal: f64, (reach, compare): (f64, usize), lead: usize) {
        let back = compare as f64;
        self.search.begin(sounding - back, nominal - reach - 1.0 - back, compare, -(reach as i64), lead);
        self.pending = Some((wrap, nominal));
    }

    /// One inner sample's share of the search under way.
    #[inline]
    fn advance(&mut self, ring: &Ring) {
        self.search.advance(ring);
    }

    /// Drop the search under way.
    fn cancel(&mut self) {
        self.search.cancel();
        self.pending = None;
    }

    /// How much further back than its place `nominal` the head wrapping
    /// in `wrap` lands, the other head sounding at `sounding`, as they
    /// stand now.
    fn land(&mut self, ring: &Ring, wrap: Wrap, sounding: f64, nominal: f64, (reach, compare): (f64, usize)) -> f64 {
        let back = compare as f64;
        let prepared = match self.pending.take() {
            Some((searched, from)) if searched == wrap => self.search.finish(ring).map(|found| (found, from)),
            _ => None,
        };
        let found = prepared.or_else(|| {
            self.search.begin(sounding - back, nominal - reach - 1.0 - back, compare, -(reach as i64), 1);
            self.search.finish(ring).map(|found| (found, nominal))
        });
        found.map_or(0.0, |(join, from)| (from - (join.start + back)).max(0.0))
    }
}
