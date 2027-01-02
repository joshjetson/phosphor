//! What a stretch of the mix looks like, for the scope: its spectrum in
//! bands spaced by octave, and its stereo picture — how alike the two
//! sides are, how wide, which way it leans.
//!
//! Screen work, never the audio thread's: the plan and every buffer are
//! made once, when the scope opens, so a reading allocates nothing.

use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Samples a spectrum is read from: 43 ms at 48 kHz, fine enough to part
/// a kick from a bass line.
pub const FFT_LEN: usize = 2048;

/// Bands from [`LOW_HZ`] to [`HIGH_HZ`], spaced evenly by octave: nine
/// octaves in 64, a little finer than a sixth of an octave each.
pub const BANDS: usize = 64;

/// The bottom of the picture, where a kick's weight starts.
pub const LOW_HZ: f32 = 30.0;

/// The top of the picture: past it is air no mix decision is made in.
pub const HIGH_HZ: f32 = 16_000.0;

/// The quietest level drawn, in dBFS: a reading of 0 is this or quieter.
pub const FLOOR_DB: f32 = -72.0;

/// The centre frequency of the scope's band `band`.
#[must_use]
pub fn band_hz(band: usize) -> f32 {
    band_centre(band, BANDS, (LOW_HZ, HIGH_HZ))
}

/// The centre frequency of band `band` of `bands` spaced evenly by octave
/// across `range`, low to high.
#[must_use]
pub fn band_centre(band: usize, bands: usize, (low_hz, high_hz): (f32, f32)) -> f32 {
    let t = (band as f32 + 0.5) / bands.max(1) as f32;
    low_hz * (high_hz / low_hz).powf(t)
}

/// Where `hz` falls across the bands, from 0 at [`LOW_HZ`] to 1 at
/// [`HIGH_HZ`]: what a frequency label is placed by.
#[must_use]
pub fn position_of(hz: f32) -> f32 {
    ((hz / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln()).clamp(0.0, 1.0)
}

/// The level [`Spectrum::read_db`] gives silence: far under anything drawn.
pub const SILENT_DB: f32 = -200.0;

/// The spectrum reader: a forward FFT under a Hann window, read into bands
/// spaced evenly by octave. The scope's is [`FFT_LEN`] long over [`BANDS`]
/// bands from [`LOW_HZ`] to [`HIGH_HZ`]; an effect's analyser asks for its
/// own with [`Spectrum::with`].
pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Box<[f32]>,
    buf: Box<[Complex<f32>]>,
    scratch: Box<[Complex<f32>]>,
    /// Each band's centre, in bins.
    centres: Box<[f32]>,
}

impl Spectrum {
    /// The scope's reader, for audio at `sample_rate`.
    #[must_use]
    pub fn new(sample_rate: u32) -> Self {
        Self::with(sample_rate, FFT_LEN, (LOW_HZ, HIGH_HZ), BANDS)
    }

    /// A reader of `len` samples for audio at `sample_rate`, into `bands`
    /// bands spaced evenly by octave across `range`: band `b` is the
    /// stretch from `b / bands` to `(b + 1) / bands` of the way across it,
    /// read at its middle — [`band_centre`].
    #[must_use]
    pub fn with(sample_rate: u32, len: usize, range: (f32, f32), bands: usize) -> Self {
        let len = len.max(2);
        let fft = FftPlanner::new().plan_fft_forward(len);
        let scratch = vec![Complex::default(); fft.get_inplace_scratch_len()].into_boxed_slice();
        let window = (0..len).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos()).collect();
        let bin_hz = sample_rate.max(1) as f32 / len as f32;
        Self {
            fft,
            window,
            buf: vec![Complex::default(); len].into_boxed_slice(),
            scratch,
            centres: (0..bands).map(|b| band_centre(b, bands, range) / bin_hz).collect(),
        }
    }

    /// How many samples a reading takes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Whether a reading takes no samples: never, a reader is two or more.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Read `samples` — [`Spectrum::len`] of them, oldest first; fewer are
    /// padded with silence — into `out`: each band's level from 0 at
    /// [`FLOOR_DB`] to 1 at full scale.
    pub fn read(&mut self, samples: impl Iterator<Item = f32>, out: &mut [f32]) {
        self.read_db(samples, out);
        for slot in out.iter_mut() {
            *slot = ((*slot - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
        }
    }

    /// [`Spectrum::read`] in dBFS: a full-scale sine reads 0 in its band,
    /// silence [`SILENT_DB`]. A band is the loudest bin between its
    /// neighbours' centres, or — low down, where bands are narrower than a
    /// bin — the level at its centre read between the two bins either
    /// side, so the bottom octaves are a slope rather than steps.
    pub fn read_db(&mut self, samples: impl Iterator<Item = f32>, out: &mut [f32]) {
        self.buf.fill(Complex::default());
        for ((slot, s), w) in self.buf.iter_mut().zip(samples).zip(self.window.iter()) {
            slot.re = s * w;
        }
        self.fft.process_with_scratch(&mut self.buf, &mut self.scratch);
        // A full-scale sine under a Hann window peaks at N/4.
        let len = self.buf.len();
        let scale = 4.0 / len as f32;
        let half = len / 2;
        let level = |bin: usize| self.buf[bin.min(half)].norm() * scale;
        let last = self.centres.len().min(out.len()).saturating_sub(1);
        for (b, slot) in out.iter_mut().enumerate().take(self.centres.len()) {
            let centre = self.centres[b];
            let lo = if b == 0 { centre } else { (self.centres[b - 1] + centre) / 2.0 };
            let hi = if b == last { centre } else { (centre + self.centres[b + 1]) / 2.0 };
            let (a, z) = (lo.ceil() as usize, hi.floor() as usize);
            let amp = if z > a {
                (a..=z).map(level).fold(0.0, f32::max)
            } else {
                let i = centre.floor() as usize;
                let t = centre - i as f32;
                level(i) * (1.0 - t) + level(i + 1) * t
            };
            *slot = if amp > 0.0 { (20.0 * amp.log10()).max(SILENT_DB) } else { SILENT_DB };
        }
    }
}

/// A stretch of stereo, pictured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stereo {
    /// How alike the sides are, −1 to +1: +1 is mono, 0 unrelated, below
    /// 0 a side out of phase — what folds away on a mono speaker.
    pub correlation: f32,
    /// The side's share of the whole, 0 to 1: 0 is mono.
    pub width: f32,
    /// Left over right, in dB: positive leans left.
    pub balance_db: f32,
}

