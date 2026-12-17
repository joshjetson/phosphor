//! Render the Platinum Era drum kit to WAV files for listening, and print
//! what each sound measures.
//!
//!     cargo run --release -p phosphor-app --example platinum_era [-- <folder>]
//!
//! Writes into `~/Desktop/phosphor-kits/platinum-era/` unless a folder is
//! given: all sixty sounds at velocity 127 as
//! `<note>-<family>-<nn>-<name>.wav`, and `_beat-92bpm.wav`, a four-bar
//! 2000s-style hip hop loop at 92 BPM played through the real drum rack.
//! 48 kHz, 24-bit, mono, at the kit's own level — nothing is normalised, so
//! the files can be compared with each other. Each file is written under a
//! `.part` name and renamed when whole.

#[path = "kit_render/mod.rs"]
mod kit_render;

use kit_render::{db, folder, hit, measure_head, measure_row, peak, render, trim, write};
use phosphor_dsp::drum_rack;

const KIT: &str = "platinum";

/// Four bars at 92 BPM on a light 54% sixteenth swing: a kick that skips
/// ahead of the beat, the snare and a clap stacked on two and four, sixteenth
/// hats leaning on the downbeats, a ghost snare before the backbeat and an
/// open hat lifting the end of every second bar.
fn beat() -> Vec<(f64, u8, u8)> {
    const BPM: f64 = 92.0;
    const SWING: f64 = 0.54;
    const KICK: u8 = 36;
    const SNARE: u8 = 38;
    const CLAP: u8 = 39;
    const GHOST: u8 = 72;
    const HAT: u8 = 42;
    const OPEN: u8 = 46;
    let pair = 60.0 / BPM / 2.0;
    let at = |bar: usize, step: usize| {
        let pairs = (bar * 16 + step) / 2;
        pairs as f64 * pair + if step % 2 == 1 { SWING * pair } else { 0.0 }
    };
    let mut hits = Vec::new();
    for bar in 0..4 {
        let kicks: &[usize] = if bar % 2 == 0 { &[0, 3, 10] } else { &[0, 6, 9, 11] };
        for &step in kicks {
            hits.push((at(bar, step), KICK, if step == 0 { 124 } else { 110 }));
        }
        for step in [4, 12] {
            hits.push((at(bar, step), SNARE, 120));
            hits.push((at(bar, step), CLAP, 100));
        }
        hits.push((at(bar, 11), GHOST, 38));
        for step in 0..16 {
            if bar % 2 == 1 && step == 14 {
                hits.push((at(bar, step), OPEN, 100));
            } else if !(bar % 2 == 1 && step == 15) {
                let velocity = match step % 4 {
                    0 => 112,
                    2 => 90,
                    _ => 62,
                };
                hits.push((at(bar, step), HAT, velocity));
            }
        }
    }
    hits
}

fn main() -> std::io::Result<()> {
    let folder = folder("platinum-era")?;

    println!("{:>4}  {:<28} {}", "note", "sound", measure_head());
    for (note, family, number, name) in drum_rack::platinum_sounds() {
        let file = format!("{note}-{family}-{number:02}-{name}");
        let full = hit(KIT, note, 127);
        write(&folder.join(format!("{file}.wav")), &full)?;
        println!("{note:>4}  {file:<28} {}", measure_row(&full));
    }

    let hits = beat();
    let end = hits.iter().map(|h| h.0).fold(0.0, f64::max);
    let loop_ = render(KIT, &hits, end + 2.0);
    write(&folder.join("_beat-92bpm.wav"), &trim(loop_.clone()))?;
    println!("\n_beat-92bpm: peak {:.1} dBFS", db(peak(&loop_)));
    println!("written to {}", folder.display());
    Ok(())
}
