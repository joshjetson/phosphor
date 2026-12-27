//! The song's tempo and time-signature map: where the tempo changes, where
//! the bars change shape, and every conversion that depends on either.
//!
//! One immutable value, built off the audio thread and handed to the mixer
//! whole behind an `Arc` (see `MixerCommand::SetTempoMap`). Nothing in it
//! changes after [`TempoMap::new`] returns, so the audio thread reads it
//! without locks, and every lookup is a binary search over a table that was
//! worked out once, here.
//!
//! **Tempo.** A list of points, the first always at tick 0 — that one is the
//! song's tempo, the number the transport shows when nothing changes. A point
//! either jumps (the default) or ramps: the tempo walks evenly, beat by beat,
//! to the next point's value. A ramp is played as a staircase with a step
//! every thirty-second note ([`RAMP_STEP`]), each step at the ramp's value
//! at the step's middle — see [`TempoMap::new`] for why that is close enough
//! to call the ramp itself. So underneath, the map is a run of constant
//! tempos ("steps"), and that is what keeps every conversion exact.
//!
//! **Signatures.** A list of points, the first always at tick 0 (4/4 unless
//! the player says otherwise). A point always begins a bar. Points are kept
//! by position, never by bar number, so no note ever moves when a signature
//! earlier in the song changes; if that leaves a later point part-way into
//! a bar, the bar before it is cut short and the point starts a fresh one.
//! Bars are numbered from zero here; the screen adds one.
//!
//! **Sections.** The song's named stretches — intro, verse, chorus — and
//! where it ends, kept here beside the tempo and the signatures so that
//! moving a verse carries its tempo changes with it as one new map, one
//! undo step. The engine never reads them; see [`SectionPoint`].

use crate::transport::Transport;

mod sections;
pub use sections::SectionPoint;

const PPQ: i64 = Transport::PPQ;

/// The slowest tempo a point may hold, in hundredths of a BPM.
pub const MIN_CENTIBPM: u32 = 2_000;
/// The fastest.
pub const MAX_CENTIBPM: u32 = 99_900;

/// The width of one stair in a ramp: a thirty-second note.
pub const RAMP_STEP: i64 = PPQ / 8;

// ── Signatures ──

/// A time signature: `num` beats of a `den`th note to the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Signature {
    pub num: u8,
    pub den: u8,
}

impl Default for Signature {
    fn default() -> Self {
        Self::COMMON
    }
}

impl std::fmt::Display for Signature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// How loud a click is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    /// Beat one of a bar.
    Downbeat,
    /// Every other click.
    Beat,
}

impl Signature {
    /// Four four.
    pub const COMMON: Self = Self { num: 4, den: 4 };

    /// The most beats a bar may have. Also what keeps [`Signature::clicks`]
    /// inside one `u32`.
    pub const MAX_NUM: u8 = 32;

    /// A signature, if it is one Phosphor can count: 1 to 32 beats over a
    /// half, quarter, eighth or sixteenth note.
    #[must_use]
    pub fn new(num: u8, den: u8) -> Option<Self> {
        ((1..=Self::MAX_NUM).contains(&num) && matches!(den, 2 | 4 | 8 | 16)).then_some(Self { num, den })
    }

    /// What a signature that will not read is told: short enough for the
    /// smallest terminal's message line with a key after it.
    pub const SAY: &'static str = "time sig like 3/4 or 6/8, over 2, 4, 8 or 16";

