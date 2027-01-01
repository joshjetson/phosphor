//! A tiny plugin library for Phosphor's own tests: three plugins, every one
//! of them exactly predictable, so a test can say what a block of output
//! must be and a render can be held sample for sample to playback.
//!
//! * **Test Sine** — an instrument: a plain sine per held note, eight voices,
//!   with a `level` control and a stepped `octave`.
//! * **Test Gain** — an effect: a gain in decibels.
//! * **Test Delay** — an effect that delays its input by exactly
//!   [`DELAY_LATENCY`] samples and says so.
//!
//! One library, both standards: it exports a CLAP entry ([`clap`]) and a
//! VST3 factory ([`vst3`]) over the same sound ([`Dsp`]), so the two hosts
//! are tested against the same plugins. Each is written against its raw
//! interface rather than a plugin framework, so what the host is tested
//! against is the standard itself. The state is the controls, saved as a
//! tag and little-endian numbers in the controls' own units, the same in
//! both standards.

#![allow(clippy::missing_safety_doc)]

use std::ffi::CStr;

pub mod clap;
pub mod vst3;

/// The instrument's CLAP id.
pub const SINE_ID: &str = "audio.phosphor.test.sine";
/// The gain's CLAP id.
pub const GAIN_ID: &str = "audio.phosphor.test.gain";
/// The delay's CLAP id.
pub const DELAY_ID: &str = "audio.phosphor.test.delay";
/// How far the delay delays, and the latency it reports.
pub const DELAY_LATENCY: u32 = 64;

/// What starts a saved state, so a blob from anything else is refused.
const STATE_TAG: &[u8; 8] = b"PHOSTEST";
const VOICES: usize = 8;

/// The built library, for a test that hosts it.
///
/// Cargo builds only the Rust half of a dependency for the tests that use
/// it, never the loadable library, so the first test in a run that asks
/// builds it here: `cargo build -p phosphor-test-plugin`, once per run,
/// into a target folder of its own, `target/test-plugin`. Its own because
/// where cargo keeps a test program inside the shared one is cargo's
/// business and has moved between versions, while a target folder's
/// `debug/` holding the finished library has not; and a folder nobody else
/// builds in never waits on the test run's own lock. Cargo's lock on it
/// keeps two test programs building at once from racing, and a build that
/// is already up to date costs a moment. A plain `cargo test` from a clean
/// checkout needs nothing else.
///
/// # Errors
///
/// Why the library is not there: the build's command, its output and the
/// path it was looked for at, so a failure on a machine nobody can reach
/// says what went wrong.
pub fn library() -> Result<std::path::PathBuf, String> {
    static BUILT: std::sync::OnceLock<Result<std::path::PathBuf, String>> = std::sync::OnceLock::new();
    BUILT.get_or_init(build).clone()
}

fn build() -> Result<std::path::PathBuf, String> {
    let name = format!("{}phosphor_test_plugin{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = manifest.join("../../target/test-plugin");
    let mut cargo = std::process::Command::new(env!("CARGO"));
    cargo
        .current_dir(manifest)
        // The folder is named on the command line; one named in the
        // environment for the outer run is not this build's.
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .args(["build", "-p", "phosphor-test-plugin", "--target-dir"])
        .arg(&target_dir);
    let path = target_dir.join("debug").join(name);
    let output = cargo.output().map_err(|e| format!("{cargo:?} did not start: {e}"))?;
    if output.status.success() && path.is_file() {
        return Ok(path);
    }
    Err(format!(
        "{cargo:?} ended {}; looked for {}\n--- stdout\n{}\n--- stderr\n{}",
        output.status,
        path.display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    ))
}

/// The built library, or the reason it is not there, as a test's failure.
fn built() -> std::path::PathBuf {
    library().unwrap_or_else(|why| panic!("the test plugin did not build: {why}"))
}

/// The library copied into `dir` as a `.clap` file, the way a plugin is
/// installed — what a scan of `dir` finds.
///
/// # Panics
///
/// When the library has not been built or cannot be copied: a test that
/// asked for it cannot go on without it.
#[must_use]
pub fn install_into(dir: &std::path::Path) -> std::path::PathBuf {
    let library = built();
    std::fs::create_dir_all(dir).expect("a folder for the test plugin");
    let path = dir.join("Phosphor Test.clap");
    std::fs::copy(&library, &path).expect("the test plugin copies");
    path
}

/// The library installed into `dir` as a VST3 bundle — `Phosphor
/// Test.vst3/Contents/<platform>/Phosphor Test[.so|.vst3]` — the shape a
/// VST3 host looks for.
///
/// # Panics
///
/// As [`install_into`].
#[must_use]
pub fn install_vst3_into(dir: &std::path::Path) -> std::path::PathBuf {
    let library = built();
    let bundle = dir.join("Phosphor Test.vst3");
    let (folder, file) = match std::env::consts::OS {
        "macos" => ("MacOS".to_string(), "Phosphor Test".to_string()),
        "windows" => (format!("{}-win", std::env::consts::ARCH), "Phosphor Test.vst3".to_string()),
        _ => (format!("{}-linux", std::env::consts::ARCH), "Phosphor Test.so".to_string()),
    };
    let binary = bundle.join("Contents").join(folder);
    std::fs::create_dir_all(&binary).expect("a bundle for the test plugin");
    std::fs::copy(&library, binary.join(file)).expect("the test plugin copies");
    bundle
}

// ── What the plugins are ──

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Sine,
    Gain,
    Delay,
}

