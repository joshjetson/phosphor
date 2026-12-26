//! Reading a table: which levels a pitch may use, and one point of the
//! table at a phase and a position, in constant time.
//!
//! # Which level
//!
//! A level is safe at a pitch while its top harmonic stays under the
//! partial limit ([`partial_limit`]). The oscillator reads the safe level
//! with the most harmonics. Switching levels outright would drop a whole
//! octave of harmonics in one sample — a tick on a glide — so across the
//! top quarter of each octave the next level is crossfaded in, and by the
//! time the pitch reaches the boundary it is playing the next level alone.
//! The choice is made once a control tick from the pitch, never per sample.
//!
//! # The read
//!
//! Between its points a level is read as a cubic B-spline: four points,
//! weighed by the spline's four pieces. A spline does not pass through its
//! points — it rounds them, by its own response, `sinc⁴` of the frequency —
//! so the builder divides each harmonic of a level by that response first
//! ([`prepared`]), and the spline then plays each harmonic at exactly its
//! true amplitude. What is left of the read's error is each harmonic's
//! image `L − n` harmonics up, at `sinc⁴` of the image over `sinc⁴` of the
//! harmonic: for the top harmonic of a level, eight points to its cycle,
//! 72 dB down. The plainer reads were measured against it on a saw over the
//! whole keyboard: a straight line between two points aliased at −54.5 dB,
//! the Catmull-Rom cubic (the same four loads) at −62 dB.

use phosphor_plugin::wavetable::{Wavetable, LEVELS, LEVEL_BITS, LEVEL_STRIDE, PLAYED_HARMONICS};

/// The lowest frequency a partial past Nyquist may fold down to.
///
/// At 44.1 and 48 kHz a partial may pass Nyquist as long as its fold lands
/// above this, which gives the top octave most of an octave more harmonics
/// with nothing folding where it is heard.
pub const FOLD_FLOOR_HZ: f64 = 19_000.0;

/// The highest a partial past Nyquist may go: where 48 kHz's folds reach
/// the floor. At 64 kHz and above Nyquist is already past it, and partials
/// simply stay under Nyquist, so nothing ultrasonic is left for a
/// distortion further on to fold.
const FOLD_CEILING_HZ: f64 = 29_000.0;

/// The highest frequency any partial may reach at `sample_rate`.
#[must_use]
pub fn partial_limit(sample_rate: f64) -> f64 {
    (sample_rate / 2.0).max((sample_rate - FOLD_FLOOR_HZ).min(FOLD_CEILING_HZ))
}

/// How much of an octave, below each boundary, the next level fades in
/// over.
const FADE: f64 = 0.25;

/// The levels one pitch reads: `level`, and `level + 1` mixed in by
/// `upper` (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub level: usize,
    pub upper: f32,
}

impl Band {
    /// The band for a fundamental of `hz` at a partial limit of `limit` hz.
    ///
    /// `hz` is the highest frequency the oscillator's fundamental runs at
    /// across the voices that share the band, multiplied by whatever
    /// stretches its spectrum further (a warp's steepest slope).
    #[must_use]
    pub fn for_pitch(hz: f64, limit: f64) -> Self {
        // How many octaves the first level's top harmonic sits above the
        // limit: level k is safe while this is at most k.
        let over = (hz.max(1.0e-9) * PLAYED_HARMONICS as f64 / limit).log2();
        if over <= -FADE {
            return Self { level: 0, upper: 0.0 };
        }
        let level = (over.ceil().max(0.0) as usize).min(LEVELS - 1);
        if level == LEVELS - 1 {
            return Self { level, upper: 0.0 };
        }
        let into_fade = (over - (level as f64 - FADE)) / FADE;
        Self { level, upper: into_fade.clamp(0.0, 1.0) as f32 }
    }
}

/// Where a position falls among a table's frames: the frame below and how
/// far toward the next (0 to 1). A table that steps rather than blends
/// plays the nearer frame whole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frames {
    pub below: usize,
    pub toward: f32,
}

