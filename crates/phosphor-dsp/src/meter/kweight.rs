//! Loudness the way BS.1770 hears it: K-weighting, and the last three
//! seconds of it summed in 100 ms quarters.
//!
//! The one copy, shared by the loudness meter (which keeps every block for
//! its integrated reading) and by the limiter's matched listening (which
//! needs only the newest seconds, and so must allocate nothing: a fixed
//! ring of quarters is all this holds).

/// One second-order section, transposed direct form II.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    pub(crate) fn run(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// The two stages of ITU-R BS.1770's K-weighting at `rate`: a high shelf
/// that models the head, and a high-pass that discounts the lows the ear
/// barely hears as loudness.
///
/// The standard publishes coefficients for 48 kHz only. These are the
/// analogue prototypes behind them, mapped to any rate by the bilinear
/// transform — at 48 kHz they reproduce the published values.
pub(crate) fn k_weighting(rate: f64) -> [Biquad; 2] {
    let shelf = {
        let f0 = 1_681.974_450_955_533;
        let gain_db = 3.999_843_853_973_347;
        let q = 0.707_175_236_955_419_6;
        let k = (std::f64::consts::PI * f0 / rate).tan();
        let vh = 10f64.powf(gain_db / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Biquad {
            b0: (vh + vb * k / q + k * k) / a0,
            b1: 2.0 * (k * k - vh) / a0,
            b2: (vh - vb * k / q + k * k) / a0,
            a1: 2.0 * (k * k - 1.0) / a0,
            a2: (1.0 - k / q + k * k) / a0,
            ..Biquad::default()
        }
    };
    let high_pass = {
        let f0 = 38.135_470_876_024_44;
        let q = 0.500_327_037_323_877_3;
        let k = (std::f64::consts::PI * f0 / rate).tan();
        let a0 = 1.0 + k / q + k * k;
        Biquad {
            b0: 1.0,
            b1: -2.0,
            b2: 1.0,
            a1: 2.0 * (k * k - 1.0) / a0,
            a2: (1.0 - k / q + k * k) / a0,
            ..Biquad::default()
        }
    };
    [shelf, high_pass]
}

/// Quarters in the 400 ms block, and in the 3 s short-term window.
pub(crate) const BLOCK_QUARTERS: usize = 4;
pub(crate) const SHORT_QUARTERS: usize = 30;

/// Blocks under this are silence (BS.1770-4's absolute gate).
pub(crate) const ABSOLUTE_GATE_LUFS: f64 = -70.0;

/// A mean K-weighted energy in LUFS.
pub(crate) fn lufs_of(energy: f64) -> f64 {
    -0.691 + 10.0 * energy.log10()
}

/// A stereo stream K-weighted and summed in 100 ms quarters, the newest
/// thirty kept: constant work a frame, nothing allocated.
#[derive(Debug, Clone)]
pub(crate) struct Quarters {
    filters: [[Biquad; 2]; 2],
    /// Frames in one 100 ms quarter.
    quarter_frames: u64,
    /// The quarter being summed: weighted energy, and frames in it so far.
    energy: f64,
    frames: u64,
    /// The last thirty quarters' energies — three seconds, the short-term
    /// window — oldest first. The newest four are the 400 ms block.
    quarters: [f64; SHORT_QUARTERS],
    filled: usize,
}

impl Quarters {
    pub(crate) fn new(sample_rate: u32) -> Self {
        let rate = f64::from(sample_rate.max(1));
        let k = k_weighting(rate);
        Self {
            filters: [k, k],
            quarter_frames: (rate / 10.0).round().max(1.0) as u64,
            energy: 0.0,
            frames: 0,
            quarters: [0.0; SHORT_QUARTERS],
            filled: 0,
        }
    }

    /// One frame. Answers whether it closed a quarter.
    #[inline]
    pub(crate) fn feed(&mut self, left: f32, right: f32) -> bool {
        let mut sum = 0.0;
        for (channel, sample) in [left, right].into_iter().enumerate() {
            let [shelf, high_pass] = &mut self.filters[channel];
            let weighted = high_pass.run(shelf.run(f64::from(sample)));
            sum += weighted * weighted;
        }
        self.energy += sum;
        self.frames += 1;
        if self.frames == self.quarter_frames {
            self.close();
            return true;
        }
        false
    }

    fn close(&mut self) {
        let mean = self.energy / self.frames as f64;
        self.energy = 0.0;
        self.frames = 0;
        self.quarters.rotate_left(1);
        self.quarters[SHORT_QUARTERS - 1] = mean;
        self.filled = (self.filled + 1).min(SHORT_QUARTERS);
    }

    /// The mean energy of the newest `quarters`, once that many are in.
    /// Summed oldest first, as the blocks always were.
    pub(crate) fn window(&self, quarters: usize) -> Option<f64> {
        (self.filled >= quarters)
            .then(|| self.quarters[SHORT_QUARTERS - quarters..].iter().sum::<f64>() / quarters as f64)
    }

    /// The mean energy of every quarter in so far, up to the short-term
    /// window's thirty: a reading that starts a tenth of a second in rather
    /// than three seconds in.
    pub(crate) fn so_far(&self) -> Option<f64> {
        (self.filled > 0).then(|| self.window(self.filled)).flatten()
    }

    /// Back to nothing heard, the filters at rest.
    pub(crate) fn clear(&mut self) {
        for section in self.filters.iter_mut().flatten() {
            (section.z1, section.z2) = (0.0, 0.0);
        }
        self.energy = 0.0;
        self.frames = 0;
        self.quarters = [0.0; SHORT_QUARTERS];
        self.filled = 0;
    }
}
