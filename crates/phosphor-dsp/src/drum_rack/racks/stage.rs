//! The studio the produced kits share — Platinum Era, Platinum Backline and
//! Lo-Fi: each voice's scratch, the small parts their recipes are built
//! from, the bleed of the rest of the recording under a sound, the mastering
//! limiter it leaves by, and the DECAY knob's fade.
//!
//! The parts are deliberately small — a filter with its corner set once, a
//! glide, a band of noise, a burst train — so that each sound's own function
//! is its topology and nothing else. What is shared is the workshop, not the
//! drums.

use super::super::*;
use super::room::Line;
use super::shapes::{fall, under};
use crate::filter::{Svf, SvfCoeffs};
use crate::level::soft_saturate;

/// One sound of a produced kit: its name, its recipe, how hard it is driven
/// into the mastering limiter, and how long it rings.
#[derive(Clone, Copy)]
pub(crate) struct Sound {
    /// What it is, as a producer would file it.
    pub(crate) name: &'static str,
    /// One sample of the sound, `t` seconds in at word rate `fs`.
    pub(crate) play: fn(&mut DrumVoice, f64, f64) -> f64,
    /// Gain into the limiter: how loud it was mastered.
    pub(crate) drive: f64,
    /// Seconds to fall 40 dB from its peak, which DECAY shortens against.
    pub(crate) length: f64,
}

/// Where a sound sits in its kit's mix, as its family sets it: how far
/// under the drum the rest of its recording sits and the lowest that
/// reaches — see [`Studio::bleed`] — the family's gain on a sound limited
/// to full scale, and whether it is a tuned instrument.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) bleed: f64,
    pub(crate) floor: f64,
    pub(crate) mix: f64,
    /// A tuned family — an 808, a bell — keeps every take at its pitch: a
    /// take's small change of speed is a change of feel on a drum and a
    /// note out of tune on a bass line.
    pub(crate) pitched: bool,
}

/// A produced kit's families, each one an unbroken run of keys: what the
/// kit's layout says about each, from which a note finds its sound.
pub(crate) trait Runs: Copy + 'static {
    /// Every family, in the order their runs go up the keyboard.
    fn all() -> &'static [Self];
    /// What the family is called, in a file name or a listing.
    fn label(self) -> &'static str;
    /// The family's sounds, tightest first.
    fn run(self) -> &'static [Sound];
    /// The key its run starts on.
    fn start(self) -> u8;
    /// The panel strip it plays from.
    fn panel(self) -> Instrument;
    /// Its place in the kit's mix.
    fn place(self) -> Place;
}

/// The sound a note plays, as its family and its place in the family's run,
/// or `None` for a silent note. One comparison a family at most, whatever
/// the note.
pub(crate) fn pad<F: Runs>(note: u8) -> Option<(F, usize)> {
    let family = *F::all().iter().rev().find(|f| note >= f.start())?;
    let k = usize::from(note - family.start());
    (k < family.run().len()).then_some((family, k))
}

/// A kit's sounds as (note, family, number in the family from 1, name), for
/// anything that lists or renders them.
pub(crate) fn listing<F: Runs>() -> impl Iterator<Item = (u8, &'static str, usize, &'static str)> {
    F::all().iter().flat_map(|&family| {
        family.run().iter().enumerate().map(move |(k, s)| (family.start() + k as u8, family.label(), k + 1, s.name))
    })
}

/// The family a panel strip plays, by its label — the first, where two
/// families share a strip. `None` when no family plays from it.
pub(crate) fn strip_label<F: Runs>(strip: Instrument) -> Option<&'static str> {
    F::all().iter().find(|f| f.panel() == strip).map(|f| f.label())
}

/// The note a family's sound called `name` sits on. A short search, for
/// setting a part up, never per sample.
pub(crate) fn note_of<F: Runs>(family: F, name: &str) -> Option<u8> {
    let k = family.run().iter().position(|s| s.name == name)?;
    Some(family.start() + k as u8)
}

