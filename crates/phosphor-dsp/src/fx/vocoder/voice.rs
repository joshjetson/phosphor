//! The voice's way in: its coupling, its gate, how unvoiced it is, its
//! quadrature pair for the analysis, and what of it is above the bank.

use crate::dc_block::{DcBlock, OUTPUT_HZ};

use super::gate::{GateSettings, LevelGate};
use super::quadrature::Quadrature;
use super::sibilance::Sibilance;
use super::unvoiced::Unvoiced;

/// The voice gate's RMS window, its opening and its closing.
const WINDOW_S: f64 = 0.005;
const OPEN_S: f64 = 0.001;
const CLOSE_S: f64 = 0.050;

/// One sample of the voice, as everything after it reads it.
#[derive(Debug, Clone, Copy)]
pub(super) struct VoiceSample {
    /// As it arrived, for the dry voice.
    pub(super) raw: f64,
    /// Through its coupling, for everything that measures it.
    pub(super) coupled: f64,
    /// The voice gate's gain, 0 shut to 1 open.
    pub(super) gate: f64,
    /// How unvoiced it is, 0 to 1, gated.
    pub(super) unvoiced: f64,
    /// Its quadrature pair, for the analysis banks.
    pub(super) pair: (f32, f32),
    /// What of it is above the bank, for the sibilance pass.
    pub(super) high: f64,
}

/// The voice's way in, at one rate.
#[derive(Debug, Clone)]
pub(super) struct VoiceIn {
    coupling: DcBlock,
    coupling_a: f64,
    gate: LevelGate,
    gate_settings: GateSettings,
    unvoiced: Unvoiced,
    pair: Quadrature,
    sibilance: Sibilance,
    sample_rate: f64,
}

impl VoiceIn {
    pub(super) fn new(fs: f64) -> Self {
        Self {
            coupling: DcBlock::new(),
            coupling_a: DcBlock::coefficient(OUTPUT_HZ, fs),
            gate: LevelGate::default(),
            gate_settings: GateSettings::new(-55.0, WINDOW_S, (OPEN_S, CLOSE_S), fs),
            unvoiced: Unvoiced::new(fs),
            pair: Quadrature::new(fs),
            sibilance: Sibilance::new(),
            sample_rate: fs,
        }
    }

    /// The gate's threshold, dBFS RMS.
    pub(super) fn set_threshold(&mut self, db: f64) {
        self.gate_settings = GateSettings::new(db, WINDOW_S, (OPEN_S, CLOSE_S), self.sample_rate);
    }

    /// Where the bank's top is: the sibilance pass starts there.
    pub(super) fn set_top(&mut self, hz: f64) {
        self.sibilance.set_corner(hz, self.sample_rate);
    }

    pub(super) fn reset(&mut self) {
        self.coupling.reset();
        self.gate.reset();
        self.unvoiced.reset();
        self.pair.reset();
        self.sibilance.reset();
    }

    /// Whether the gate is shut, to the last bit.
    pub(super) fn shut(&self) -> bool {
        self.gate.gain() == 0.0
    }

    /// One sample. While the vocoder `idles` the pair and the sibilance
    /// pass rest — nothing reads them until the gate opens, and they start
    /// again from rest, as from silence — and only the gate and the
    /// detector listen.
    #[inline]
    pub(super) fn tick(&mut self, raw: f64, idles: bool) -> VoiceSample {
        let coupled = self.coupling.tick(raw, self.coupling_a);
        let gate = self.gate.tick(coupled, &self.gate_settings);
        let unvoiced = self.unvoiced.tick(coupled) * gate;
        if idles && gate == 0.0 {
            return VoiceSample { raw, coupled, gate, unvoiced, pair: (0.0, 0.0), high: 0.0 };
        }
        let (i, q) = self.pair.tick(coupled);
        let high = self.sibilance.tick(coupled);
        VoiceSample { raw, coupled, gate, unvoiced, pair: (i as f32, q as f32), high }
    }

    /// The pair and the sibilance pass to rest, for the idle path.
    pub(super) fn rest_listening(&mut self) {
        self.pair.reset();
        self.sibilance.reset();
    }

    pub(super) fn flush_below(&mut self, floor: f64) {
        self.coupling.flush_below(floor);
        self.gate.flush_below(floor);
        self.unvoiced.flush_below(floor);
        self.pair.flush_below(floor);
        self.sibilance.flush_below(floor);
    }
}
