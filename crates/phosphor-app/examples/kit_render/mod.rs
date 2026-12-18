//! What the drum-kit listening examples share: playing a kit of the real
//! drum rack, writing what it plays to a WAV for the owner's ears, and the
//! few measurements printed beside each file.
//!
//! Included by path (`#[path = "kit_render/mod.rs"] mod kit_render;`) rather
//! than built as an example of its own.
//! Each example uses its own share of it, so what one leaves unused is not
//! dead code.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use phosphor_app::audio_file::{Depth, WavFile};
use phosphor_dsp::drum_rack::{self, DrumRack};
use phosphor_dsp::filter::Svf;
use phosphor_plugin::{MidiEvent, Plugin};

pub const RATE: f64 = 48_000.0;
const BLOCK: usize = 128;
/// Longest a single hit is rendered for; trailing silence is trimmed.
pub const HIT_SECONDS: f64 = 8.0;

/// The folder to write into: the first argument, or the kit's own folder
/// under `~/Desktop/phosphor-kits/`.
pub fn folder(name: &str) -> std::io::Result<PathBuf> {
    folder_in(std::env::args().nth(1).map(PathBuf::from), name)
}

/// The folder `given`, or the kit's own folder under
/// `~/Desktop/phosphor-kits/` when none is.
pub fn folder_in(given: Option<PathBuf>, name: &str) -> std::io::Result<PathBuf> {
    let folder = given.unwrap_or_else(|| {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        home.join("Desktop/phosphor-kits").join(name)
    });
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

fn rack(kit: &str) -> DrumRack {
    let kit = drum_rack::KIT_LABELS.iter().position(|&l| l == kit).expect("the kit is in the rack");
    let mut rack = DrumRack::new();
    rack.init(RATE, BLOCK);
    rack.set_parameter(drum_rack::P_KIT, drum_rack::kit_knob(kit));
    rack.reset();
    rack
}

/// `events` as (seconds, note, velocity) on `kit`, rendered for `seconds`.
pub fn render(kit: &str, events: &[(f64, u8, u8)], seconds: f64) -> Vec<f32> {
    let mut rack = rack(kit);
    let frames = (seconds * RATE) as usize;
    let mut out = Vec::with_capacity(frames + BLOCK);
    let mut block = vec![0.0f32; BLOCK];
    while out.len() < frames {
        let start = out.len();
        let due: Vec<MidiEvent> = events
            .iter()
            .filter_map(|&(at, note, velocity)| {
                let frame = (at * RATE).round() as usize;
                (start..start + BLOCK).contains(&frame).then(|| MidiEvent {
                    sample_offset: (frame - start) as u32,
                    status: 0x90,
                    data1: note,
                    data2: velocity,
                })
            })
            .collect();
        block.fill(0.0);
        rack.process(&[], &mut [&mut block], &due);
        out.extend_from_slice(&block);
    }
    out.truncate(frames);
    out
}

/// One track of a loop: a kit, and its hits as (seconds, note, velocity).
pub type Part<'a> = (&'a str, &'a [(f64, u8, u8)]);

/// Several parts, each on its own rack, rendered for `seconds` and mixed:
/// one track per kit, as a song would have them.
pub fn render_mix(parts: &[Part], seconds: f64) -> Vec<f32> {
    let mut out = vec![0.0f32; (seconds * RATE) as usize];
    for &(kit, events) in parts {
        for (o, x) in out.iter_mut().zip(render(kit, events, seconds)) {
            *o += x;
        }
    }
    out
}

/// When sixteenth `step` of `bar` falls at `bpm`, the off sixteenths pushed
/// `swing` of the way through their pair (0.5 is straight).
pub fn sixteenth(bpm: f64, swing: f64, bar: usize, step: usize) -> f64 {
    let pair = 60.0 / bpm / 2.0;
    let pairs = (bar * 16 + step) / 2;
    pairs as f64 * pair + if step % 2 == 1 { swing * pair } else { 0.0 }
}

/// Every one of a kit's `sounds` — (note, family, number, name) — at
/// velocity 127, written as `<note>-<family>-<nn>-<name>.wav` with what each
/// measures printed beside it.
pub fn write_sounds<'a>(
    kit: &str,
    sounds: impl Iterator<Item = (u8, &'a str, usize, &'a str)>,
    folder: &Path,
) -> std::io::Result<()> {
    println!("{:>4}  {:<30} {}", "note", "sound", measure_head());
    for (note, family, number, name) in sounds {
        let file = format!("{note}-{family}-{number:02}-{name}");
        let full = hit(kit, note, 127);
        write(&folder.join(format!("{file}.wav")), &full)?;
        println!("{note:>4}  {file:<30} {}", measure_row(&full));
    }
    Ok(())
}