/// The panel strip a note is played from. A silent note is reported on the
/// bass drum's, which is live; the rack never strikes one.
pub(crate) fn strip_of<F: Runs>(note: u8) -> Instrument {
    pad::<F>(note).map_or(Instrument::Bd, |(family, _)| family.panel())
}

impl DrumVoice {
    /// One sample of the note this voice is playing on a produced kit laid
    /// out by `F`, or silence for a note the kit leaves silent.
    pub(crate) fn produce_from<F: Runs>(&mut self, sr: f64, c: &Controls) -> f64 {
        let Some((family, k)) = pad::<F>(self.note) else { return 0.0 };
        self.produce(&family.run()[k], family.place(), sr, c)
    }

    /// One sample of a produced kit's `sound`: the take started on the
    /// hit's first sample, the recipe at the take's speed under the strip's
    /// pitch slider, the bleed under it, the mastering limiter and the
    /// panel's DRIVE, DECAY and the family's place in the mix.
    fn produce(&mut self, sound: &Sound, place: Place, sr: f64, c: &Controls) -> f64 {
        if self.noise_counter <= 1 {
            self.studio.start((self.velocity * 127.0).round() as u8, place.pitched);
            self.bank.clear();
        }
        // The pitch slider is a sampler's: the recording plays faster, so
        // pitch and length move together, and so does this take's speed.
        let fs = sr / (c.tune_ratio * self.studio.speed);
        let t = self.studio.n as f64 / fs;
        let x = (sound.play)(self, t, fs);
        let x = self.studio.bleed(x, place.bleed, place.floor, fs);
        self.studio.n += 1;
        // The mastering limiter, then the panel's DRIVE: both bounded by full
        // scale, so the family's mix is the loudest a sound can be.
        let mastered = f64::from(soft_saturate((x * sound.drive) as f32));
        drive_stage(mastered, c.drive * 2.0) * shorten(t, sound.length, c.decay) * self.studio.level * place.mix
    }
}

/// The bleed's own noise, apart from every layer a sound draws.
const BLEED: u64 = 0xb1ee_d000;
/// Which of a grain's draws is its size, apart from whether it lands.
const GRAIN_SIZE: u64 = 0x5_1ce;

/// Fixed-corner filters a sound may use.
const BANDS: usize = 12;
/// Oscillator phases, and free state slots.
const SLOTS: usize = 8;
/// Longest comb or delay a sound may read, in samples: 21 ms at 96 kHz,
/// 43 ms at 48.
const LINE: usize = 2048;

/// One two-pole whose corner is set when the hit starts. `tan` per sample is
/// most of what a moving filter costs, and sixteen voices of a dozen filters
/// each is where that would add up.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Band {
    svf: Svf,
    c: SvfCoeffs,
}

impl Band {
    fn new() -> Self {
        Self { svf: Svf::new(), c: SvfCoeffs::new(1_000.0, 0.707, 48_000.0) }
    }

    /// Set the corner, held under Nyquist, and clear the memory.
    pub(crate) fn set(&mut self, hz: f64, q: f64, fs: f64) {
        self.svf = Svf::new();
        self.c = SvfCoeffs::new(under(hz, fs), q, fs);
    }

    pub(crate) fn lp(&mut self, x: f64) -> f64 {
        self.svf.tick_with(x, self.c).0
    }

    pub(crate) fn bp(&mut self, x: f64) -> f64 {
        self.svf.tick_with(x, self.c).1
    }

    pub(crate) fn hp(&mut self, x: f64) -> f64 {
        self.svf.tick_with(x, self.c).2
    }
}

/// Kellet's three-pole economy filter, which turns white noise pink: −3 dB
/// an octave, the slope of air and of a room rather than of a circuit.
#[derive(Debug, Clone, Copy, Default)]
struct Pink([f64; 3]);

