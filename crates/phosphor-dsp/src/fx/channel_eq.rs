//! The channel EQ: the three tone knobs on every mixer strip — HIGH, MID
//! and LOW, as a console or a DJ mixer has them — with a swept mid, a
//! low-cut switch and an EQ IN button.
//!
//! It is not a second equaliser. It is [`ParametricEq`] laid out as a
//! console channel's: a low shelf at 80 Hz and a high shelf at 12 kHz (the
//! Mackie and Allen & Heath corners), a bell between them swept from 100 Hz
//! to 8 kHz at a fixed Q of 1 (the "semi-parametric" mid), and the
//! high-pass parked at 80 Hz, 12 dB an octave, as the LC switch. So the
//! matched designs, the smoothing that keeps a turned knob from clicking,
//! the crossfade a switch makes and the denormal guard are the insert EQ's
//! own, tested there, and nothing here can drift from them.
//!
//! # Flat is not run at all
//!
//! Every strip of every song has one, and nearly all of them are flat. A
//! flat channel EQ — every gain at 0 dB and the low cut off, or the EQ
//! switched out — once it has settled is *asleep*: [`ChannelEq::process`]
//! returns without touching the buffer. That is what keeps a song nobody
//! has turned an EQ on bit-identical to one from before the EQ existed, and
//! what keeps its cost on a Raspberry Pi to one test a strip a block.
//!
//! Waking is clean: the EQ wakes into the flat settings it slept at, its
//! history cleared, and only then are the new settings set — so it ramps
//! from a wire to the new curve through its own smoother, exactly as if it
//! had been running all along. Going to sleep is the same in reverse: the
//! knobs back at zero ramp the curve flat, and once it is a wire, it stops.
//!
//! Real-time safe: setting and processing allocate nothing; the
//! coefficients are designed once a control block while a knob moves.

use super::eq::{BandType, ParametricEq, Slope, BAND_COUNT};

/// The low shelf's corner, in Hz.
pub const LOW_HZ: f64 = 80.0;
/// The high shelf's corner, in Hz.
pub const HIGH_HZ: f64 = 12_000.0;
/// The low cut's corner, in Hz: rumble out, a kick's body kept.
pub const LOW_CUT_HZ: f64 = 80.0;
/// The mid's sweep, and where it starts.
pub const MID_MIN_HZ: f32 = 100.0;
pub const MID_MAX_HZ: f32 = 8_000.0;
pub const MID_DEFAULT_HZ: f32 = 1_000.0;
/// The mid's width: an octave and a third or so, wide enough to be musical
/// and narrow enough to find a boxy note.
pub const MID_Q: f64 = 1.0;
/// How far each knob turns, either way, in dB.
pub const GAIN_RANGE_DB: f32 = 15.0;

/// Which band of the parametric EQ plays which part.
const CUT: usize = 0;
const LOW: usize = 1;
const MID: usize = 2;
const HIGH: usize = 6;

/// One strip's channel EQ, as the player set it. Plain data: what the
/// front end keeps, saves, undoes and sends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqSettings {
    /// EQ IN: off, the knobs keep their places and nothing is heard of them
    /// — the console's A/B.
    pub on: bool,
    /// The 80 Hz low cut.
    pub low_cut: bool,
    pub low_db: f32,
    pub mid_db: f32,
    pub mid_hz: f32,
    pub high_db: f32,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self::FLAT
    }
}

impl EqSettings {
    /// Where every strip starts: in, every knob at its centre, no cut.
    pub const FLAT: Self =
        Self { on: true, low_cut: false, low_db: 0.0, mid_db: 0.0, mid_hz: MID_DEFAULT_HZ, high_db: 0.0 };

    /// Whether it changes nothing: switched out, or in with every knob at
    /// 0 dB and the cut off. (The mid's frequency is no change on its own.)
    #[must_use]
    pub fn is_flat(&self) -> bool {
        !self.on || (!self.low_cut && self.low_db == 0.0 && self.mid_db == 0.0 && self.high_db == 0.0)
    }