    /// Read "7/8" — or "7 8", "7-8", "7:8", the ways a hand types it when
    /// the slash is a shift away. The error is the sentence to show the
    /// player.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let mut parts = text.split(['/', ' ', '-', ':']).filter(|p| !p.is_empty());
        let (Some(num), Some(den), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(Self::SAY);
        };
        let num = num.parse::<u8>().map_err(|_| Self::SAY)?;
        let den = den.parse::<u8>().map_err(|_| Self::SAY)?;
        Self::new(num, den).ok_or(Self::SAY)
    }

    /// One beat — one `den`th note — in ticks.
    #[must_use]
    pub const fn beat_ticks(self) -> i64 {
        4 * PPQ / self.den as i64
    }

    /// One whole bar in ticks.
    #[must_use]
    pub const fn bar_ticks(self) -> i64 {
        self.num as i64 * self.beat_ticks()
    }

    /// Which beats of a bar the metronome clicks, as a bit per beat.
    ///
    /// Quarter and half-note meters click every beat. Eighth and sixteenth
    /// meters click where their groups begin, because that is the pulse a
    /// player counts — a 6/8 is felt in two, not in six:
    ///
    /// * a multiple of three (3, 6, 9, 12…) — groups of three;
    /// * 5 — 3+2; 7 — 2+2+3; 8 — 3+3+2;
    /// * anything else — twos, with a three at the end when it is odd.
    #[must_use]
    pub fn clicks(self) -> u32 {
        let num = u32::from(self.num);
        if self.den <= 4 {
            return if num >= 32 { u32::MAX } else { (1u32 << num) - 1 };
        }
        let groups: &[u32] = match num {
            n if n % 3 == 0 => &[3],
            5 => &[3, 2],
            7 => &[2, 2, 3],
            8 => &[3, 3, 2],
            _ => &[2],
        };
        let mut mask = 0u32;
        let mut beat = 0u32;
        let mut i = 0usize;
        while beat < num {
            mask |= 1 << beat;
            // Repeating the last group, and an odd tail of twos ending in a
            // three rather than a lone one.
            let group = groups[i.min(groups.len() - 1)];
            let group = if groups.len() == 1 && group == 2 && num - beat == 3 { 3 } else { group };
            beat += group;
            i += 1;
        }
        mask
    }
}

// ── Points ──

/// A tempo from `tick` on, in hundredths of a BPM. With `ramp`, the tempo
/// walks from this value to the next point's, evenly per beat; without, it
/// holds until the next point and jumps there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TempoPoint {
    pub tick: i64,
    pub centibpm: u32,
    pub ramp: bool,
}

impl TempoPoint {
    #[must_use]
    pub fn bpm(&self) -> f64 {
        f64::from(self.centibpm) / 100.0
    }
}

/// A signature from `tick` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeterPoint {
    pub tick: i64,
    pub sig: Signature,
}

/// A tempo in BPM as the transport and the map store it: hundredths,
/// rounded to the nearest. The one conversion — the transport, the session
/// and the typed value all go through it — so a tempo written as `70.1`
/// reads back as 7010 hundredths, not the 7009 a truncation of
/// `70.1 × 100 = 7009.999…` gives, and a song saved and opened again keeps
/// its tempo. Anything not a number, or below zero, is zero.
#[must_use]
pub fn centibpm(bpm: f64) -> u32 {
    (bpm * 100.0).round().clamp(0.0, f64::from(u32::MAX)) as u32
}

/// Read a typed tempo: "128" or "128.5". The error is the sentence to show
/// the player. Two decimals are kept, which is what the map stores.
pub fn parse_bpm(text: &str) -> Result<u32, &'static str> {
    const SAY: &str = "tempo must be 20 to 999 bpm, e.g. 128 or 128.5";
    let bpm = text.trim().parse::<f64>().map_err(|_| SAY)?;
    if !bpm.is_finite() {
        return Err(SAY);
    }
    let centi = centibpm(bpm);
    if !(MIN_CENTIBPM..=MAX_CENTIBPM).contains(&centi) {
        return Err(SAY);
    }
    Ok(centi)
}

/// A tempo for the screen: "128", or "128.5" when it is not whole.
#[must_use]
pub fn bpm_words(centibpm: u32) -> String {
    let whole = centibpm / 100;
    match centibpm % 100 {
        0 => format!("{whole}"),
        f if f % 10 == 0 => format!("{whole}.{}", f / 10),
        f => format!("{whole}.{f:02}"),
    }
}

// ── The map ──

/// One constant tempo, from `tick` to the next step.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    tick: i64,
    centibpm: u32,
    /// Seconds from the top of the song to this step.
    seconds: f64,
}

/// One signature's stretch of bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BarRun {
    tick: i64,
    /// The number of the run's first bar, from zero.
    bar: i64,
    sig: Signature,
    clicks: u32,
}

/// Where a tick sits in the bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarPosition {
    /// The bar, from zero.
    pub bar: i64,
    /// The beat in the bar, from zero, in the signature's own beats.
    pub beat: i64,
    /// Ticks past that beat.
    pub tick_in_beat: i64,
    pub sig: Signature,
}