impl Pink {
    fn next(&mut self, w: f64) -> f64 {
        let p = &mut self.0;
        p[0] = 0.997_65 * p[0] + w * 0.099_046;
        p[1] = 0.963 * p[1] + w * 0.296_516;
        p[2] = 0.57 * p[2] + w * 1.052_691;
        (p[0] + p[1] + p[2] + w * 0.1848) * 0.25
    }
}

/// How fast the bleed lets go once the drum has: about as long as a room
/// takes to stop hearing it.
const BLEED_RELEASE: f64 = 0.08;

/// One voice's studio: what a hit needs, kept with the voice and cleared
/// when a hit starts, never allocated on the audio thread.
#[derive(Debug)]
pub(crate) struct Studio {
    /// Samples since the hit, at the recording's own rate.
    pub(crate) n: u64,
    /// This take's seed: every noise in the hit is drawn from it.
    seed: u64,
    /// This take's small departures from the others: a speed and a level,
    /// the way no two strokes of a real drummer are the same.
    pub(crate) speed: f64,
    pub(crate) level: f64,
    pub(crate) phase: [f64; SLOTS],
    pub(crate) band: [Band; BANDS],
    /// Filters whose corner moves with the hit.
    pub(crate) sweep: [Svf; 4],
    /// Free state: envelope followers, burst timers, held values.
    pub(crate) s: [f64; SLOTS],
    /// The sound's own pink noise, and the bleed's.
    pink: Pink,
    room_tone: Pink,
    /// A compressor's follower, for the sounds that run through one.
    comp: f64,
    /// The bleed's follower — how loud the drum is, held through its gaps —
    /// and the high-pass that keeps a hat's bleed out of the kick's band.
    follow: f64,
    /// The follower's release per sample, set once a hit.
    follow_fall: f64,
    bleed_floor: Band,
    /// A comb or a short delay, read by how far back this hit has written.
    pub(crate) line: Line<LINE>,
}

impl Studio {
    pub(crate) fn new() -> Self {
        Self {
            n: 0,
            seed: 0,
            speed: 1.0,
            level: 1.0,
            phase: [0.0; SLOTS],
            band: [Band::new(); BANDS],
            sweep: [Svf::new(); 4],
            s: [0.0; SLOTS],
            pink: Pink::default(),
            room_tone: Pink::default(),
            comp: 0.0,
            follow: 0.0,
            follow_fall: 0.0,
            bleed_floor: Band::new(),
            line: Line::new(),
        }
    }

    /// A new hit, played as the take recorded at `velocity`. The bands are
    /// set by the sound that uses them.
    ///
    /// Every velocity is its own take — its own noise, a slightly different
    /// speed and level — so a part played with any feel in it never repeats
    /// one waveform. The take is chosen by the hit alone and never by what
    /// was played before it: a round-robin that counted hits would make an
    /// export differ from the playback it was made from. A `pitched` take
    /// keeps its speed, so it stays in tune.
    pub(crate) fn start(&mut self, velocity: u8, pitched: bool) {
        self.n = 0;
        self.seed = (u64::from(velocity) + 1).wrapping_mul(0xd6e8_feb8_6659_fd93);
        // About a sixth of a semitone and a quarter of a decibel either way:
        // felt rather than heard as a difference.
        self.speed = if pitched { 1.0 } else { 1.0 + 0.01 * white_noise(self.seed ^ 1) };
        self.level = 1.0 + 0.03 * white_noise(self.seed ^ 2);
        self.phase = [0.0; SLOTS];
        self.sweep = [Svf::new(); 4];
        self.s = [0.0; SLOTS];
        self.pink = Pink::default();
        self.room_tone = Pink::default();
        self.comp = 0.0;
        self.follow = 0.0;
    }

    /// White noise for one layer of this hit, `tag` keeping layers apart.
    pub(crate) fn noise(&self, tag: u64) -> f64 {
        self.noise_at(self.n, tag)
    }

    /// The layer's noise at sample `n` of the hit.
    fn noise_at(&self, n: u64, tag: u64) -> f64 {
        white_noise(n ^ tag.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ self.seed)
    }

