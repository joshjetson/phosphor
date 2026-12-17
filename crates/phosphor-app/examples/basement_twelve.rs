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

#[path = "kit_render/mod.rs"]
mod kit_render;

use kit_render::{db, folder, hit, measure_head, measure_row, peak, render, trim, write};
use phosphor_dsp::drum_rack;

const KIT: &str = "basement";
const GHOST_VELOCITY: u8 = 40;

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
    let folder = folder("basement-twelve")?;

    println!("{:>4}  {:<18} {}", "note", "sound", measure_head());
    for (note, name) in drum_rack::basement_sounds() {
        let full = hit(KIT, note, 127);
        write(&folder.join(format!("{note}-{name}.wav")), &full)?;
        println!("{note:>4}  {name:<18} {}", measure_row(&full));
        if name.starts_with("snare") {
            let ghost = hit(KIT, note, GHOST_VELOCITY);
            write(&folder.join(format!("{note}-{name}-ghost.wav")), &ghost)?;
            println!(
                "{:>4}  {:<18} {:>8.1}   (velocity {GHOST_VELOCITY}: {:+.1} dB against 127)",
                "",
                "  ghost",
                db(peak(&ghost)),
                db(peak(&ghost)) - db(peak(&full)),
            );
        }
    }

    let hits = beat();
    let end = hits.iter().map(|h| h.0).fold(0.0, f64::max);
    let loop_ = render(KIT, &hits, end + 2.0);
    write(&folder.join("_beat-90bpm.wav"), &trim(loop_.clone()))?;
    println!("\n_beat-90bpm: peak {:.1} dBFS", db(peak(&loop_)));
    println!("written to {}", folder.display());
    Ok(())
}
