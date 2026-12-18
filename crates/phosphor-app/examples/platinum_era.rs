//! Render the Platinum Era drum kit to WAV files for listening, and print
//! what each sound measures.
//!
//!     cargo run --release -p phosphor-app --example platinum_era [-- <folder>]
//!
//! Writes into `~/Desktop/phosphor-kits/platinum-era/` unless a folder is
//! given: all eighty-eight sounds at velocity 127 as
//! `<note>-<family>-<nn>-<name>.wav`, and `_beat-92bpm.wav`, a four-bar
//! 2000s-style hip hop loop at 92 BPM played through the real drum rack.
//! 48 kHz, 24-bit, mono, at the kit's own level — nothing is normalised, so
//! the files can be compared with each other. Each file is written under a
//! `.part` name and renamed when whole.

#[path = "kit_render/mod.rs"]
mod kit_render;

use kit_render::{folder, sixteenth, write_beat, write_sounds};
use phosphor_dsp::drum_rack::{self, DrumKit, DrumRole as Role};

const KIT: &str = "platinum";

/// Four bars at 92 BPM on a light 54% sixteenth swing, on the sounds the kit
/// names for each part: a kick that skips ahead of the beat, the snare and a
/// clap stacked on two and four, sixteenth hats leaning on the downbeats, a
/// ghost snare before the backbeat and an open hat lifting the end of every
/// second bar.
fn beat() -> Vec<(f64, u8, u8)> {
    const BPM: f64 = 92.0;
    const SWING: f64 = 0.54;
    let part = |role| DrumKit::KitPlatinum.role_note(role).expect("the kit plays every part");
    let [kick, snare, clap, hat, open] =
        [Role::Kick, Role::Snare, Role::Clap, Role::ClosedHat, Role::OpenHat].map(part);
    let at = |bar, step| sixteenth(BPM, SWING, bar, step);
    let mut hits = Vec::new();
    for bar in 0..4 {
        let kicks: &[usize] = if bar % 2 == 0 { &[0, 3, 10] } else { &[0, 6, 9, 11] };
        for &step in kicks {
            hits.push((at(bar, step), kick, if step == 0 { 124 } else { 110 }));
        }
        for step in [4, 12] {
            hits.push((at(bar, step), snare, 120));
            hits.push((at(bar, step), clap, 100));
        }
        hits.push((at(bar, 11), snare, 38));
        for step in 0..16 {
            if bar % 2 == 1 && step == 14 {
                hits.push((at(bar, step), open, 100));
            } else if !(bar % 2 == 1 && step == 15) {
                let velocity = match step % 4 {
                    0 => 112,
                    2 => 90,
                    _ => 62,
                };
                hits.push((at(bar, step), hat, velocity));
            }
        }
    }
    hits
}

fn main() -> std::io::Result<()> {
    let folder = folder("platinum-era")?;

    write_sounds(KIT, drum_rack::platinum_sounds(), &folder)?;
    write_beat(&[(KIT, &beat())], "_beat-92bpm", &folder)?;
    println!("written to {}", folder.display());
    Ok(())
}