    /// The same settings with every number inside its range, and a NaN —
    /// which a corrupt file or an arithmetic slip could hand in — at its
    /// centre.
    #[must_use]
    pub fn clamped(self) -> Self {
        let gain = |db: f32| if db.is_finite() { db.clamp(-GAIN_RANGE_DB, GAIN_RANGE_DB) } else { 0.0 };
        let hz = if self.mid_hz.is_finite() { self.mid_hz.clamp(MID_MIN_HZ, MID_MAX_HZ) } else { MID_DEFAULT_HZ };
        Self { low_db: gain(self.low_db), mid_db: gain(self.mid_db), mid_hz: hz, high_db: gain(self.high_db), ..self }
    }
}

/// A strip's channel EQ on the audio thread.
#[derive(Clone, Debug)]
pub struct ChannelEq {
    eq: ParametricEq,
    settings: EqSettings,
    /// Settled flat: `process` touches nothing. See the module notes.
    asleep: bool,
}

impl ChannelEq {
    /// A flat channel EQ at `sample_rate`, asleep. Built off the audio
    /// thread with the strip.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let mut eq = ParametricEq::new(sample_rate);
        eq.set_band_type(CUT, BandType::HighPass);
        eq.set_band_freq_hz(CUT, LOW_CUT_HZ);
        eq.set_band_slope(CUT, Slope::Db12);
        eq.set_band_enabled(CUT, false);
        eq.set_band_type(LOW, BandType::LowShelf);
        eq.set_band_freq_hz(LOW, LOW_HZ);
        eq.set_band_type(MID, BandType::Bell);
        eq.set_band_freq_hz(MID, f64::from(MID_DEFAULT_HZ));
        eq.set_band_q(MID, MID_Q);
        eq.set_band_type(HIGH, BandType::HighShelf);
        eq.set_band_freq_hz(HIGH, HIGH_HZ);
        for band in 0..BAND_COUNT {
            if ![CUT, LOW, MID, HIGH].contains(&band) {
                eq.set_band_enabled(band, false);
            }
        }
        // Settled at once: nothing to fade from on a strip being built.
        eq.reset();
        Self { eq, settings: EqSettings::FLAT, asleep: true }
    }

    /// The settings it was last given.
    #[must_use]
    pub fn settings(&self) -> EqSettings {
        self.settings
    }

    /// Whether it is asleep: flat, settled, and costing nothing.
    #[must_use]
    pub fn is_asleep(&self) -> bool {
        self.asleep
    }

    /// New settings, smoothed into: a knob turned, a switch thrown, a song
    /// opened. Waking first if it was asleep and they are not flat.
    pub fn set(&mut self, settings: EqSettings) {
        let settings = settings.clamped();
        if self.asleep && !settings.is_flat() {
            // The history it slept through is stale: start from silence at
            // the flat curve it slept at, which is a wire, so the first
            // sample out is the sample in.
            self.eq.reset();
            self.asleep = false;
        }
        self.settings = settings;
        // Switched out is the flat curve, faded to as a knob is turned.
        let live = if settings.on { settings } else { EqSettings { low_cut: false, low_db: 0.0, mid_db: 0.0, high_db: 0.0, ..settings } };
        self.eq.set_band_enabled(CUT, live.low_cut);
        self.eq.set_band_gain_db(LOW, f64::from(live.low_db));
        self.eq.set_band_gain_db(MID, f64::from(live.mid_db));
        self.eq.set_band_freq_hz(MID, f64::from(live.mid_hz));
        self.eq.set_band_gain_db(HIGH, f64::from(live.high_db));
    }

    /// Filter a stereo block in place — or, asleep, leave it exactly as it
    /// is. Falls asleep once flat settings have settled into a wire.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.asleep {
            return;
        }
        self.eq.process(left, right);
        self.settle();
    }

    /// Whether a block of silence would come out as silence and change
    /// nothing but the glides: asleep, or every filter empty.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.asleep || self.eq.is_silent()
    }

    /// Stand in for [`Self::process`] over `frames` frames of silence while
    /// [`Self::is_silent`] says so: the glides moved on as the frames would
    /// have moved them, and asleep once they settle flat, as `process`
    /// falls asleep.
    pub fn rest(&mut self, frames: usize) {
        if self.asleep {
            return;
        }
        self.eq.rest(frames);
        self.settle();
    }

    /// Fall asleep once flat settings have settled into a wire.
    fn settle(&mut self) {
        if self.settings.is_flat() && self.eq.is_identity() {
            self.asleep = true;
        }
    }

    /// The curve as it is now, in dB at `freq_hz` — what the tests measure
    /// against, and what a picture of it would draw.
    #[must_use]
    pub fn response_db(&self, freq_hz: f64) -> f64 {
        self.eq.response_db(freq_hz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 48_000.0;

    fn sine(hz: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (0.25 * (2.0 * std::f64::consts::PI * hz * i as f64 / FS).sin()) as f32).collect()
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / x.len() as f64).sqrt()
    }

    /// The gain a settled EQ gives a sine at `hz`, measured, in dB.
    fn measured(settings: EqSettings, hz: f64) -> f64 {
        let mut eq = ChannelEq::new(FS);
        eq.set(settings);
        // Settle the smoothers and the filter on the tone, then measure.
        let n = (FS * 0.5) as usize;
        let input = sine(hz, n * 2);
        let (mut l, mut r) = (input.clone(), input.clone());
        eq.process(&mut l, &mut r);
        20.0 * (rms(&l[n..]) / rms(&input[n..])).log10()
    }

    /// Each knob lifts and cuts where it says, by what it says: the shelves
    /// well past their corners, the mid at its centre, within a quarter of
    /// a decibel, and the other bands leave each other alone.
    #[test]
    fn each_knob_works_where_it_says() {
        let flat = EqSettings::FLAT;
        let low = EqSettings { low_db: 12.0, ..flat };
        assert!((measured(low, 20.0) - 12.0).abs() < 0.5, "{}", measured(low, 20.0));
        assert!(measured(low, 5_000.0).abs() < 0.25);
        // A shelf is half its gain at its corner; the high one's corner is
        // close enough to the top that 20 kHz is most of the way, not all.
        let high = EqSettings { high_db: -12.0, ..flat };
        assert!((measured(high, HIGH_HZ) + 6.0).abs() < 1.0, "{}", measured(high, HIGH_HZ));
        assert!(measured(high, 20_000.0) < -9.0, "{}", measured(high, 20_000.0));
        assert!(measured(high, 200.0).abs() < 0.25);
        assert!((measured(low, LOW_HZ) - 6.0).abs() < 1.0, "{}", measured(low, LOW_HZ));
        let mid = EqSettings { mid_db: 9.0, mid_hz: 2_000.0, ..flat };
        assert!((measured(mid, 2_000.0) - 9.0).abs() < 0.25, "{}", measured(mid, 2_000.0));
        assert!(measured(mid, 40.0).abs() < 0.5);
        // The curve the EQ reports agrees with what it does.
        let mut eq = ChannelEq::new(FS);
        eq.set(mid);
        let mut quiet = vec![0.0f32; FS as usize];
        let mut also = quiet.clone();
        eq.process(&mut quiet, &mut also);
        assert!((eq.response_db(2_000.0) - 9.0).abs() < 0.05);
    }

    /// The low cut takes the rumble and keeps the music.
    #[test]
    fn the_low_cut_cuts_lows() {
        let cut = EqSettings { low_cut: true, ..EqSettings::FLAT };
        assert!(measured(cut, 20.0) < -18.0, "{}", measured(cut, 20.0));
        assert!(measured(cut, 1_000.0).abs() < 0.1);
    }

    /// **Flat is the very same samples.** A new EQ, one switched out with
    /// its knobs turned, and one turned and brought back to zero, all leave
    /// a block untouched, bit for bit, once settled.
    #[test]
    fn flat_is_bit_identical() {
        let input = sine(440.0, 4_096);
        let mut eq = ChannelEq::new(FS);
        let (mut l, mut r) = (input.clone(), input.clone());
        eq.process(&mut l, &mut r);
        assert_eq!(l, input, "a new EQ changed the sound");
        assert!(eq.is_asleep());

        let mut out = ChannelEq::new(FS);
        out.set(EqSettings { on: false, low_db: 9.0, high_db: -6.0, low_cut: true, ..EqSettings::FLAT });
        let (mut l, mut r) = (input.clone(), input.clone());
        out.process(&mut l, &mut r);
        assert_eq!(l, input, "an EQ switched out changed the sound");

        let mut back = ChannelEq::new(FS);
        back.set(EqSettings { mid_db: 6.0, ..EqSettings::FLAT });
        let mut burn = sine(440.0, 48_000);
        let mut burn_r = burn.clone();
        back.process(&mut burn, &mut burn_r);
        back.set(EqSettings::FLAT);
        let mut settle = sine(440.0, 48_000);
        let mut settle_r = settle.clone();
        back.process(&mut settle, &mut settle_r);
        assert!(back.is_asleep(), "turned back to zero, the EQ never slept");
        let (mut l, mut r) = (input.clone(), input.clone());
        back.process(&mut l, &mut r);
        assert_eq!(l, input, "back at zero the EQ still changed the sound");
        assert_eq!(r, input);
    }

    /// **No click when a knob turns.** A full-scale jump of the high shelf,
    /// a sweep of the mid across its range, and EQ IN thrown on a loud tone:
    /// no sample-to-sample step is ever much bigger than the tone's own.
    #[test]
    fn turning_never_clicks() {
        let tone = 300.0;
        let biggest_step = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        // The largest step the tone alone has, lifted by the most any knob
        // can lift it: what a smooth move may reach and a click overshoots.
        let own = biggest_step(&sine(tone, 4_096)) * 10f32.powf(GAIN_RANGE_DB / 20.0);
        let mut eq = ChannelEq::new(FS);
        let moves = [
            EqSettings { high_db: 15.0, low_db: -15.0, ..EqSettings::FLAT },
            EqSettings { high_db: -15.0, low_db: 15.0, mid_db: 15.0, mid_hz: 100.0, ..EqSettings::FLAT },
            EqSettings { mid_db: 15.0, mid_hz: 8_000.0, ..EqSettings::FLAT },
            EqSettings { on: false, mid_db: 15.0, ..EqSettings::FLAT },
            EqSettings { low_cut: true, mid_db: -15.0, ..EqSettings::FLAT },
            EqSettings::FLAT,
        ];
        let mut signal = sine(tone, 4_800 * (moves.len() + 1));
        let mut right = signal.clone();
        for (i, chunk) in signal.chunks_mut(4_800).zip(right.chunks_mut(4_800)).enumerate() {
            if let Some(m) = moves.get(i) {
                eq.set(*m);
            }
            eq.process(chunk.0, chunk.1);
        }
        assert!(biggest_step(&signal) <= own * 1.05, "a move clicked: {} against {own}", biggest_step(&signal));
        assert!(signal.iter().all(|s| s.is_finite()));
    }

    /// A NaN or a number past the travel is put back in range, never sent
    /// on into the filters.
    #[test]
    fn nonsense_is_clamped() {
        let wild = EqSettings { low_db: f32::NAN, mid_db: 99.0, mid_hz: -4.0, high_db: f32::INFINITY, ..EqSettings::FLAT };
        let c = wild.clamped();
        assert_eq!((c.low_db, c.mid_db, c.mid_hz, c.high_db), (0.0, GAIN_RANGE_DB, MID_MIN_HZ, 0.0));
        let mut eq = ChannelEq::new(FS);
        eq.set(wild);
        let mut l = sine(100.0, 2_048);
        let mut r = l.clone();
        eq.process(&mut l, &mut r);
        assert!(l.iter().all(|s| s.is_finite()));
    }
}
