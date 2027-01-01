//! The Leslie 122: an amplifier, a crossover, a rotating horn for the
//! treble and a rotating drum for the bass, and the microphones that hear
//! them go round.
//!
//! V (Leslie 122 manual): a 40-watt tube amplifier (6550 output tubes,
//! HammondWiki); the crossover at 800 Hz, above it a compression driver
//! into the horn, below it a 15-inch woofer into the drum. E: the
//! crossover's slope (the passive network's order was not found; a
//! fourth-order Linkwitz-Riley, which sums flat) and how hard the amplifier
//! is pushed.
//!
//! Self-contained, with its own small block of controls, so a rotary-speaker
//! effect for any track can be made from it later without a second copy.

pub(crate) mod cabinet;
pub(crate) mod motor;
pub(crate) mod rotor;

pub(crate) use motor::Speed;

use crate::delay_line::Line;
use crate::filter::{Svf, SvfCoeffs};
use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::level::{db_to_gain, tanh_bounded};

use cabinet::*;
use motor::Motor;
use rotor::{beam, path, Mic, Rotor, SOUND};

/// The crossover (V).
const CROSSOVER_HZ: f64 = 800.0;

/// How hard the amplifier is driven at the console's level: a little, so a
/// triad's peaks lose a quarter of a decibel and a full two-handed chord's
/// two and a half — it thickens before the speaker turns it (E).
const AMP_DRIVE: f64 = 0.5;

/// The Leslie's own controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Settings {
    pub speed: Speed,
    /// Out of the circuit: a plain speaker.
    pub bypass: bool,
    /// The horn against the drum, in decibels.
    pub horn_db: f64,
    /// The motors' time constants, as a multiple.
    pub ramp: f64,
    /// The angle between the two horn microphones, in radians: π either
    /// side of the horn, 0 one microphone.
    pub spread: f64,
}

/// A fourth-order Linkwitz-Riley crossover: two Butterworth sections each
/// way, so the two halves add back to the input's level at every
/// frequency.
pub(crate) struct Crossover {
    coeffs: SvfCoeffs,
    low: [Svf; 2],
    high: [Svf; 2],
}

impl Crossover {
    pub(crate) fn new(sample_rate: f64) -> Self {
        Self {
            coeffs: SvfCoeffs::new(CROSSOVER_HZ, std::f64::consts::FRAC_1_SQRT_2, sample_rate),
            low: [Svf::new(); 2],
            high: [Svf::new(); 2],
        }
    }

    /// The input's (bass, treble).
    #[inline]
    pub(crate) fn split(&mut self, x: f64) -> (f64, f64) {
        let c = self.coeffs;
        let first = self.low[0].tick_with(x, c).0;
        self.low[0].let_go(x);
        let low = self.low[1].tick_with(first, c).0;
        self.low[1].let_go(first);
        let first = self.high[0].tick_with(x, c).2;
        self.high[0].let_go(x);
        let high = self.high[1].tick_with(first, c).2;
        self.high[1].let_go(first);
        (low, high)
    }
}

pub(crate) struct Leslie {
    sample_rate: f64,
    crossover: Crossover,
    horn_line: Line,
    drum_line: Line,
    horn_motor: Motor,
    drum_motor: Motor,
    horn: Rotor,
    drum: Rotor,
    /// Each rotor's turn this sample, and how much that grows a sample
    /// while a motor is changing speed.
    horn_turn: (f64, f64),
    drum_turn: (f64, f64),
    /// The two microphones, and each one's images in the two walls.
    mics: [Mic; 2],
    images: [[Mic; 2]; 2],
    spread: f64,
    horn_tilt: [Tilt; 2],
    drum_throb: [Tilt; 2],
    horn_gain: f64,
    /// How much of the sound is the cabinet's rather than the plain
    /// speaker's: 1 in the circuit, 0 bypassed, and a straight line between
    /// the two when the switch moves, so it never clicks.
    in_circuit: Smoother,
    fade_step: f64,
}

impl Leslie {
    pub(crate) fn new(sample_rate: f64) -> Self {
        let longest = (LONGEST_PATH / SOUND * sample_rate) as usize + 8;
        let mut leslie = Self {
            sample_rate,
            crossover: Crossover::new(sample_rate),
            horn_line: Line::new(longest),
            drum_line: Line::new(longest),
            horn_motor: Motor::HORN,
            drum_motor: Motor::DRUM,
            horn: Rotor::FRONT,
            drum: Rotor::FRONT,
            horn_turn: (0.0, 0.0),
            drum_turn: (0.0, 0.0),
            mics: [Mic::at(0.0); 2],
            images: [[Mic::at(0.0); 2]; 2],
            spread: f64::NAN,
            horn_tilt: [Tilt::new(HORN_TILT, sample_rate); 2],
            drum_throb: [Tilt::new(DRUM_THROB, sample_rate); 2],
            horn_gain: 1.0,
            in_circuit: Smoother { value: 1.0, target: 1.0 },
            fade_step: 1.0 / (SMOOTH_SECONDS * sample_rate),
        };
        leslie.place_mics(std::f64::consts::PI);
        leslie
    }