/// The beat a tick falls in, for the metronome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beat {
    pub start: i64,
    /// Where it stops: the next beat, or the bar line that cuts it short.
    pub end: i64,
    /// Whether it clicks, and how loud.
    pub click: Option<Accent>,
}

/// The tempo and signature map. See the module notes.
#[derive(Debug, Clone, PartialEq)]
pub struct TempoMap {
    tempos: Vec<TempoPoint>,
    meters: Vec<MeterPoint>,
    steps: Vec<Step>,
    runs: Vec<BarRun>,
    /// Section boundaries, in order, on bar lines.
    sections: Vec<SectionPoint>,
    /// Where the player says the song ends, if they have said.
    end: Option<i64>,
}

impl Default for TempoMap {
    fn default() -> Self {
        Self::constant(12_000)
    }
}

impl TempoMap {
    /// One tempo, 4/4, nothing changing — every song before the map existed.
    #[must_use]
    pub fn constant(centibpm: u32) -> Self {
        Self::new(
            vec![TempoPoint { tick: 0, centibpm, ramp: false }],
            vec![MeterPoint { tick: 0, sig: Signature::COMMON }],
        )
    }

    /// Build a map from its points, in any order.
    ///
    /// Tidied first, so that a hand-edited or damaged session cannot build
    /// a map the lookups would misread: points before the song are dropped,
    /// two points on one tick keep the later of the two, every tempo is
    /// held to [`MIN_CENTIBPM`]..=[`MAX_CENTIBPM`], and when nothing sits on
    /// tick 0 the earliest point is moved there (or 120 bpm, 4/4 supplied).
    ///
    /// **The ramp's staircase.** A ramp from `a` at tick `t0` to `b` at `t1`
    /// is linear in beats: `bpm(t) = a + (b − a)(t − t0)/(t1 − t0)`. Played
    /// exactly it takes `∫ 60 / (bpm(t)·PPQ) dt`, a logarithm, and the
    /// transport could then only land on ticks to within floating-point
    /// error. Instead each thirty-second of the ramp plays at `bpm` at that
    /// thirty-second's middle (rounded to the map's hundredth of a BPM).
    /// That is the midpoint rule for the integral; its error over one step
    /// is `(Δ/bpm)²/12` of the step's length at most, where Δ is how far the
    /// tempo moves across the step — for a ramp from 60 to 180 over one bar,
    /// under three parts in ten thousand of a thirty-second. Nobody can hear
    /// that, and in return every conversion below stays in whole numbers.
    #[must_use]
    pub fn new(mut tempos: Vec<TempoPoint>, mut meters: Vec<MeterPoint>) -> Self {
        tidy(&mut tempos, |p| p.tick);
        tidy(&mut meters, |p| p.tick);
        for p in &mut tempos {
            p.centibpm = p.centibpm.clamp(MIN_CENTIBPM, MAX_CENTIBPM);
        }
        match tempos.first_mut() {
            Some(first) => first.tick = 0,
            None => tempos.push(TempoPoint { tick: 0, centibpm: 12_000, ramp: false }),
        }
        // The last point has nothing to ramp to. A flag left on it — the
        // change after it deleted, a session edited by hand — would come
        // back to life the moment a change was added after it.
        if let Some(last) = tempos.last_mut() {
            last.ramp = false;
        }
        match meters.first_mut() {
            Some(first) => first.tick = 0,
            None => meters.push(MeterPoint { tick: 0, sig: Signature::COMMON }),
        }

        let mut steps: Vec<Step> = Vec::with_capacity(tempos.len());
        for (i, point) in tempos.iter().enumerate() {
            match tempos.get(i + 1) {
                Some(next) if point.ramp && next.tick > point.tick => {
                    let span = i128::from(next.tick - point.tick);
                    let rise = i128::from(next.centibpm) - i128::from(point.centibpm);
                    let mut tick = point.tick;
                    while tick < next.tick {
                        let width = RAMP_STEP.min(next.tick - tick);
                        let middle = i128::from(tick + width / 2 - point.tick);
                        let centibpm = i128::from(point.centibpm) + (rise * middle * 2 + span).div_euclid(span * 2);
                        steps.push(Step { tick, centibpm: centibpm as u32, seconds: 0.0 });
                        tick += RAMP_STEP;
                    }
                }
                _ => steps.push(Step { tick: point.tick, centibpm: point.centibpm, seconds: 0.0 }),
            }
        }
        let mut seconds = 0.0;
        for i in 0..steps.len() {
            steps[i].seconds = seconds;
            if let Some(next) = steps.get(i + 1) {
                seconds += ticks_to_seconds(next.tick - steps[i].tick, steps[i].centibpm);
            }
        }

        let mut runs: Vec<BarRun> = Vec::with_capacity(meters.len());
        let mut bar = 0i64;
        for (i, point) in meters.iter().enumerate() {
            runs.push(BarRun { tick: point.tick, bar, sig: point.sig, clicks: point.sig.clicks() });
            if let Some(next) = meters.get(i + 1) {
                let len = point.sig.bar_ticks();
                bar += (next.tick - point.tick + len - 1).div_euclid(len);
            }
        }

        Self { tempos, meters, steps, runs, sections: Vec::new(), end: None }
    }