/// The picture of `frames`, interleaved left and right — or `None` for
/// silence, which has no picture.
#[must_use]
pub fn stereo(frames: &[f32]) -> Option<Stereo> {
    let (mut ll, mut rr, mut lr, mut mm, mut ss) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for &[l, r] in frames.as_chunks::<2>().0 {
        let (l, r) = (f64::from(l), f64::from(r));
        ll += l * l;
        rr += r * r;
        lr += l * r;
        let (m, s) = ((l + r) * 0.5, (l - r) * 0.5);
        mm += m * m;
        ss += s * s;
    }
    // Below -100 dBFS across the stretch is nothing to picture.
    let n = (frames.len() / 2).max(1) as f64;
    if (ll + rr) / n < 1e-10 {
        return None;
    }
    let correlation = if ll > 0.0 && rr > 0.0 { lr / (ll * rr).sqrt() } else { 0.0 };
    let (m, s) = (mm.sqrt(), ss.sqrt());
    let balance_db = 10.0 * ((ll + 1e-20) / (rr + 1e-20)).log10();
    Some(Stereo {
        correlation: correlation.clamp(-1.0, 1.0) as f32,
        width: (s / (m + s).max(1e-20)) as f32,
        balance_db: balance_db.clamp(-60.0, 60.0) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, amp: f32) -> impl Iterator<Item = f32> {
        (0..FFT_LEN).map(move |i| amp * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin())
    }

    /// A full-scale 1 kHz sine reads near the top in the band holding
    /// 1 kHz, and far down an octave and a half away.
    #[test]
    fn a_sine_lights_its_own_band() {
        let mut spectrum = Spectrum::new(48_000);
        let mut out = [0.0; BANDS];
        spectrum.read(sine(1_000.0, 1.0), &mut out);
        let band = (position_of(1_000.0) * BANDS as f32) as usize;
        assert!(out[band] > 0.9, "1 kHz read {} in its band", out[band]);
        let far = (position_of(3_000.0) * BANDS as f32) as usize;
        assert!(out[far] < out[band] - 0.3, "3 kHz read {} beside {}", out[far], out[band]);
    }

    /// Silence reads the floor everywhere, and has no stereo picture.
    #[test]
    fn silence_reads_nothing() {
        let mut spectrum = Spectrum::new(44_100);
        let mut out = [1.0; BANDS];
        spectrum.read(std::iter::repeat_n(0.0, FFT_LEN), &mut out);
        assert!(out.iter().all(|&b| b == 0.0));
        assert!(stereo(&[0.0; 64]).is_none());
    }

    /// Mono is correlation 1 and width 0; one side flipped is −1; one
    /// side louder leans that way.
    #[test]
    fn the_stereo_picture_reads_mono_phase_and_lean() {
        let mono: Vec<f32> = sine(440.0, 0.5).flat_map(|s| [s, s]).collect();
        let m = stereo(&mono).unwrap();
        assert!((m.correlation - 1.0).abs() < 1e-4 && m.width < 1e-4 && m.balance_db.abs() < 1e-3);
        let flipped: Vec<f32> = sine(440.0, 0.5).flat_map(|s| [s, -s]).collect();
        assert!(stereo(&flipped).unwrap().correlation < -0.99);
        let left: Vec<f32> = sine(440.0, 0.5).flat_map(|s| [s, s * 0.5]).collect();
        assert!((stereo(&left).unwrap().balance_db - 6.02).abs() < 0.05);
    }
}