/// A loop of `parts` written as `name`, rung out for two seconds after its
/// last hit, trimmed.
pub fn write_beat(parts: &[Part], name: &str, folder: &Path) -> std::io::Result<()> {
    let end = parts.iter().flat_map(|p| p.1.iter()).map(|h| h.0).fold(0.0, f64::max);
    let loop_ = render_mix(parts, end + 2.0);
    write(&folder.join(format!("{name}.wav")), &trim(loop_.clone()))?;
    println!("\n{name}: peak {:.1} dBFS", db(peak(&loop_)));
    Ok(())
}

/// One hit of `note` at `velocity`, trimmed.
pub fn hit(kit: &str, note: u8, velocity: u8) -> Vec<f32> {
    trim(render(kit, &[(0.0, note, velocity)], HIT_SECONDS))
}

/// Drop everything after the last sample above −90 dBFS, keeping 50 ms.
pub fn trim(mut x: Vec<f32>) -> Vec<f32> {
    let last = x.iter().rposition(|s| s.abs() > 3.2e-5).unwrap_or(0);
    x.truncate((last + (0.05 * RATE) as usize).min(x.len()));
    x
}

/// 48 kHz, 24-bit, mono, written under a `.part` name and renamed whole.
pub fn write(path: &Path, samples: &[f32]) -> std::io::Result<()> {
    let mut wav = WavFile::create(path, RATE as u32, 1, Depth::Int24)?;
    wav.write(samples)?;
    wav.close()?.commit()?;
    Ok(())
}

// ── Measuring ──

pub fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0f64, |a, &s| a.max(f64::from(s.abs())))
}

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// RMS over the part of the hit above −60 dB.
pub fn rms_heard(x: &[f32]) -> f64 {
    let n = ((decay_to(x, -60.0) * RATE) as usize).clamp(1, x.len());
    (x[..n].iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / n as f64).sqrt()
}

/// Seconds until the 1 ms peak envelope falls `db` under its top for good.
pub fn decay_to(x: &[f32], level_db: f64) -> f64 {
    const WIN: usize = 48;
    let env: Vec<f64> = x.chunks(WIN).map(peak).collect();
    let top = env.iter().copied().fold(0.0, f64::max);
    let floor = top * 10f64.powf(level_db / 20.0);
    let last = env.iter().rposition(|&e| e > floor).unwrap_or(0);
    (last + 1) as f64 * WIN as f64 / RATE
}

/// The strongest frequency from 30 Hz to 1.2 kHz in a Hann window from
/// 5 ms in — the body's pitch where a sound has one.
pub fn low_peak(x: &[f32]) -> f64 {
    let from = (0.005 * RATE) as usize;
    let w = &x[from.min(x.len())..(from + 8192).min(x.len())];
    let mut best = (0.0, 0.0);
    let mut hz = 30.0;
    while hz <= 1200.0 {
        let k = std::f64::consts::TAU * hz / RATE;
        let (mut re, mut im) = (0.0, 0.0);
        for (n, &s) in w.iter().enumerate() {
            let h = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / w.len() as f64).cos();
            re += f64::from(s) * h * (k * n as f64).cos();
            im += f64::from(s) * h * (k * n as f64).sin();
        }
        let m = re * re + im * im;
        if m > best.1 {
            best = (hz, m);
        }
        hz += 1.0;
    }
    best.0
}

/// Energy-weighted mean frequency, by a bank of band-passes a sixth of an
/// octave apart.
pub fn centroid(x: &[f32]) -> f64 {
    let (mut num, mut den) = (0.0, 0.0);
    let mut hz = 40.0;
    while hz < 20_000.0 {
        let mut band = Svf::new();
        let e: f64 = x.iter().map(|&s| band.bandpass(f64::from(s), hz, 2.0, RATE).powi(2)).sum();
        num += e * hz;
        den += e;
        hz *= 1.12;
    }
    num / den.max(1e-30)
}

/// The column heads for [`measure_row`].
pub fn measure_head() -> String {
    format!(
        "{:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>9}",
        "peak dB", "rms dB", "low Hz", "-20 dB s", "-40 dB s", "-60 dB s", "centroid"
    )
}

/// One line of what a hit measures.
pub fn measure_row(hit: &[f32]) -> String {
    format!(
        "{:>8.1} {:>8.1} {:>8.0} {:>8.3} {:>8.3} {:>8.3} {:>9.0}",
        db(peak(hit)),
        db(rms_heard(hit)),
        low_peak(hit),
        decay_to(hit, -20.0),
        decay_to(hit, -40.0),
        decay_to(hit, -60.0),
        centroid(hit),
    )
}