    // ── The points ──

    #[must_use]
    pub fn tempos(&self) -> &[TempoPoint] {
        &self.tempos
    }

    #[must_use]
    pub fn meters(&self) -> &[MeterPoint] {
        &self.meters
    }

    /// Whether `other` keeps time exactly as this map does from the top of
    /// the song to `tick`: the same tempos and signatures up to it — and,
    /// where the tempo in force there ramps, the point it ramps to, which
    /// shapes the ramp before it. What happens after `tick` is not asked.
    #[must_use]
    pub fn same_timing_through(&self, other: &Self, tick: i64) -> bool {
        let upto = |m: &Self| m.tempos.partition_point(|p| p.tick <= tick);
        let (a, b) = (upto(self), upto(other));
        let ramps = self.tempos[..a].last().is_some_and(|p| p.ramp);
        let tempos = self.tempos[..a] == other.tempos[..b]
            && (!ramps || self.tempos.get(a) == other.tempos.get(b));
        let meters_upto = |m: &Self| m.meters.partition_point(|p| p.tick <= tick);
        tempos && self.meters[..meters_upto(self)] == other.meters[..meters_upto(other)]
    }

    /// The song's tempo: the one at the top.
    #[must_use]
    pub fn base_centibpm(&self) -> u32 {
        self.tempos[0].centibpm
    }

    #[must_use]
    pub fn base_bpm(&self) -> f64 {
        self.tempos[0].bpm()
    }

    /// One tempo for the whole song. The transport then runs on its own
    /// tempo exactly as it did before maps existed.
    #[must_use]
    pub fn is_constant(&self) -> bool {
        self.tempos.len() == 1
    }