impl Frames {
    /// For `position` 0..1 across `table`.
    #[inline]
    #[must_use]
    pub fn at(table: &Wavetable, position: f32) -> Self {
        let last = table.frames() - 1;
        let exact = position.clamp(0.0, 1.0) * last as f32;
        if table.smooth() {
            let below = (exact as usize).min(last);
            Self { below, toward: exact - below as f32 }
        } else {
            Self { below: (exact + 0.5) as usize, toward: 0.0 }
        }
    }
}

/// The factor the builder weighs harmonic `n` of a level `len` points long
/// by, so the spline plays it at its true amplitude: one over the spline's
/// response at that harmonic, `sinc⁴(n / len)`.
#[must_use]
pub fn prepared(n: usize, len: usize) -> f64 {
    let x = std::f64::consts::PI * n as f64 / len as f64;
    let sinc = if x == 0.0 { 1.0 } else { x.sin() / x };
    1.0 / sinc.powi(4)
}

/// The cubic B-spline's four weights at `t` (0..1) between the second and
/// third of four points.
#[inline]
fn spline(t: f32) -> [f32; 4] {
    let (t2, s) = (t * t, 1.0 - t);
    let t3 = t2 * t;
    const SIXTH: f32 = 1.0 / 6.0;
    [
        s * s * s * SIXTH,
        (3.0 * t3 - 6.0 * t2 + 4.0) * SIXTH,
        (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) * SIXTH,
        t3 * SIXTH,
    ]
}

/// The spline through four stored points: the point before the phase's,
/// its own and the two after, one run thanks to the level's guard.
#[inline]
fn dot(w: &[f32; 4], p: &[f32]) -> f32 {
    (w[0] * p[0] + w[1] * p[1]) + (w[2] * p[2] + w[3] * p[3])
}

/// One level of a band: where its first frame starts in the pyramid, how
/// far apart its frames are, and the shift that indexes it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lane {
    start: usize,
    stride: usize,
    bits: u32,
}

impl Lane {
    fn new(table: &Wavetable, level: usize) -> Self {
        let level = level.min(LEVELS - 1);
        Self { start: table.level_start(level), stride: LEVEL_STRIDE[level], bits: LEVEL_BITS[level] }
    }

    /// This level at `phase` (a whole cycle is 2³²), between the frames
    /// `frames` names. The two frames share the phase, so they share the
    /// weights. Always inlined: a call a unison voice a sample was measured
    /// at twice the cost of the read itself.
    #[inline(always)]
    fn at(self, pyramid: &[f32], frames: Frames, phase: u32) -> f32 {
        let w = spline((phase << self.bits) as f32 * (1.0 / 4_294_967_296.0));
        let below = self.start + frames.below * self.stride + (phase >> (32 - self.bits)) as usize;
        let lower = dot(&w, &pyramid[below..below + 4]);
        if frames.toward == 0.0 {
            return lower;
        }
        let above = below + self.stride;
        lower + (dot(&w, &pyramid[above..above + 4]) - lower) * frames.toward
    }
}

/// What one oscillator reads with for a control tick: the band's one or two
/// levels, their places in the table worked out once, so each read is a
/// little arithmetic and four loads a frame.
///
/// Measured against looking each frame up afresh on every read: 3.8 ns a
/// read between two frames on the owner's M1 Max, against 5.4.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lanes {
    lower: Lane,
    upper: Lane,
    weight: f32,
}

impl Lanes {
    #[must_use]
    pub fn new(table: &Wavetable, band: Band) -> Self {
        Self { lower: Lane::new(table, band.level), upper: Lane::new(table, band.level + 1), weight: band.upper }
    }
}

/// The table at `phase`, between the frames `frames` names, through the
/// levels `lanes` holds: four to sixteen loads, the weights worked once a
/// level. `lanes` must have been made for this table, and `frames` by
/// [`Frames::at`] on it. Always inlined, as [`Lane::at`] is.
#[inline(always)]
#[must_use]
pub fn read(table: &Wavetable, lanes: &Lanes, frames: Frames, phase: u32) -> f32 {
    let pyramid = table.pyramid();
    let lower = lanes.lower.at(pyramid, frames, phase);
    if lanes.weight == 0.0 {
        return lower;
    }
    lower + (lanes.upper.at(pyramid, frames, phase) - lower) * lanes.weight
}
