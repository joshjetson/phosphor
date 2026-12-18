//! Basement Twelve — dusty, boom bap-inspired drums through an E-mu SP-1200.
//!
//! Twenty sounds the way a New York producer in 1990 had them: drums lifted
//! off breaks and records, cut into the SP-1200's twelve bits, some of them
//! sampled fast and tuned back down to save memory, each one leaving by the
//! output that suited it. Two came off an MPC60 instead, which is how a lot of
//! those records were really made. The machine is [`super::sampler_era`];
//! this file is the recordings.
//!
//! **These are not anybody's samples.** Every sound is synthesised, and each
//! one is its own topology — a swept sine through a resonator, a struck modal
//! membrane, a two-operator FM, a comb-filtered noise shell, a grain stream,
//! and so on — rather than one drum at several pitches.
//!
//! # The pads
//!
//! The kit's own sounds sit in family order from middle C up: four kicks,
//! the snare family, four hats, ride and crash, then percussion. Below that,
//! the General MIDI notes a sequencer lane, a MIDI file or a kit switch plays
//! point at the matching sound — the same sound reached by a second note, not
//! a second sound. Every other note is silent: no filler.
//!
//! Where the two maps meet, the kit's own layout wins. General MIDI puts the
//! congas on 63 and 64 and the maracas on 70, and those notes are a kick, the
//! crack snare and the closed hat here.
//!
//! No toms. Boom bap is played with few fills and the breaks it was cut from
//! rarely gave a clean tom, so the tom notes are silent and their faders dead
//! rather than filled with a drum nobody picked.

use super::super::*;
use super::room::Space;
use super::sampler_era::{Machine, Output, SP_FIXED_HZ};
use super::shapes::{fall, rise, under};

/// The first of the kit's own notes: middle C.
pub(crate) const FIRST: u8 = 60;

/// One sound of the kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pad {
    KickDusty,
    KickRound,
    KickPunch,
    KickSub,
    SnareCrack,
    SnareFat,
    SnareGhost,
    Rimshot,
    CrossStick,
    SnareClap,
    HatClosed,
    HatPedal,
    HatHalf,
    HatOpen,
    Ride,
    Crash,
    Shaker,
    Tambourine,
    Conga,
    VinylStab,
}

/// The kit's own notes, from [`FIRST`] up.
pub(crate) const LAYOUT: [Pad; 20] = [
    Pad::KickDusty,
    Pad::KickRound,
    Pad::KickPunch,
    Pad::KickSub,
    Pad::SnareCrack,
    Pad::SnareFat,
    Pad::SnareGhost,
    Pad::Rimshot,
    Pad::CrossStick,
    Pad::SnareClap,
    Pad::HatClosed,
    Pad::HatPedal,
    Pad::HatHalf,
    Pad::HatOpen,
    Pad::Ride,
    Pad::Crash,
    Pad::Shaker,
    Pad::Tambourine,
    Pad::Conga,
    Pad::VinylStab,
];

/// The sound a note plays, or `None` for a silent note.
pub(crate) fn pad(note: u8) -> Option<Pad> {
    if let Some(&own) = LAYOUT.get(usize::from(note.wrapping_sub(FIRST))) {
        return Some(own);
    }
    // General MIDI's names for these notes, and the sound each one means.
    Some(match note {
        35 => Pad::KickRound,  // acoustic bass drum: the second kick
        36 => Pad::KickDusty,  // bass drum 1
        37 => Pad::CrossStick, // side stick
        38 => Pad::SnareCrack, // acoustic snare
        39 => Pad::SnareClap,  // hand clap
        40 => Pad::SnareFat,   // electric snare: the second snare
        42 => Pad::HatClosed,
        44 => Pad::HatPedal,
        46 => Pad::HatOpen,
        // Every General MIDI cymbal finds the one this kit has, so a
        // MIDI file's crash 2 or ride bell is heard rather than dropped.
        49 | 52 | 55 | 57 => Pad::Crash,
        51 | 53 | 59 => Pad::Ride,
        54 => Pad::Tambourine,
        _ => return None,
    })
}

/// The kit's own sounds as (note, name), for anything that lists or renders
/// them by name.
pub fn sounds() -> impl Iterator<Item = (u8, &'static str)> {
    (FIRST..).zip(LAYOUT.iter().map(|p| p.name()))
}

/// Whether a note takes the hi-hat from an open one.
pub(crate) fn chokes_open_hat(note: u8) -> bool {
    matches!(pad(note), Some(Pad::HatClosed | Pad::HatPedal))
}

/// The panel strip a note is played from. A silent note has none; it is
/// reported on the bass drum's, which is live, and nothing is ever played
/// there because the rack does not strike a silent note at all.
pub(crate) fn strip(note: u8) -> Instrument {
    pad(note).map_or(Instrument::Bd, Pad::strip)
}