    /// Nothing but a tempo and 4/4 — what a session need not write down.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.is_constant()
            && self.meters.len() == 1
            && self.meters[0].sig == Signature::COMMON
            && self.sections.is_empty()
            && self.end.is_none()
    }

    // ── Tempo ──

    /// The step a tick plays in. Before the song, the first.
    fn step_index(&self, tick: i64) -> usize {
        self.steps.partition_point(|s| s.tick <= tick).saturating_sub(1)
    }

    /// The tempo at a tick, in hundredths of a BPM — inside a ramp, the
    /// stair it is on.
    #[must_use]
    pub fn centibpm_at(&self, tick: i64) -> u32 {
        self.steps[self.step_index(tick)].centibpm
    }

    #[must_use]
    pub fn bpm_at(&self, tick: i64) -> f64 {
        f64::from(self.centibpm_at(tick)) / 100.0
    }

    /// The tempo point in force at a tick: the last at or before it.
    #[must_use]
    pub fn tempo_point_at(&self, tick: i64) -> usize {
        self.tempos.partition_point(|p| p.tick <= tick).saturating_sub(1)
    }

    /// Seconds from the top of the song to a tick, through every change.
    /// For the clock on the screen; anything that has to land on a sample
    /// uses [`TempoMap::advance`] and [`TempoMap::frames_between`].
    #[must_use]
    pub fn seconds_at(&self, tick: i64) -> f64 {
        let step = self.steps[self.step_index(tick)];
        step.seconds + ticks_to_seconds(tick - step.tick, step.centibpm)
    }

    /// The tick the playhead has reached `seconds` into the song — the
    /// clock's inverse, for what the screen says. One binary search.
    #[must_use]
    pub fn tick_at_seconds(&self, seconds: f64) -> i64 {
        let index = self.steps.partition_point(|s| s.seconds <= seconds).saturating_sub(1);
        let step = self.steps[index];
        let ticks = (seconds - step.seconds) * f64::from(step.centibpm) * PPQ as f64 / 6000.0;
        step.tick + ticks.floor() as i64
    }

    /// Move a playhead at `position`, carrying `residual`, on by `frames`
    /// at `rate` — the transport's own arithmetic, through every step.
    ///
    /// Exact in the transport's sense (see `Transport::advance`). The
    /// residual is a fraction of a tick over `6000 × rate`, and a frame at
    /// a tempo of `c` hundredths of a BPM is worth `c × PPQ` of those
    /// fractions. Inside one step that is all there is. Where a block
    /// crosses into the next step, what the block had left past the step's
    /// start is rescaled from the old tempo to the new one — `left × c′ / c`,
    /// floored — and carried on. That floor is the only rounding anywhere:
    /// under one part in `6000 × rate` of a tick per step crossed. And since
    /// it is taken on the same quantity however the frames were split into
    /// blocks, the playhead lands on the same tick whatever the block size:
    /// a render and the live engine agree.
    ///
    /// Work: one binary search, then one pass per step the block reaches
    /// into — one or two at most for any real block, since a step is a
    /// thirty-second at the shortest.
    #[must_use]
    pub fn advance(&self, position: i64, residual: u64, frames: u64, rate: u32) -> (i64, u64) {
        self.advance_looping(position, residual, frames, rate, None)
    }

    /// [`TempoMap::advance`], round a loop from `start` to `end`.
    ///
    /// The loop's end is a boundary like a step's: what a block has left
    /// past it is rescaled from the tempo the loop ends in to the tempo at
    /// its start, by the same floored `left × c′ / c`, and carried on from
    /// the start — so the second time round plays at the start's tempo from
    /// its first tick, never at whatever follows the loop. Exact and
    /// independent of the block size for the same reason the steps are.
    /// One pass per wrap: a block can only go round as many times as it is
    /// longer than the loop, which is never shorter than a thirty-second.
    ///
    /// A playhead already at or past `end` is not looped here; the caller
    /// folds it into the loop, as the transport always has.
    #[must_use]
    pub fn advance_looping(
        &self,
        position: i64,
        residual: u64,
        frames: u64,
        rate: u32,
        looped: Option<(i64, i64)>,
    ) -> (i64, u64) {
        if rate == 0 || frames == 0 {
            return (position, residual);
        }
        let looped = looped.filter(|&(start, end)| end > start && position < end);
        let unit = 6000u128 * u128::from(rate);
        let mut index = self.step_index(position);
        let mut pos = position;
        let mut carried = u128::from(residual).min(unit - 1);
        let mut budget = u128::from(frames) * per_frame(self.steps[index].centibpm);
        loop {
            let next_step = self.steps.get(index + 1).map(|s| s.tick);
            // The next place the tempo can change under the playhead: the
            // next step, or the loop's end when that comes first.
            let (boundary, to) = match (next_step, looped) {
                (Some(step), Some((start, end))) if end <= step => (end, Some(start)),
                (Some(step), _) => (step, None),
                (None, Some((start, end))) => (end, Some(start)),
                (None, None) => break,
            };
            // The playhead is always before the boundary — `step_index`
            // and the loop filter see to it — so this is never zero.
            let need = (boundary - pos) as u128 * unit - carried;
            if budget < need {
                break;
            }
            let left = budget - need;
            let next = match to {
                Some(start) => self.step_index(start),
                None => index + 1,
            };
            budget = left * u128::from(self.steps[next].centibpm) / u128::from(self.steps[index].centibpm);
            pos = to.unwrap_or(boundary);
            carried = 0;
            index = next;
        }
        let total = carried + budget;
        let delta = (total / unit).min(i64::MAX as u128) as i64;
        (pos.saturating_add(delta), (total % unit) as u64)
    }

    /// Frames, fractional, from `from` to `to` — for spreading a block's
    /// ticks over its frames when the block stops at a loop's end. Display
    /// and placement only; [`TempoMap::advance`] is what lands on ticks.
    #[must_use]
    pub fn frames_to(&self, from: i64, to: i64, rate: u32) -> f64 {
        let mut frames = 0.0;
        let mut at = from;
        let mut index = self.step_index(from);
        while at < to {
            let end = self.steps.get(index + 1).map_or(to, |s| s.tick.min(to));
            frames += ticks_to_seconds(end - at, self.steps[index].centibpm) * f64::from(rate);
            at = end;
            index += 1;
        }
        frames
    }

    /// How many frames take a playhead placed on `from` (no carried
    /// fraction) to `to` or just past it — the same arithmetic as
    /// [`TempoMap::advance`], so a render of that many frames ends on the
    /// tick it aimed at, not one short.
    #[must_use]
    pub fn frames_between(&self, from: i64, to: i64, rate: u32) -> u64 {
        if to <= from || rate == 0 {
            return 0;
        }
        if self.is_constant() {
            return frames_for(to - from, self.base_centibpm(), rate);
        }
        // `advance` only ever moves forward as frames are added, so the
        // fewest frames that reach `to` can be searched for. Seeded from
        // the clock; widened if the clock was short.
        let reaches = |frames: u64| self.advance(from, 0, frames, rate).0 >= to;
        let guess = ((self.seconds_at(to) - self.seconds_at(from)) * f64::from(rate)).ceil();
        let mut high = (guess.max(1.0) as u64).saturating_add(2);
        while !reaches(high) {
            high = high.saturating_mul(2);
        }
        let mut low = 0u64;
        while high - low > 1 {
            let middle = low + (high - low) / 2;
            if reaches(middle) {
                high = middle;
            } else {
                low = middle;
            }
        }
        high
    }

    // ── Bars ──

    /// The signature run a tick is in. Before the song, the first.
    fn run_index(&self, tick: i64) -> usize {
        self.runs.partition_point(|r| r.tick <= tick).saturating_sub(1)
    }

    /// The signature in force at a tick.
    #[must_use]
    pub fn signature_at(&self, tick: i64) -> Signature {
        self.runs[self.run_index(tick)].sig
    }

    /// The signature point in force at a tick: the last at or before it.
    #[must_use]
    pub fn meter_point_at(&self, tick: i64) -> usize {
        self.run_index(tick)
    }

    /// The bar a tick is in, from zero. Ticks before the song count
    /// backwards in the first signature.
    #[must_use]
    pub fn bar_at(&self, tick: i64) -> i64 {
        let run = self.runs[self.run_index(tick)];
        run.bar + (tick - run.tick).div_euclid(run.sig.bar_ticks())
    }

    /// Where a bar starts, from zero.
    #[must_use]
    pub fn bar_start(&self, bar: i64) -> i64 {
        let run = self.runs[self.runs.partition_point(|r| r.bar <= bar).saturating_sub(1)];
        run.tick + (bar - run.bar) * run.sig.bar_ticks()
    }

    /// The first bar line at or after a tick.
    #[must_use]
    pub fn bar_at_or_after(&self, tick: i64) -> i64 {
        let bar = self.bar_at(tick);
        let start = self.bar_start(bar);
        if start == tick { start } else { self.bar_start(bar + 1) }
    }

    /// The first bar line after a tick.
    #[must_use]
    pub fn next_bar_line(&self, tick: i64) -> i64 {
        self.bar_start(self.bar_at(tick) + 1)
    }

    /// The last bar line before a tick.
    #[must_use]
    pub fn prev_bar_line(&self, tick: i64) -> i64 {
        let bar = self.bar_at(tick);
        let start = self.bar_start(bar);
        if start < tick { start } else { self.bar_start(bar - 1) }
    }

    /// Whether a tick is on a bar line.
    #[must_use]
    pub fn is_bar_line(&self, tick: i64) -> bool {
        self.bar_start(self.bar_at(tick)) == tick
    }

    /// Bars, beats and ticks at a tick.
    #[must_use]
    pub fn position(&self, tick: i64) -> BarPosition {
        let run = self.runs[self.run_index(tick)];
        let bar_len = run.sig.bar_ticks();
        let into_run = tick - run.tick;
        let in_bar = into_run.rem_euclid(bar_len);
        let beat_len = run.sig.beat_ticks();
        BarPosition {
            bar: run.bar + into_run.div_euclid(bar_len),
            beat: in_bar / beat_len,
            tick_in_beat: in_bar % beat_len,
            sig: run.sig,
        }
    }

    /// Where the song is at `tick`, for a plugin that syncs to it: the
    /// position in quarter notes and seconds, the bar it is in and that
    /// bar's signature, at `bpm` — the block's tempo, which a song of one
    /// tempo keeps in the transport rather than in the map.
    #[must_use]
    pub fn transport_at(&self, tick: i64, bpm: f64, playing: bool) -> phosphor_plugin::TransportInfo {
        let ppq = Transport::PPQ as f64;
        let beats = tick as f64 / ppq;
        let run = self.runs[self.run_index(tick)];
        let bars_in = (tick - run.tick).div_euclid(run.sig.bar_ticks());
        let bar_start = run.tick + bars_in * run.sig.bar_ticks();
        let seconds = if self.is_constant() {
            if bpm > 0.0 { beats * 60.0 / bpm } else { 0.0 }
        } else {
            self.seconds_at(tick)
        };
        phosphor_plugin::TransportInfo {
            tempo_bpm: bpm,
            playing,
            beats,
            seconds,
            bar: run.bar + bars_in,
            bar_beats: bar_start as f64 / ppq,
            beats_per_bar: run.sig.num,
            beat_unit: run.sig.den,
        }
    }

    /// The beat a tick is in, and whether the metronome clicks on it.
    #[must_use]
    pub fn beat_at(&self, tick: i64) -> Beat {
        let index = self.run_index(tick);
        let run = self.runs[index];
        let bar_len = run.sig.bar_ticks();
        let bar_start = run.tick + (tick - run.tick).div_euclid(bar_len) * bar_len;
        let mut bar_end = bar_start + bar_len;
        if let Some(next) = self.runs.get(index + 1) {
            bar_end = bar_end.min(next.tick);
        }
        beat_in_bar(run.sig, run.clicks, bar_start, bar_end, tick)
    }

    /// Whether the bar before signature point `index` was cut short by it.
    #[must_use]
    pub fn cuts_bar_short(&self, index: usize) -> bool {
        match (index.checked_sub(1).and_then(|i| self.meters.get(i)), self.meters.get(index)) {
            (Some(before), Some(point)) => (point.tick - before.tick) % before.sig.bar_ticks() != 0,
            _ => false,
        }
    }
}