    /// White noise tilted up 6 dB an octave: the change in this layer's
    /// noise from the last sample to this one, which leaves most of it above
    /// 5 kHz — the hiss and snap a bright layer was chosen for.
    pub(crate) fn tilted(&self, tag: u64) -> f64 {
        self.noise(tag) - self.noise_at(self.n.wrapping_sub(1), tag)
    }

    /// The same noise as a chance between 0 and 1: when the next of
    /// something random lands, or how big it is.
    pub(crate) fn uniform(&self, tag: u64) -> f64 {
        0.5 * (self.noise(tag) + 1.0)
    }

    /// One layer of grains — seeds, beads, shot — `rate` a second at full
    /// `motion`: on the samples a grain lands, a strike of random size and
    /// sign; silence between them. The motion sets both how many land and how
    /// hard, so a stroke thins out and softens together as it ends. Each
    /// grain is one sample, so whatever it is fed into rings with that
    /// thing's own sound.
    pub(crate) fn grain(&self, tag: u64, rate: f64, motion: f64, fs: f64) -> f64 {
        if self.uniform(tag) < rate * motion / fs {
            self.noise(tag ^ GRAIN_SIZE) * motion
        } else {
            0.0
        }
    }

    /// Pink noise for the layers that are air and room rather than metal.
    /// One stream per hit: a sound reads it once a sample.
    pub(crate) fn pink(&mut self, tag: u64) -> f64 {
        let w = self.noise(tag);
        self.pink.next(w)
    }

    /// The rest of the recording under the drum: microphones hear the room,
    /// the other drums and their own noise, and that bed rises and falls with
    /// whatever is being played into it. Pink noise `level` under a follower
    /// of the drum itself, so it is there exactly as long as the drum is and
    /// in every band it is let into — which is a good part of what makes a
    /// recorded drum's spectrum fill in where a synthesized one is empty.
    /// `floor` is the lowest it reaches: a hat's mics were high-passed.
    pub(crate) fn bleed(&mut self, x: f64, level: f64, floor: f64, fs: f64) -> f64 {
        if self.n == 0 {
            self.bleed_floor.set(floor, 0.707, fs);
            self.follow_fall = (-1.0 / (BLEED_RELEASE * fs)).exp();
        }
        let mag = x.abs();
        self.follow = if mag > self.follow { mag } else { self.follow * self.follow_fall };
        let w = self.noise(BLEED);
        let bed = self.bleed_floor.hp(self.room_tone.next(w));
        x + bed * self.follow * level
    }

    /// A compressor on the drum: a follower with its own attack and release
    /// in seconds — an attack of zero catches the very first sample — and a
    /// gain of `makeup / (1 + depth · level)`, which clamps the hit and
    /// brings the tail up to meet it.
    pub(crate) fn compress(&mut self, x: f64, attack: f64, release: f64, depth: f64, makeup: f64, fs: f64) -> f64 {
        let level = x.abs();
        let time = if level > self.comp { attack } else { release };
        // Never faster than one sample, which would overshoot the level.
        self.comp += (level - self.comp) / (time * fs).max(1.0);
        x * makeup / (1.0 + depth * self.comp)
    }

    /// Advance oscillator `k` at `hz` and read it as a sine.
    pub(crate) fn sine(&mut self, k: usize, hz: f64, fs: f64) -> f64 {
        let p = &mut self.phase[k];
        *p += hz / fs;
        *p -= p.floor();
        (*p * std::f64::consts::TAU).sin()
    }

    /// Advance oscillator `k` and read its phase, for a shape of its own.
    pub(crate) fn ramp(&mut self, k: usize, hz: f64, fs: f64) -> f64 {
        let p = &mut self.phase[k];
        *p += hz / fs;
        *p -= p.floor();
        *p
    }

    /// Write this sample into the line and read it `ago` samples back,
    /// between samples — a comb or a flutter.
    pub(crate) fn delay(&mut self, x: f64, ago: f64) -> f64 {
        let y = self.line.read_frac(ago - 1.0, self.n);
        self.line.write(x);
        y
    }
}