/// What the decay readouts say. SP-1200 decay is a slider per pad that this
/// panel has no room for, so the knobs are dead and these are the recorded
/// lengths, measured as −20 dB times on the default panel.
pub(crate) fn decay_seconds(index: usize) -> Option<f64> {
    Some(match index {
        P_BD_DECAY => 0.209,
        P_CY_DECAY => 1.030,
        P_OH_DECAY => 0.344,
        P_CH_DECAY => 0.022,
        _ => return None,
    })
}

impl Pad {
    /// File-name style: family first.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::KickDusty => "kick-dusty-knock",
            Self::KickRound => "kick-round-funk",
            Self::KickPunch => "kick-punchy-sp",
            Self::KickSub => "kick-sub-revival",
            Self::SnareCrack => "snare-crack",
            Self::SnareFat => "snare-fat-pitched",
            Self::SnareGhost => "snare-ghost",
            Self::Rimshot => "rim-shot",
            Self::CrossStick => "rim-cross-stick",
            Self::SnareClap => "clap-on-snare",
            Self::HatClosed => "hat-closed-dusty",
            Self::HatPedal => "hat-pedal",
            Self::HatHalf => "hat-half-open",
            Self::HatOpen => "hat-open",
            Self::Ride => "cymbal-ride",
            Self::Crash => "cymbal-crash",
            Self::Shaker => "perc-shaker",
            Self::Tambourine => "perc-tambourine",
            Self::Conga => "perc-conga",
            Self::VinylStab => "perc-vinyl-stab",
        }
    }

    pub(crate) fn strip(self) -> Instrument {
        match self {
            Self::KickDusty | Self::KickRound | Self::KickPunch | Self::KickSub => Instrument::Bd,
            Self::SnareCrack | Self::SnareFat | Self::SnareGhost => Instrument::Sd,
            Self::Rimshot | Self::CrossStick | Self::VinylStab => Instrument::Rim,
            Self::SnareClap | Self::Shaker | Self::Tambourine => Instrument::Clap,
            Self::HatClosed | Self::HatPedal => Instrument::ClosedHat,
            Self::HatHalf | Self::HatOpen => Instrument::OpenHat,
            Self::Ride => Instrument::Ride,
            Self::Crash => Instrument::Cymbal,
            // A conga is the mid tom's board at another tuning on every
            // machine in this rack, and it is the only drum on that strip here.
            Self::Conga => Instrument::MidTom,
        }
    }

    /// The pad's volume, after the converter. Every recording is cut hot,
    /// peaking near the twelve bits' full scale as a producer would sample
    /// it, so this is where the kit is mixed: kicks on top, the backbeat just
    /// under, hats and cymbals well back.
    pub(crate) fn level(self) -> f64 {
        match self {
            Self::KickDusty | Self::KickRound | Self::KickPunch | Self::KickSub => 1.7,
            Self::SnareCrack => 1.45,
            Self::SnareFat => 1.4,
            Self::SnareGhost => 0.9,
            Self::Rimshot => 1.1,
            Self::CrossStick => 1.0,
            Self::SnareClap => 1.2,
            Self::Conga => 0.95,
            Self::VinylStab => 0.8,
            Self::Crash => 0.65,
            Self::HatClosed => 0.6,
            Self::Tambourine => 0.6,
            Self::HatHalf | Self::HatOpen | Self::Shaker => 0.55,
            Self::HatPedal | Self::Ride => 0.5,
        }
    }

    /// Which box and which output the sound was sampled into.
    pub(crate) fn machine(self) -> Machine {
        // The SP's outs 1-2 filter, with the envelope each sound was set to.
        const fn swept(from: f64, to: f64, tau: f64) -> Output {
            Output::Swept { from, to, tau }
        }
        const FIXED: Output = Output::Fixed(SP_FIXED_HZ);
        match self {
            // Sampled at 45 and played at 33: the pitched-down trick.
            Self::KickDusty => Machine::sp(0.71, swept(9_000.0, 2_500.0, 0.060)),
            Self::KickRound | Self::SnareCrack => Machine::mpc60(),
            // Out 7, unfiltered, so the click's aliases come out with it.
            Self::KickPunch => Machine::sp(1.0, Output::Raw),
            // The MPC3000's held low-pass in the recipe; the SP's fixed outs
            // are the same idea on this machine.
            Self::KickSub => Machine::sp(1.0, FIXED),
            Self::SnareFat => Machine::sp(0.75, swept(7_000.0, 3_000.0, 0.080)),
            Self::CrossStick => Machine::sp(1.0, swept(9_000.0, 4_000.0, 0.040)),
            Self::SnareGhost
            | Self::Rimshot
            | Self::SnareClap
            | Self::HatPedal
            | Self::Shaker
            | Self::Conga
            | Self::VinylStab => Machine::sp(1.0, FIXED),
            Self::HatClosed | Self::HatHalf | Self::HatOpen | Self::Ride | Self::Tambourine => {
                Machine::sp(1.0, Output::Raw)
            }
            // A long sound, so sampled fast and tuned down to fit.
            Self::Crash => Machine::sp(0.80, Output::Raw),
        }
    }
}