/// The beat of a bar from `bar_start` to `bar_end` that `tick` falls in.
/// Shared by the song's bars and the count-in's, which repeat one bar.
#[must_use]
pub fn beat_in_bar(sig: Signature, clicks: u32, bar_start: i64, bar_end: i64, tick: i64) -> Beat {
    let len = sig.beat_ticks();
    let index = (tick - bar_start).div_euclid(len);
    let start = bar_start + index * len;
    let click = match index {
        0 => Some(Accent::Downbeat),
        i if (0..32).contains(&i) && clicks & (1 << i) != 0 => Some(Accent::Beat),
        _ => None,
    };
    Beat { start, end: (start + len).min(bar_end).max(start + 1), click }
}

/// Sort by position and keep the last of any two on the same tick; drop
/// anything before the song.
fn tidy<T>(points: &mut Vec<T>, tick: impl Fn(&T) -> i64) {
    points.retain(|p| tick(p) >= 0);
    // A stable sort keeps two points on one tick in the order they were
    // listed; reversed, the later one comes first and is the one `dedup`
    // keeps.
    points.sort_by_key(|p| tick(p));
    points.reverse();
    points.dedup_by_key(|p| tick(p));
    points.reverse();
}

/// What one frame is worth at a tempo, in the advance's fractions of a tick.
fn per_frame(centibpm: u32) -> u128 {
    u128::from(centibpm) * PPQ as u128
}

fn ticks_to_seconds(ticks: i64, centibpm: u32) -> f64 {
    ticks as f64 * 6000.0 / (f64::from(centibpm.max(1)) * PPQ as f64)
}

/// Frames that carry a freshly placed playhead `ticks` on at one tempo:
/// `ceil(ticks × 6000 × rate / (c × PPQ))`.
#[must_use]
pub fn frames_for(ticks: i64, centibpm: u32, rate: u32) -> u64 {
    let per_tick = per_frame(centibpm);
    if ticks <= 0 || per_tick == 0 {
        return 0;
    }
    let numer = ticks as u128 * 6000 * u128::from(rate);
    numer.div_ceil(per_tick).min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests;
