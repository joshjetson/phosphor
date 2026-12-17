//! The room a break was recorded in.
//!
//! The sampler-era kits are records before they are drums: a snare lifted off
//! a funk 45 carries the room it was played in, and that room went through
//! the sampler's converter along with the drum. So this runs on the recording's
//! side of the machine, at the recording's own word rate, before the 12-bit
//! words are cut — see `sampler_era`.
//!
//! Small and plain on purpose: a handful of early reflections off one tapped
//! line, then four damped feedback combs and an all-pass for the tail. That is
//! the Schroeder room, which is a little metallic on long tails and exactly
//! right on the short, boxy rooms a drum break was cut in.
//!
//! Nothing here is cleared when a hit starts. A line remembers how much of
//! this hit it has been given, and a read further back than that is silence —
//! so a new hit needs no zeroing of eleven thousand words on the audio thread,
//! and an old hit's tail cannot leak into the next one.

/// One delay line, read back by how many words ago.
#[derive(Debug)]
pub(crate) struct Line<const N: usize> {
    buf: [f32; N],
    at: usize,
}

impl<const N: usize> Line<N> {
    pub(crate) const fn new() -> Self {
        Self { buf: [0.0; N], at: 0 }
    }

    pub(crate) fn write(&mut self, x: f64) {
        self.at = (self.at + 1) % N;
        self.buf[self.at] = x as f32;
    }

    /// The word written `ago` words before the latest, or silence when that
    /// is from before this hit — `written` is how many this hit has made.
    pub(crate) fn read(&self, ago: usize, written: u64) -> f64 {
        if ago as u64 >= written || ago >= N {
            return 0.0;
        }
        f64::from(self.buf[(self.at + N - ago) % N])
    }

    /// The same, between two words: what a comb tuned to a pitch rather than
    /// to a whole number of words reads.
    pub(crate) fn read_frac(&self, ago: f64, written: u64) -> f64 {
        let whole = ago.max(0.0) as usize;
        let frac = ago - whole as f64;
        self.read(whole, written) * (1.0 - frac) + self.read(whole + 1, written) * frac
    }
}

/// What one room is: where its walls are, how long it rings, how dark its
/// tail is and how much of it is in the recording.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Space {
    /// Early reflections, as (milliseconds, gain). Unused taps are zero gain.
    pub(crate) taps: [(f64, f64); 5],
    /// Silence before the tail starts — a plate's pre-delay.
    pub(crate) predelay: f64,
    /// Seconds for the tail to fall 60 dB.
    pub(crate) rt60: f64,
    /// Where the tail's damping takes the top off, in Hz.
    pub(crate) damp: f64,
    /// The comb lengths' scale: 1.0 is a small room, larger is a plate.
    pub(crate) size: f64,
    /// How much of the early reflections and of the tail reach the output.
    pub(crate) early: f64,
    pub(crate) tail: f64,
}

/// Longest early reflection or pre-delay, and longest comb, in words. Forty
/// milliseconds at the MPC60's 40 kHz is 1600, with room to spare.
const LINE: usize = 2048;
/// The all-pass that diffuses the combs' sum.
const DIFFUSER: usize = 512;
/// Mutually prime-ish comb lengths for a small room, in milliseconds.
const COMB_MS: [f64; 4] = [19.3, 23.9, 27.7, 31.1];
const DIFFUSE_MS: f64 = 5.3;
const DIFFUSE_GAIN: f64 = 0.6;

#[derive(Debug)]
pub(crate) struct Room {
    early: Line<LINE>,
    combs: [Line<LINE>; 4],
    diffuser: Line<DIFFUSER>,
    /// Each comb's damping filter.
    lp: [f64; 4],
    /// Settled once per hit by [`Room::tune`]; nothing per word recomputes them.
    taps: [(usize, f64); 5],
    predelay: usize,
    comb_len: [usize; 4],
    feedback: [f64; 4],
    damp: f64,
    diffuse_len: usize,
    early_gain: f64,
    tail_gain: f64,
    written: u64,
}

impl Room {
    pub(crate) fn new() -> Self {
        Self {
            early: Line::new(),
            combs: [Line::new(), Line::new(), Line::new(), Line::new()],
            diffuser: Line::new(),
            lp: [0.0; 4],
            taps: [(0, 0.0); 5],
            predelay: 0,
            comb_len: [1; 4],
            feedback: [0.0; 4],
            damp: 1.0,
            diffuse_len: 1,
            early_gain: 0.0,
            tail_gain: 0.0,
            written: 0,
        }
    }

    /// Set the room for a new hit at the recording's word rate `fs`. The
    /// `exp`s are here, once, rather than in the per-word loop.
    pub(crate) fn tune(&mut self, space: &Space, fs: f64) {
        let words = |ms: f64, most: usize| ((ms * 0.001 * fs) as usize).clamp(1, most - 1);
        for (tap, &(ms, gain)) in self.taps.iter_mut().zip(&space.taps) {
            *tap = (words(ms, LINE), gain);
        }
        self.predelay = if space.predelay > 0.0 { words(space.predelay * 1000.0, LINE) } else { 0 };
        for ((len, feedback), ms) in self.comb_len.iter_mut().zip(&mut self.feedback).zip(COMB_MS) {
            *len = words(ms * space.size, LINE);
            // −60 dB after rt60 seconds is 10^(−3) spread over rt60·fs/len
            // round trips.
            *feedback = (-6.907_755 * *len as f64 / (fs * space.rt60.max(0.01))).exp();
        }
        self.damp = 1.0 - (-std::f64::consts::TAU * space.damp / fs).exp();
        self.diffuse_len = words(DIFFUSE_MS, DIFFUSER);
        self.early_gain = space.early;
        self.tail_gain = space.tail;
        self.lp = [0.0; 4];
        self.written = 0;
    }

    /// One word of dry signal in, the room's share of it out — wet only, so
    /// the caller decides what the dry is.
    pub(crate) fn tick(&mut self, x: f64) -> f64 {
        self.early.write(x);
        self.written += 1;
        let n = self.written;
        let early: f64 = self.taps.iter().map(|&(d, g)| g * self.early.read(d, n)).sum();
        let feed = if self.predelay > 0 { self.early.read(self.predelay, n) } else { x };
        // The combs and the diffuser are read before this word is written to
        // them, so their latest word is one older and a delay of D is D − 1
        // back from it.
        let before = n - 1;
        let mut sum = 0.0;
        for k in 0..4 {
            let y = self.combs[k].read(self.comb_len[k] - 1, before);
            self.lp[k] += self.damp * (y - self.lp[k]);
            self.combs[k].write(feed + self.feedback[k] * self.lp[k]);
            sum += y;
        }
        // Schroeder all-pass: v = in + g·v[n−D], out = v[n−D] − g·v.
        let delayed = self.diffuser.read(self.diffuse_len - 1, before);
        let v = sum * 0.25 + DIFFUSE_GAIN * delayed;
        self.diffuser.write(v);
        let tail = delayed - DIFFUSE_GAIN * v;
        early * self.early_gain + tail * self.tail_gain
    }
}