// ── The rooms ──

const NO_TAPS: [(f64, f64); 5] = [(1.0, 0.0); 5];

/// The 70s funk kick's room: three walls, a short dark tail, −14 dB.
const FUNK_ROOM: Space = Space {
    taps: [(8.0, 0.55), (13.0, 0.40), (21.0, 0.28), (1.0, 0.0), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.40,
    damp: 3_500.0,
    size: 1.0,
    early: 0.20,
    tail: 0.20,
};

/// The crack snare's room: five early reflections and a 0.6 s tail damped
/// above 6 kHz, which is compressed hard after this.
const CRACK_ROOM: Space = Space {
    taps: [(7.0, 0.60), (11.0, 0.48), (17.0, 0.38), (23.0, 0.30), (31.0, 0.24)],
    predelay: 0.0,
    rt60: 0.60,
    damp: 6_000.0,
    size: 1.0,
    early: 0.45,
    tail: 0.55,
};

/// The fat snare's: smaller and shorter.
const FAT_ROOM: Space = Space {
    taps: [(5.0, 0.50), (9.0, 0.35), (14.0, 0.25), (1.0, 0.0), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.30,
    damp: 5_000.0,
    size: 0.8,
    early: 0.30,
    tail: 0.30,
};

/// The cross-stick's: just the walls, four per cent.
const STICK_ROOM: Space = Space {
    taps: [(3.1, 1.0), (5.3, 0.7), (8.9, 0.5), (1.0, 0.0), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.05,
    damp: 5_000.0,
    size: 0.5,
    early: 0.04,
    tail: 0.0,
};

/// The clap's plate: 12 ms of pre-delay, 1.2 s, −10 dB.
const CLAP_PLATE: Space = Space {
    taps: NO_TAPS,
    predelay: 0.012,
    rt60: 1.2,
    damp: 7_000.0,
    size: 1.35,
    early: 0.0,
    tail: 0.32,
};

// Noise tags, so that no two layers of one sound read the same noise. The
// random-event draws take two each: when, and how big.
const BEATER: u64 = 1;
const WIRES: u64 = 2;
const CRACK: u64 = 3;
const BODY: u64 = 4;
const SHIMMER: u64 = 5;
const GRAIN_WHEN: u64 = 6;
const GRAIN_SIZE: u64 = 7;
const CRACKLE_WHEN: u64 = 8;
const CRACKLE_SIZE: u64 = 9;

impl DrumVoice {
    pub(crate) fn synth_basement(&mut self, sr: f64, c: &Controls) -> f64 {
        let Some(pad) = pad(self.note) else { return 0.0 };
        let machine = pad.machine();
        if self.noise_counter <= 1 {
            self.era.start();
            self.bank.clear();
        }
        // The pitch slider moves the playback ratio, never the recording.
        let play = machine.ratio * c.tune_ratio;
        let fs = machine.fs();
        for _ in 0..self.convert_words(sr, machine.rate) {
            for _ in 0..self.era.due(play) {
                let t = self.dac_address as f64 / fs;
                let x = self.record(pad, t, fs);
                self.dac_address += 1;
                self.era.latch(x, machine);
            }
        }
        let y = self.era.output(machine, self.time, sr);
        // Driven before the pad's volume: the recordings peak near the level
        // the DRIVE knob holds still, the mixed pads do not.
        drive_stage(y, c.drive * 2.0) * pad.level()
    }

    /// One word of a recording, `t` seconds into it as heard.
    fn record(&mut self, pad: Pad, t: f64, fs: f64) -> f64 {
        match pad {
            Pad::KickDusty => self.kick_dusty(t, fs),
            Pad::KickRound => self.kick_round(t, fs),
            Pad::KickPunch => self.kick_punch(t, fs),
            Pad::KickSub => self.kick_sub(t, fs),
            Pad::SnareCrack => self.snare_crack(t, fs),
            Pad::SnareFat => self.snare_fat(t, fs),
            Pad::SnareGhost => self.snare_ghost(t, fs),
            Pad::Rimshot => self.rimshot(t, fs),
            Pad::CrossStick => self.cross_stick(t, fs),
            Pad::SnareClap => self.snare_clap(t, fs),
            Pad::HatClosed => self.hat_closed(t, fs),
            Pad::HatPedal => self.hat_pedal(t, fs),
            Pad::HatHalf => self.hat_half(t, fs),
            Pad::HatOpen => self.hat_open(t, fs),
            Pad::Ride => self.ride(t, fs),
            Pad::Crash => self.crash(t, fs),
            Pad::Shaker => self.shaker(t, fs),
            Pad::Tambourine => self.tambourine(t, fs),
            Pad::Conga => self.conga(t, fs),
            Pad::VinylStab => self.vinyl_stab(t, fs),
        }
    }

    /// Whether this is the recording's first word, where a sound with a room
    /// or a modal bank sets it up.
    fn first_word(&self) -> bool {
        self.dac_address == 0
    }

    /// Clicks off the record, about `per_second` of them, high-passed at
    /// 2 kHz. The caller scales them by its own envelope, so they live in the
    /// tail of the sound and never under silence. Uses the last filter slot.
    fn crackle(&mut self, per_second: f64, fs: f64) -> f64 {
        let chance = 0.5 * (self.rom_noise(CRACKLE_WHEN) + 1.0);
        let click = if chance < per_second / fs { self.rom_noise(CRACKLE_SIZE) } else { 0.0 };
        self.era.svf[5].highpass(click, under(2_000.0, fs), 0.707, fs)
    }

    // ── Kicks ──

    /// A sine swept 150 → 52 Hz held at full level for 30 ms, a beater burst
    /// ringing a 95 Hz shell resonator, the lot through a hard tanh, sampled
    /// at 45 and played at 33.
    fn kick_dusty(&mut self, t: f64, fs: f64) -> f64 {
        let f = 52.0 + 98.0 * (-t / 0.025).exp();
        advance_phase(&mut self.era.phase[0], f, fs);
        let amp = rise(t, 0.001) * if t < 0.031 { 1.0 } else { fall(t - 0.031, 0.26) };
        let burst = self.rom_noise(BEATER) * (-t / 0.004).exp();
        let beater = self.era.svf[0].bandpass(burst, 1_200.0, 1.5, fs);
        let shell = self.era.svf[1].bandpass(burst, 95.0, 8.0, fs);
        let dust = self.crackle(14.0, fs) * amp;
        let x = osc_sine(self.era.phase[0]) * amp + beater * 0.45 + shell * 0.35 + dust * 0.25;
        (2.5 * x).tanh() * 0.9
    }

    /// A 2 ms raised-cosine beater through a 3 kHz low-pass, striking four
    /// membrane modes whose tension bends them 68 → 62 Hz, then tape — an
    /// asymmetric soft clip, a 35 Hz high-pass, an 11 kHz low-pass — and a
    /// small room.
    fn kick_round(&mut self, t: f64, fs: f64) -> f64 {
        const BASE: f64 = 62.0;
        const MODES: [(f64, f64, f64); 4] =
            [(1.0, 0.300, 1.0), (1.59, 0.120, 0.55), (2.14, 0.080, 0.38), (2.30, 0.060, 0.30)];
        const PULSE: f64 = 0.002;
        if self.first_word() {
            // A unit of drive per word of pulse area, so the bank is the same
            // drum at every word rate.
            let drive = 1.0 / (0.5 * PULSE * fs);
            for (k, &(ratio, decay, gain)) in MODES.iter().enumerate() {
                // The recipe's decays are 40 dB times; the bank takes 20.
                self.bank.set(k, BASE * ratio, decay * 0.5, drive, gain, 0.0, fs);
            }
            self.era.room.tune(&FUNK_ROOM, fs);
        }
        if self.dac_address.is_multiple_of(super::acoustic::RETUNE_INTERVAL) {
            self.bank.retune(1.0 + (6.0 / BASE) * (-t / 0.013).exp(), MODES.len());
        }
        let pulse = if t < PULSE { 0.5 - 0.5 * (std::f64::consts::TAU * t / PULSE).cos() } else { 0.0 };
        let beater = self.era.svf[0].lowpass(pulse, under(3_000.0, fs), 0.707, fs);
        let (head, _) = self.bank.tick(beater);
        let x = head * 1.1 + beater * 0.12;
        let tape = (x + 0.15).tanh() - 0.15f64.tanh();
        let tape = self.era.svf[1].highpass(tape, 35.0, 0.707, fs);
        let tape = self.era.svf[2].lowpass(tape, under(11_000.0, fs), 0.707, fs);
        (tape + self.era.room.tick(tape)) * 1.11
    }

    /// Two-operator FM at 1:1, its index falling 3 → 0 in 15 ms while the
    /// pitch drops 220 → 58 Hz in 8, hard-clipped and cut off dead at 180 ms
    /// the way a truncated sample ends.
    fn kick_punch(&mut self, t: f64, fs: f64) -> f64 {
        if t > 0.180 {
            return 0.0;
        }
        let f = 58.0 + 162.0 * (-t / 0.0027).exp();
        advance_phase(&mut self.era.phase[0], f, fs);
        advance_phase(&mut self.era.phase[1], f, fs);
        let index = 3.0 * (1.0 - t / 0.015).max(0.0);
        let modulator = index * osc_sine(self.era.phase[1]);
        let y = (std::f64::consts::TAU * self.era.phase[0] + modulator).sin();
        let amp = rise(t, 0.0005) * fall(t, 0.14);
        // −3 dBFS hard clip, then back up to the sound's full scale.
        (1.6 * y * amp).clamp(-0.708, 0.708) * 1.27
    }

    /// Two layers: a noise burst ringing a 110 Hz resonator for the knock, and
    /// a long sine falling 60 → 48 Hz through a 120 Hz low-pass for the sub,
    /// with a little tanh on the sum.
    fn kick_sub(&mut self, t: f64, fs: f64) -> f64 {
        let burst = self.rom_noise(BEATER) * (-t / 0.002).exp();
        let knock = self.era.svf[0].bandpass(burst, 110.0, 4.5, fs);
        let f = 48.0 + 12.0 * (-t / 0.020).exp();
        advance_phase(&mut self.era.phase[0], f, fs);
        let sine = osc_sine(self.era.phase[0]) * rise(t, 0.002) * fall(t, 0.70);
        let sub = self.era.svf[1].lowpass(sine, 120.0, 0.707, fs);
        (1.2 * (sub + knock * 0.6)).tanh() * 1.12
    }

    // ── Snares ──

    /// Two shell sines a fifth-ish apart dropping 5% as the head settles,
    /// wires as noise high-passed at 2 kHz with a 5 kHz peak, a 1.5 ms crack,
    /// and a five-wall room compressed hard underneath.
    fn snare_crack(&mut self, t: f64, fs: f64) -> f64 {
        if self.first_word() {
            self.era.room.tune(&CRACK_ROOM, fs);
        }
        let settle = 1.0 + 0.05 * (-t / 0.0067).exp();
        advance_phase(&mut self.era.phase[0], 185.0 * settle, fs);
        advance_phase(&mut self.era.phase[1], 294.0 * settle, fs);
        let shell = (osc_sine(self.era.phase[0]) * 0.6 + osc_sine(self.era.phase[1]) * 0.4)
            * rise(t, 0.0005)
            * fall(t, 0.12);
        let n = self.rom_noise(WIRES);
        let wires = (self.era.svf[0].highpass(n, 2_000.0, 0.707, fs)
            + 0.8 * self.era.svf[1].bandpass(n, 5_000.0, 0.8, fs))
            * fall(t, 0.18);
        let click = if t < 0.0015 { self.rom_noise(CRACK) } else { 0.0 };
        let crack = self.era.svf[2].bandpass(click, 3_500.0, 1.2, fs);
        let dry = shell * 0.55 + wires * 0.42 + crack * 0.9;
        let wet = self.era.room.tick(dry);
        // A compressor on the room alone: 10 ms attack, 100 ms release, 4:1
        // over a low threshold, so the tail comes up to meet the drum.
        let level = wet.abs();
        let time = if level > self.era.state[0] { 0.010 } else { 0.100 };
        self.era.state[0] += (level - self.era.state[0]) / (time * fs);
        const THRESHOLD: f64 = 0.02;
        let gain = if self.era.state[0] > THRESHOLD {
            (THRESHOLD / self.era.state[0]).powf(0.75)
        } else {
            1.0
        };
        (dry + wet * gain * 2.2) * 0.74
    }

    /// Noise through a feedback comb tuned to 180 Hz for the shell, against
    /// plain high-passed noise for the wires — sampled fast and tuned down,
    /// which is what makes it long and dark — in a small room.
    fn snare_fat(&mut self, t: f64, fs: f64) -> f64 {
        const PITCH: f64 = 180.0;
        const FEEDBACK: f64 = 0.5;
        if self.first_word() {
            self.era.room.tune(&FAT_ROOM, fs);
        }
        let excite = self.rom_noise(BODY) * rise(t, 0.0008) * fall(t, 0.15);
        let period = fs / PITCH;
        let shell = excite + FEEDBACK * self.era.line.read_frac(period - 1.0, self.dac_address);
        self.era.line.write(shell);
        let wires = self.era.svf[0].highpass(self.rom_noise(WIRES), 1_500.0, 0.707, fs)
            * rise(t, 0.0008)
            * fall(t, 0.30);
        let dry = shell * 0.55 + wires * 0.45;
        (dry + self.era.room.tick(dry)) * 0.93
    }

    /// Noise amplitude-modulated at the shell's 200 Hz — the wires rattling
    /// against a head that is barely moving — band-passed at 3 kHz.
    fn snare_ghost(&mut self, t: f64, fs: f64) -> f64 {
        advance_phase(&mut self.era.phase[0], 200.0, fs);
        let rattle = self.rom_noise(WIRES) * (0.5 + 0.5 * osc_sine(self.era.phase[0]));
        let x = self.era.svf[0].bandpass(rattle, 3_000.0, 1.0, fs);
        let x = self.era.svf[1].lowpass(x, 4_000.0, 0.707, fs);
        x * rise(t, 0.0005) * fall(t, 0.08) * 2.2
    }

    /// A half-millisecond impulse into three high-Q rim resonators, with a
    /// short 220 Hz shell and 40 ms of noise under them, hard-clipped.
    fn rimshot(&mut self, t: f64, fs: f64) -> f64 {
        let hit = if t < 0.0005 { 1.0 } else { 0.0 };
        let rim = self.era.svf[0].bandpass(hit, 500.0, 30.0, fs) * 0.30
            + self.era.svf[1].bandpass(hit, 1_700.0, 30.0, fs) * 0.16
            + self.era.svf[2].bandpass(hit, 3_200.0, 30.0, fs) * 0.10;
        advance_phase(&mut self.era.phase[0], 220.0, fs);
        let shell = osc_sine(self.era.phase[0]) * fall(t, 0.04);
        let noise = self.era.svf[3].bandpass(self.rom_noise(WIRES), 2_500.0, 0.8, fs) * fall(t, 0.04);
        let x = (rim + shell * 0.45 + noise * 0.5) * fall(t, 0.09);
        (1.5 * x).clamp(-0.9, 0.9)
    }

    /// A one-cycle stick click into two wooden modes, 480 Hz and 1.35 kHz,
    /// with no wires at all and the walls of the room faintly behind it.
    fn cross_stick(&mut self, t: f64, fs: f64) -> f64 {
        const CLICK: f64 = 0.001;
        if self.first_word() {
            let drive = 1.0 / (CLICK * fs);
            self.bank.set(0, 480.0, 0.025, drive, 1.0, 0.0, fs);
            self.bank.set(1, 1_350.0, 0.018, drive, 0.6, 0.0, fs);
            self.era.room.tune(&STICK_ROOM, fs);
        }
        let click = if t < CLICK { (std::f64::consts::TAU * t / CLICK).sin() } else { 0.0 };
        let (wood, _) = self.bank.tick(click);
        let dry = wood * 2.2 + click * 0.15;
        (dry + self.era.room.tick(dry)) * 0.75
    }

    /// Four hand claps 0, 9, 17 and 27 ms in, band-passed at 1.1 kHz, over a
    /// short 200 Hz snare body, into a plate.
    fn snare_clap(&mut self, t: f64, fs: f64) -> f64 {
        const CLAPS: [f64; 4] = [0.0, 0.009, 0.017, 0.027];
        if self.first_word() {
            self.era.room.tune(&CLAP_PLATE, fs);
        }
        let mut hands: f64 = CLAPS
            .iter()
            .filter(|&&at| t >= at && t < at + 0.006)
            .map(|&at| (-(t - at) / 0.0018).exp())
            .sum();
        if t >= CLAPS[3] {
            hands += 0.55 * fall(t - CLAPS[3], 0.16);
        }
        let clap = self.era.svf[0].bandpass(self.rom_noise(BODY), 1_100.0, 1.2, fs) * hands;
        advance_phase(&mut self.era.phase[0], 200.0, fs);
        let body = osc_sine(self.era.phase[0]) * fall(t, 0.05);
        let dry = clap * 1.5 + body * 0.35;
        (dry + self.era.room.tick(dry)) * 0.8
    }

    // ── Hats and cymbals ──

    /// Two squares ring-modulated, 540 against 800 Hz, with noise, high-passed
    /// at 6 kHz and 40 ms long — off a record, so an 11 kHz low-pass — and out
    /// of the unfiltered output for the fizz.
    fn hat_closed(&mut self, t: f64, fs: f64) -> f64 {
        advance_phase(&mut self.era.phase[0], 540.0, fs);
        advance_phase(&mut self.era.phase[1], 800.0, fs);
        let ring = osc_square(self.era.phase[0]) * osc_square(self.era.phase[1]);
        let x = ring * 0.5 + self.rom_noise(WIRES) * 0.6;
        let x = self.era.svf[0].highpass(x, 6_000.0, 0.707, fs) * rise(t, 0.0003) * fall(t, 0.04);
        self.era.svf[1].lowpass(x, under(11_000.0, fs), 0.707, fs) * 1.6
    }

    /// A foot closing the hats: a 450 Hz chick and a 8 kHz edge, both short,
    /// over a small low thump of the pedal.
    fn hat_pedal(&mut self, t: f64, fs: f64) -> f64 {
        let chick = self.era.svf[0].bandpass(self.rom_noise(BODY), 450.0, 1.5, fs) * fall(t, 0.015);
        let edge = self.era.svf[1].bandpass(self.rom_noise(WIRES), under(8_000.0, fs), 1.0, fs)
            * fall(t, 0.010);
        advance_phase(&mut self.era.phase[0], 90.0, fs);
        let thump = osc_sine(self.era.phase[0]) * fall(t, 0.02);
        (chick * 1.2 + edge * 0.9 + thump * 0.25) * rise(t, 0.0004) * 1.5
    }

    /// Loose plates: noise gated by short bursts at random 3-8 ms intervals,
    /// high-passed at 6 kHz, over 180 ms.
    fn hat_half(&mut self, t: f64, fs: f64) -> f64 {
        // state[0]: words to the next burst; state[1]: the burst's envelope.
        if self.era.state[0] <= 0.0 {
            let when = 0.5 * (self.rom_noise(GRAIN_WHEN) + 1.0);
            let how = 0.5 * (self.rom_noise(GRAIN_SIZE) + 1.0);
            self.era.state[0] = (0.003 + 0.005 * when) * fs;
            self.era.state[1] = 0.5 + 0.5 * how;
        }
        self.era.state[0] -= 1.0;
        self.era.state[1] *= (-1.0 / (0.0015 * fs)).exp();
        let gate = 0.3 + self.era.state[1];
        let x = self.era.svf[0].highpass(self.rom_noise(WIRES), 6_000.0, 0.707, fs);
        let x = self.era.svf[1].highpass(x, 6_000.0, 0.707, fs);
        x * gate * rise(t, 0.0005) * fall(t, 0.18) * 1.55
    }

    /// The six square waves of an 808's metal section, band-passed at 8 kHz
    /// and high-passed at 7, with a slow random shimmer on them and 650 ms
    /// of ring — longer than the recipe's 450, so it never sounds cut off. Choked by the closed and pedal hats.
    fn hat_open(&mut self, t: f64, fs: f64) -> f64 {
        let mut metal = 0.0;
        for (phase, &f) in self.era.phase.iter_mut().zip(&HAT_FREQS_808) {
            advance_phase(phase, f, fs);
            metal += osc_square(*phase);
        }
        let x = self.era.svf[0].bandpass(metal / 6.0, under(8_000.0, fs), 1.0, fs);
        let x = self.era.svf[1].highpass(x, 7_000.0, 0.707, fs);
        // A random wobble a few times a second: the cymbal moving on its stand.
        self.era.state[0] += (std::f64::consts::TAU * 6.0 / fs) * (self.rom_noise(SHIMMER) - self.era.state[0]);
        let shimmer = 1.0 + 3.0 * self.era.state[0];
        x * shimmer * rise(t, 0.0005) * fall(t, 0.65) * 6.7
    }

    /// Three bell partials struck by a ping, over a long wash of noise
    /// high-passed at 5 kHz, all under 9 kHz.
    fn ride(&mut self, t: f64, fs: f64) -> f64 {
        const BELL: [(f64, f64); 3] = [(520.0, 1.0), (1_210.0, 0.7), (2_370.0, 0.5)];
        if self.first_word() {
            for (k, &(hz, gain)) in BELL.iter().enumerate() {
                self.bank.set(k, hz, 0.6, 1.0, gain, 0.0, fs);
            }
        }
        let ping = if self.first_word() { 1.0 } else { 0.0 };
        let (bell, _) = self.bank.tick(ping);
        let n = self.rom_noise(WIRES);
        let click = self.era.svf[0].bandpass(n * (-t / 0.0007).exp(), 6_000.0, 1.0, fs);
        let wash = self.era.svf[1].highpass(n, 5_000.0, 0.707, fs) * rise(t, 0.002) * fall(t, 2.0);
        let x = bell * 0.09 + wash * 0.30 + click * 0.5;
        self.era.svf[2].lowpass(x, under(9_000.0, fs), 0.707, fs) * 2.7
    }

    /// Three FM pairs at inharmonic ratios and high index, the index easing
    /// off as it rings, high-passed at 3 kHz, a 5 ms swell, and faded out
    /// where the sample memory ran out.
    fn crash(&mut self, t: f64, fs: f64) -> f64 {
        const PAIRS: [(f64, f64); 3] = [(377.0, 1.41), (529.0, 2.76), (863.0, 3.53)];
        let index = 11.0 * (0.55 + 0.45 * (-t / 0.35).exp());
        let mut metal = 0.0;
        for (k, &(carrier, ratio)) in PAIRS.iter().enumerate() {
            advance_phase(&mut self.era.phase[k], carrier, fs);
            advance_phase(&mut self.era.phase[k + 3], carrier * ratio, fs);
            let m = index * osc_sine(self.era.phase[k + 3]);
            metal += (std::f64::consts::TAU * self.era.phase[k] + m).sin();
        }
        let x = metal / 3.0 + self.rom_noise(WIRES) * 0.35;
        let x = self.era.svf[0].highpass(x, 3_000.0, 0.707, fs);
        let x = self.era.svf[1].highpass(x, 3_000.0, 0.707, fs);
        // The sample was 1.6 s long; its last 0.8 s is a fade.
        let memory = if t < 0.8 {
            1.0
        } else if t < 1.6 {
            0.5 + 0.5 * (std::f64::consts::PI * (t - 0.8) / 0.8).cos()
        } else {
            0.0
        };
        x * rise(t, 0.005) * fall(t, 2.5) * memory * 0.81
    }

    // ── Percussion ──

    /// Cook's PhISEM: beads colliding at random, the collision rate following
    /// the energy of two shakes, each collision a burst of noise, all through
    /// a 4.5 kHz resonance.
    fn shaker(&mut self, t: f64, fs: f64) -> f64 {
        const SHAKES: [f64; 2] = [0.0, 0.055];
        // state[0]: shake energy; state[1]: the sound of the last collisions.
        let dt = 1.0 / fs;
        if SHAKES.iter().any(|&at| t >= at && t < at + dt) {
            self.era.state[0] += 1.0;
        }
        self.era.state[0] *= (-dt / 0.022).exp();
        let chance = 0.5 * (self.rom_noise(GRAIN_WHEN) + 1.0);
        if chance < 0.06 * 26_040.0 / fs {
            self.era.state[1] += 0.8 * self.era.state[0];
        }
        self.era.state[1] *= (-dt / 0.0012).exp();
        let beads = self.rom_noise(WIRES) * self.era.state[1];
        self.era.svf[0].bandpass(beads, 4_500.0, 2.0, fs) * 0.31
    }

    /// Jingles: a stream of grains, thinning as the hit dies, striking three
    /// high, ringing jingle modes and a scrape of noise, over a 220 Hz thump
    /// of the skin.
    fn tambourine(&mut self, t: f64, fs: f64) -> f64 {
        const JINGLES: [(f64, f64, f64); 3] = [(2_300.0, 0.12, 1.0), (5_600.0, 0.09, 0.8), (8_100.0, 0.07, 0.6)];
        if self.first_word() {
            for (k, &(hz, ring, gain)) in JINGLES.iter().enumerate() {
                self.bank.set(k, under(hz, fs), ring, 1.0, gain, 0.0, fs);
            }
        }
        let density = (-t / 0.045).exp();
        let chance = 0.5 * (self.rom_noise(GRAIN_WHEN) + 1.0);
        let grain = if chance < 0.08 * density { self.rom_noise(GRAIN_SIZE) } else { 0.0 };
        let (jingle, _) = self.bank.tick(grain);
        let scrape = self.era.svf[0].highpass(self.rom_noise(WIRES), 6_000.0, 0.707, fs) * density;
        advance_phase(&mut self.era.phase[0], 220.0, fs);
        let skin = osc_sine(self.era.phase[0]) * fall(t, 0.05);
        (jingle * 0.35 + scrape * 0.35 + skin * 0.3) * 0.34
    }

    /// Three membrane partials, 330 Hz and its 1.5 and 1.98, each with its
    /// own decay and a small settling bend, under a 10 ms slap of noise.
    fn conga(&mut self, t: f64, fs: f64) -> f64 {
        const PARTIALS: [(f64, f64, f64); 3] = [(1.0, 0.25, 1.0), (1.5, 0.12, 0.5), (1.98, 0.08, 0.35)];
        let bend = 1.0 + 0.04 * (-t / 0.010).exp();
        let mut head = 0.0;
        for (k, &(ratio, decay, gain)) in PARTIALS.iter().enumerate() {
            advance_phase(&mut self.era.phase[k], 330.0 * ratio * bend, fs);
            head += osc_sine(self.era.phase[k]) * fall(t, decay) * gain;
        }
        let slap_noise = if t < 0.010 { self.rom_noise(BEATER) * (-t / 0.003).exp() } else { 0.0 };
        let slap = self.era.svf[0].bandpass(slap_noise, 2_500.0, 1.5, fs);
        (head * 0.55 + slap * 0.8) * rise(t, 0.0005) * 0.9
    }

    /// A resonant low-pass pinged at 1.1 kHz, right at the edge of
    /// oscillating, with the record's crackle in a 300 ms tail behind it.
    fn vinyl_stab(&mut self, t: f64, fs: f64) -> f64 {
        // Q for a 70 ms ring: τ = Q / (π f).
        const HZ: f64 = 1_100.0;
        let q = std::f64::consts::PI * HZ * (0.070 / 4.605_170);
        let ping = if self.first_word() { 1.0 } else { 0.0 };
        let tone = self.era.svf[0].lowpass(ping, HZ, q, fs);
        let dust = self.crackle(20.0, fs) * fall(t, 0.30);
        (tone * 0.9 + dust * 0.6) * 3.9
    }
}

/// An SP-1200 gives every pad a level and a pitch slider. Strips
/// with a sound behind them keep both where the panel has them;
/// there are no toms or cowbell, and decay has no slider here —
/// see the module notes.
pub(crate) fn is_live(index: usize) -> bool {
    matches!(
        index,
        P_KIT
            | P_ACCENT
            | P_BD_LEVEL
            | P_BD_TUNE
            | P_SD_LEVEL
            | P_SD_TUNE
            | P_MT_LEVEL
            | P_MT_TUNE
            | P_RS_LEVEL
            | P_CP_LEVEL
            | P_CY_LEVEL
            | P_CY_TUNE
            | P_RD_LEVEL
            | P_RD_TUNE
            | P_OH_LEVEL
            | P_CH_LEVEL
            | P_DRIVE
            | P_GAIN
    )
}
