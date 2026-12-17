//! Render the Basement Twelve drum kit to WAV files for listening, and print
//! what each sound measures.
//!
//!     cargo run --release -p phosphor-app --example basement_twelve [-- <folder>]
//!
//! Writes into `~/Desktop/phosphor-kits/basement-twelve/` unless a folder is
//! given: every one of the kit's own sounds at velocity 127 as
//! `<note>-<name>.wav`, each snare again at velocity 40 as
//! `<note>-<name>-ghost.wav`, and `_beat-90bpm.wav`, a four-bar boom bap-style loop at
//! 90 BPM with 58% swing played through the real drum rack. 48 kHz, 24-bit,
//! mono, at the kit's own level — nothing is normalised, so the files can be
//! compared with each other. Each file is written under a `.part` name and
//! renamed when whole.

use std::path::{Path, PathBuf};

use phosphor_app::audio_file::{Depth, WavFile};
use phosphor_dsp::drum_rack::{self, DrumRack};
use phosphor_dsp::filter::Svf;
use phosphor_plugin::{MidiEvent, Plugin};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 128;
/// Longest a single hit is rendered for; trailing silence is trimmed.
const HIT_SECONDS: f64 = 4.0;
const GHOST_VELOCITY: u8 = 40;

fn rack() -> DrumRack {
    let kit = drum_rack::KIT_LABELS.iter().position(|&l| l == "basement").expect("the kit is in the rack");
    let mut rack = DrumRack::new();
    rack.init(RATE, BLOCK);
    rack.set_parameter(drum_rack::P_KIT, drum_rack::kit_knob(kit));
    rack.reset();
    rack
}

/// `events` as (seconds, note, velocity), rendered for `seconds`.
fn render(events: &[(f64, u8, u8)], seconds: f64) -> Vec<f32> {
    let mut rack = rack();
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

/// Drop everything after the last sample above −90 dBFS, keeping 50 ms.
fn trim(mut x: Vec<f32>) -> Vec<f32> {
    let last = x.iter().rposition(|s| s.abs() > 3.2e-5).unwrap_or(0);
    x.truncate((last + (0.05 * RATE) as usize).min(x.len()));
    x
}

fn write(path: &Path, samples: &[f32]) -> std::io::Result<()> {
    let mut wav = WavFile::create(path, RATE as u32, 1, Depth::Int24)?;
    wav.write(samples)?;
    wav.close()?.commit()?;
    Ok(())
}

// ── Measuring ──

fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0f64, |a, &s| a.max(f64::from(s.abs())))
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// RMS over the part of the hit above −60 dB.
fn rms_heard(x: &[f32]) -> f64 {
    let n = ((decay_to(x, -60.0) * RATE) as usize).clamp(1, x.len());
    (x[..n].iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / n as f64).sqrt()
}

/// Seconds until the 1 ms peak envelope falls `db` under its top for good.
fn decay_to(x: &[f32], level_db: f64) -> f64 {
    const WIN: usize = 48;
    let env: Vec<f64> = x.chunks(WIN).map(peak).collect();
    let top = env.iter().copied().fold(0.0, f64::max);
    let floor = top * 10f64.powf(level_db / 20.0);
    let last = env.iter().rposition(|&e| e > floor).unwrap_or(0);
    (last + 1) as f64 * WIN as f64 / RATE
}

/// The strongest frequency from 30 Hz to 1.2 kHz in a Hann window from
/// 5 ms in — the body's pitch where a sound has one.
fn low_peak(x: &[f32]) -> f64 {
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
fn centroid(x: &[f32]) -> f64 {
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

// ── The beat ──

/// Four bars at 90 BPM: kick, crack snare on two and four, closed hats on
/// the eighths a little softer off the beat, ghost notes, and an open hat
/// into the turnaround, all on a 58% sixteenth swing.
fn beat() -> Vec<(f64, u8, u8)> {
    const BPM: f64 = 90.0;
    const SWING: f64 = 0.58;
    let pair = 60.0 / BPM / 2.0; // one eighth note: two sixteenths
    let at = |bar: usize, step: usize| {
        let pairs = (bar * 16 + step) / 2;
        pairs as f64 * pair + if step % 2 == 1 { SWING * pair } else { 0.0 }
    };
    let mut hits = Vec::new();
    for bar in 0..4 {
        let last = bar == 3;
        for step in [0, 7, 10] {
            hits.push((at(bar, step), 36, 120));
        }
        if bar % 2 == 1 {
            hits.push((at(bar, 13), 36, 96));
        }
        for step in [4, 12] {
            hits.push((at(bar, step), 38, 118));
        }
        // Ghosts on the e and the a, soft.
        if bar % 2 == 1 {
            hits.push((at(bar, 9), 66, 44));
            hits.push((at(bar, 15), 38, 36));
        }
        for step in (0..16).step_by(2) {
            if last && step == 14 {
                hits.push((at(bar, step), 46, 92));
            } else {
                hits.push((at(bar, step), 42, if step % 4 == 0 { 96 } else { 64 }));
            }
        }
    }
    hits
}

fn main() -> std::io::Result<()> {
    let folder = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        home.join("Desktop/phosphor-kits/basement-twelve")
    });
    std::fs::create_dir_all(&folder)?;

    println!(
        "{:>4}  {:<18} {:>8} {:>8} {:>8} {:>8} {:>8} {:>9}",
        "note", "sound", "peak dB", "rms dB", "low Hz", "-20 dB s", "-60 dB s", "centroid"
    );
    for (note, name) in drum_rack::basement_sounds() {
        let hit = trim(render(&[(0.0, note, 127)], HIT_SECONDS));
        write(&folder.join(format!("{note}-{name}.wav")), &hit)?;
        println!(
            "{note:>4}  {name:<18} {:>8.1} {:>8.1} {:>8.0} {:>8.3} {:>8.3} {:>9.0}",
            db(peak(&hit)),
            db(rms_heard(&hit)),
            low_peak(&hit),
            decay_to(&hit, -20.0),
            decay_to(&hit, -60.0),
            centroid(&hit),
        );
        if name.starts_with("snare") {
            let ghost = trim(render(&[(0.0, note, GHOST_VELOCITY)], HIT_SECONDS));
            write(&folder.join(format!("{note}-{name}-ghost.wav")), &ghost)?;
            println!(
                "{:>4}  {:<18} {:>8.1}   (velocity {GHOST_VELOCITY}: {:+.1} dB against 127)",
                "",
                "  ghost",
                db(peak(&ghost)),
                db(peak(&ghost)) - db(peak(&hit)),
            );
        }
    }

    let hits = beat();
    let end = hits.iter().map(|h| h.0).fold(0.0, f64::max);
    let loop_ = render(&hits, end + 2.0);
    write(&folder.join("_beat-90bpm.wav"), &trim(loop_.clone()))?;
    println!("\n_beat-90bpm: peak {:.1} dBFS", db(peak(&loop_)));
    println!("written to {}", folder.display());
    Ok(())
}