    /// The microphones `spread` apart, either side of the front, and where
    /// each one is seen in the walls.
    fn place_mics(&mut self, spread: f64) {
        self.spread = spread;
        for (m, side) in [0.5, -0.5].into_iter().enumerate() {
            let at = side * spread;
            self.mics[m] = Mic::at(at);
            for (image, reflection) in self.images[m].iter_mut().zip(&REFLECTIONS) {
                *image = Mic::at(at + reflection.angle);
            }
        }
    }

    /// The controls for a block of `frames`: the motors run on, and each
    /// rotor's speed moves on a straight line across the block.
    pub(crate) fn begin_block(&mut self, settings: Settings, frames: usize) {
        if settings.spread.to_bits() != self.spread.to_bits() {
            self.place_mics(settings.spread);
        }
        self.horn_gain = db_to_gain(settings.horn_db);
        self.in_circuit.target = if settings.bypass { 0.0 } else { 1.0 };
        let seconds = frames as f64 / self.sample_rate;
        let per_turn = |(start, end): (f64, f64)| {
            (start / self.sample_rate, (end - start) / (self.sample_rate * frames.max(1) as f64))
        };
        self.horn_turn = per_turn(self.horn_motor.run(settings.speed, seconds, settings.ramp));
        self.drum_turn = per_turn(self.drum_motor.run(settings.speed, seconds, settings.ramp));
        self.horn.true_up();
        self.drum.true_up();
    }

    /// Back to the start: the lines empty, both rotors facing the front and
    /// already turning at the settings' speed, in or out of the circuit as
    /// they say with no fade.
    pub(crate) fn reset(&mut self, Settings { speed, bypass, .. }: Settings) {
        self.in_circuit.snap(if bypass { 0.0 } else { 1.0 });
        self.horn_line.clear();
        self.drum_line.clear();
        self.crossover = Crossover::new(self.sample_rate);
        self.horn = Rotor::FRONT;
        self.drum = Rotor::FRONT;
        self.horn_motor.settle(speed);
        self.drum_motor.settle(speed);
        self.horn_tilt = [Tilt::new(HORN_TILT, self.sample_rate); 2];
        self.drum_throb = [Tilt::new(DRUM_THROB, self.sample_rate); 2];
    }

    /// A delay of `metres` of air, in samples.
    /// Whether the cabinet is empty — its crossover, its two lines of air
    /// and its tone filters: silence in is silence out, however the rotors
    /// turn.
    pub(crate) fn is_silent(&self) -> bool {
        let c = &self.crossover;
        c.low.iter().chain(&c.high).all(Svf::is_silent)
            && self.horn_line.is_silent()
            && self.drum_line.is_silent()
            && self.horn_tilt.iter().chain(&self.drum_throb).all(Tilt::is_silent)
    }

    /// `frames` samples of silence: the rotors turn and the bypass fades
    /// on exactly as [`Self::play`] moves them.
    pub(crate) fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.turn();
            self.in_circuit.advance_linear(self.fade_step);
        }
    }

    /// One sample of both rotors.
    #[inline]
    fn turn(&mut self) {
        self.horn.turn(self.horn_turn.0);
        self.drum.turn(self.drum_turn.0);
        self.horn_turn.0 += self.horn_turn.1;
        self.drum_turn.0 += self.drum_turn.1;
    }

    #[inline]
    fn delay(&self, metres: f64) -> f64 {
        metres / SOUND * self.sample_rate
    }

    /// One sample in, the two microphones out.
    #[inline]
    pub(crate) fn play(&mut self, x: f32) -> (f32, f32) {
        self.turn();
        // The lines are written bypassed too, so a cabinet switched back in
        // plays what was just played rather than what was left in it.
        let driven = tanh_bounded(AMP_DRIVE * f64::from(x)) / AMP_DRIVE;
        let (bass, treble) = self.crossover.split(driven);
        self.horn_line.write(treble);
        self.drum_line.write(bass);
        let share = self.in_circuit.advance_linear(self.fade_step);
        if share == 0.0 {
            return (x, x);
        }
        let base = BASE_LEAK * self.horn_line.tap_cubic(self.delay(MIC_DISTANCE));
        let mut out = [0.0; 2];
        for (m, slot) in out.iter_mut().enumerate() {
            let facing = self.horn.facing(self.mics[m]);
            let mouth = self.horn_line.tap_cubic(self.delay(HORN_RADIUS + path(facing, HORN_RADIUS, MIC_DISTANCE)));
            let mut horn = self.horn_tilt[m].play(mouth * beam(facing, HORN_AWAY), facing);
            for (image, reflection) in self.images[m].iter().zip(&REFLECTIONS) {
                let seen = self.horn.facing(*image);
                let metres = HORN_RADIUS + path(seen, HORN_RADIUS, MIC_DISTANCE) + reflection.extra;
                horn += reflection.gain * beam(seen, HORN_AWAY) * self.horn_line.tap_cubic(self.delay(metres));
            }
            let facing = self.drum.facing(self.mics[m]);
            let woofer = self.drum_line.tap_cubic(self.delay(DRUM_RADIUS + path(facing, DRUM_SWING, MIC_DISTANCE)));
            let drum = self.drum_throb[m].play(woofer * beam(facing, DRUM_AWAY), facing);
            *slot = self.horn_gain * (horn + base) + drum;
        }
        // Linear gains, exact at both ends: all cabinet in the circuit, all
        // speaker bypassed.
        let dry = f64::from(x) * (1.0 - share);
        ((out[0] * share + dry) as f32, (out[1] * share + dry) as f32)
    }
}