pub(crate) struct ParamSpec {
    pub name: &'static CStr,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub stepped: bool,
    /// Takes a modulation (CLAP's parameter mod) on top of its value: the
    /// gain does, so a host's LFO can be heard moving it while the value —
    /// and the saved state — stay put; the sine's level does not, so a
    /// host has to move the value itself.
    pub modulatable: bool,
}

const SINE_PARAMS: [ParamSpec; 2] = [
    ParamSpec { name: c"level", min: 0.0, max: 1.0, default: 0.5, stepped: false, modulatable: false },
    ParamSpec { name: c"octave", min: -2.0, max: 2.0, default: 0.0, stepped: true, modulatable: false },
];
const GAIN_PARAMS: [ParamSpec; 1] =
    [ParamSpec { name: c"gain", min: -24.0, max: 12.0, default: 0.0, stepped: false, modulatable: true }];
const DELAY_PARAMS: [ParamSpec; 1] =
    [ParamSpec { name: c"mix", min: 0.0, max: 1.0, default: 1.0, stepped: false, modulatable: false }];

impl Kind {
    pub(crate) const ALL: [Self; 3] = [Self::Sine, Self::Gain, Self::Delay];

    pub(crate) fn params(self) -> &'static [ParamSpec] {
        match self {
            Self::Sine => &SINE_PARAMS,
            Self::Gain => &GAIN_PARAMS,
            Self::Delay => &DELAY_PARAMS,
        }
    }

    pub(crate) fn name(self) -> &'static CStr {
        match self {
            Self::Sine => c"Test Sine",
            Self::Gain => c"Test Gain",
            Self::Delay => c"Test Delay",
        }
    }

    pub(crate) fn is_instrument(self) -> bool {
        self == Self::Sine
    }

    /// What a control's value reads as.
    pub(crate) fn text(self, param: usize, value: f64) -> String {
        match (self, param) {
            (Self::Gain, 0) => format!("{value:.1} dB"),
            (Self::Sine, 1) => format!("{:+}", value.round() as i32),
            _ => format!("{:.0}%", value * 100.0),
        }
    }
}

impl ParamSpec {
    /// Steps of a stepped control, beyond the first position.
    pub(crate) fn step_count(&self) -> i32 {
        if self.stepped { (self.max - self.min).round() as i32 } else { 0 }
    }