/// A pitch that falls from an attack to where the drum settles: a fast drop
/// as the head is struck and a slower one as its tension relaxes. The kick
/// recipes quote both from the measured trajectories of their references.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Glide {
    pub(crate) end: f64,
    pub(crate) fast: f64,
    pub(crate) fast_tau: f64,
    pub(crate) slow: f64,
    pub(crate) slow_tau: f64,
}

impl Glide {
    pub(crate) fn at(&self, t: f64) -> f64 {
        self.end + self.fast * (-t / self.fast_tau).exp() + self.slow * (-t / self.slow_tau).exp()
    }
}

/// A burst train: the envelope of `times.len()` short strikes, each falling
/// with time constant `tau`. Hands in a clap, or a flam.
pub(crate) fn bursts(t: f64, times: &[f64], tau: f64) -> f64 {
    times.iter().filter(|&&at| t >= at).map(|&at| (-(t - at) / tau).exp()).sum()
}

/// A decay that starts at `at` and falls 40 dB in `d` seconds: silent
/// before it, so a clap's breath can follow its last hand.
pub(crate) fn after(t: f64, at: f64, d: f64) -> f64 {
    if t < at {
        0.0
    } else {
        fall(t - at, d)
    }
}

/// A drive into a curve that is unity at full scale and rounds off past it:
/// tape or a console channel pushed, never a level change at the top.
pub(crate) fn warm(x: f64, drive: f64) -> f64 {
    (drive * x).tanh() / drive.tanh()
}

/// The same, leaning one way — a transformer's even harmonics.
pub(crate) fn lean(x: f64, drive: f64, bias: f64) -> f64 {
    ((drive * x + bias).tanh() - bias.tanh()) / drive.tanh()
}

/// How hard a modal bank has to be driven for a [`pulse`] `width` seconds
/// long to strike it with the same force at every sample rate — the pulse's
/// area is `width · fs / 2` samples, so the drive is its inverse. Without
/// it, the pitch slider would change how hard a drum was hit.
pub(crate) fn unit_area(width: f64, fs: f64) -> f64 {
    1.0 / (0.5 * width * fs)
}

/// A raised-cosine pulse `width` seconds long: a beater or a stick meeting
/// the head, smooth enough to have no click of its own.
pub(crate) fn pulse(t: f64, width: f64) -> f64 {
    if t < width {
        0.5 - 0.5 * (std::f64::consts::TAU * t / width).cos()
    } else {
        0.0
    }
}

/// Where a one-shot was cut: whole until `at`, then a raised-cosine fade
/// over `fade` seconds to nothing. Many of the era's samples end this way —
/// trimmed to a length in the sampler rather than left to ring out.
pub(crate) fn trim(t: f64, at: f64, fade: f64) -> f64 {
    if t < at {
        1.0
    } else if t < at + fade {
        0.5 + 0.5 * (std::f64::consts::PI * (t - at) / fade).cos()
    } else {
        0.0
    }
}

/// How much of a sound the DECAY knob keeps: all of it from the centre detent
/// up, down to a tenth at the bottom. The panel prints this, so its readout
/// is the fade the voice plays.
pub(crate) fn kept(knob: f64) -> f64 {
    if knob >= 0.5 {
        1.0
    } else {
        0.1 + 0.9 * knob / 0.5
    }
}

/// The DECAY knob on a strip that has one: from the centre detent up, the
/// whole sound as it was made; below it, a fade that starts sooner the
/// further down the knob goes, timed against the sound's own `length`. A
/// sampler's decay can only take a sample's tail away, never add to it.
pub(crate) fn shorten(t: f64, length: f64, knob: f64) -> f64 {
    let keep = kept(knob);
    if keep >= 1.0 {
        return 1.0;
    }
    let hold = keep * length * 0.5;
    if t < hold {
        1.0
    } else {
        fall(t - hold, keep * length * 0.5)
    }
}