    pub(crate) fn normalise(&self, plain: f64) -> f64 {
        ((plain - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }

    pub(crate) fn plain(&self, normalised: f64) -> f64 {
        self.min + normalised.clamp(0.0, 1.0) * (self.max - self.min)
    }
}

// ── The sound ──

#[derive(Clone, Copy, Default)]
struct Voice {
    key: i16,
    on: bool,
    velocity: f64,
    phase: f64,
    /// The key's own pressure, `0..=1`: full pressure doubles the voice,
    /// so a test hears exactly whether it arrived and on which note.
    pressure: f64,
}

/// One plugin's sound and controls, whichever standard is hosting it.
pub(crate) struct Dsp {
    pub kind: Kind,
    /// The controls, in their own units.
    pub values: [f64; 2],
    /// What a host's modulation adds to each, on top: heard, never saved.
    pub mods: [f64; 2],
    rate: f64,
    voices: [Voice; VOICES],
    /// The delay line, built when the plugin is activated.
    line: Vec<[f32; 2]>,
    at: usize,
}

impl Dsp {
    pub(crate) fn new(kind: Kind) -> Self {
        let mut values = [0.0; 2];
        for (value, spec) in values.iter_mut().zip(kind.params()) {
            *value = spec.default;
        }
        Self { kind, values, mods: [0.0; 2], rate: 48_000.0, voices: [Voice::default(); VOICES], line: Vec::new(), at: 0 }
    }

    pub(crate) fn activate(&mut self, rate: f64) {
        self.rate = rate;
        self.line = vec![[0.0; 2]; DELAY_LATENCY as usize];
        self.at = 0;
    }

    pub(crate) fn reset(&mut self) {
        self.voices = [Voice::default(); VOICES];
        self.line.iter_mut().for_each(|s| *s = [0.0; 2]);
    }

    pub(crate) fn note_on(&mut self, key: i16, velocity: f64) {
        let slot = self.voices.iter().position(|v| !v.on).unwrap_or(0);
        self.voices[slot] = Voice { key, on: true, velocity, phase: 0.0, pressure: 0.0 };
    }

    /// The pressure on `key`, for the voice playing it alone.
    pub(crate) fn press(&mut self, key: i16, pressure: f64) {
        for voice in self.voices.iter_mut().filter(|v| v.on && v.key == key) {
            voice.pressure = pressure;
        }
    }

    pub(crate) fn note_off(&mut self, key: i16) {
        for voice in self.voices.iter_mut().filter(|v| v.on && v.key == key) {
            voice.on = false;
        }
    }

    /// Whether silence in would be silence out with nothing in it moving:
    /// no note held, the gain always, the delay once its line is empty.
    /// What its CLAP build says when it asks to sleep.
    pub(crate) fn asleep(&self) -> bool {
        match self.kind {
            Kind::Sine => self.voices.iter().all(|v| !v.on),
            Kind::Gain => true,
            Kind::Delay => self.line.iter().all(|s| *s == [0.0; 2]),
        }
    }

    /// One frame of the plugin's output from one frame of input.
    pub(crate) fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        match self.kind {
            Kind::Sine => {
                let level = self.values[0];
                let octave = self.values[1].round();
                let mut sum = 0.0;
                for voice in self.voices.iter_mut().filter(|v| v.on) {
                    let hz = 440.0 * 2f64.powf((f64::from(voice.key) - 69.0 + 12.0 * octave) / 12.0);
                    let touch = 1.0 + voice.pressure;
                    sum += (voice.phase * std::f64::consts::TAU).sin() * voice.velocity * touch * level * 0.25;
                    voice.phase = (voice.phase + hz / self.rate).fract();
                }
                [sum as f32; 2]
            }
            Kind::Gain => {
                let spec = &GAIN_PARAMS[0];
                let db = (self.values[0] + self.mods[0]).clamp(spec.min, spec.max);
                let gain = 10f64.powf(db / 20.0) as f32;
                [input[0] * gain, input[1] * gain]
            }
            Kind::Delay => {
                let mix = self.values[0] as f32;
                if self.line.is_empty() {
                    return input;
                }
                let out = self.line[self.at];
                self.line[self.at] = input;
                self.at = (self.at + 1) % self.line.len();
                [out[0] * mix + input[0] * (1.0 - mix), out[1] * mix + input[1] * (1.0 - mix)]
            }
        }
    }

    /// The controls as the state both standards save.
    pub(crate) fn save(&self) -> Vec<u8> {
        let mut bytes = STATE_TAG.to_vec();
        for value in self.values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    /// [`Dsp::save`] read back; `false` for anything else.
    pub(crate) fn load(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() != 8 + 16 || &bytes[..8] != STATE_TAG {
            return false;
        }
        for (i, value) in self.values.iter_mut().enumerate() {
            let at = 8 + i * 8;
            *value = f64::from_le_bytes(bytes[at..at + 8].try_into().unwrap_or_default());
        }
        true
    }
}
