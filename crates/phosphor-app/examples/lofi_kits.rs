//! Render the Lo-Fi drum kit to WAV files for listening, and print what each
//! sound measures.
//!
//!     cargo run --release -p phosphor-app --example lofi_kits [-- <folder>]
//!
//! Writes to `<folder>`, or `~/Desktop/phosphor-kits/lofi-kit/`: every sound
//! at velocity 127 as `<note>-<family>-<nn>-<name>.wav`, and
//! `_beat-84bpm.wav`, a four-bar laid-back loop on a loose swing played
//! through the real drum rack. 48 kHz, 24-bit, mono, at the kit's own level
//! — nothing is normalised. Each file is written under a `.part` name and
//! renamed when whole.

#[path = "kit_render/mod.rs"]
mod kit_render;

use kit_render::{folder, sixteenth, write_beat, write_sounds};
use phosphor_dsp::drum_rack::{self, DrumKit, DrumRole as Role};

const BPM: f64 = 84.0;

const KIT: DrumKit = DrumKit::KitLofi;

/// A family's `k`th sound.
fn nth(family: &str, k: usize) -> u8 {
    drum_rack::lofi_sounds().filter(|s| s.1 == family).nth(k).map(|s| s.0).expect("the kit has that many")
}

/// Four bars at 84 BPM on a 60% sixteenth swing, played loose: every step a
/// few milliseconds off the grid by a fixed pattern, the snare dragging
/// behind the beat. The kick skips, the snare lands on two and four with a
/// clap under it, ghost snares, eighth hats with sixteenths in the last
/// bar, an open hat closing out every second bar, a shaker on the off
/// sixteenths and a found sound now and then.
fn beat() -> Vec<(f64, u8, u8)> {
    const SWING: f64 = 0.6;
    const LOOSE_MS: [f64; 16] = [0.0, 4.0, -3.0, 6.0, 0.0, 5.0, -2.0, 7.0, 2.0, 3.0, -4.0, 6.0, 1.0, 4.0, -2.0, 8.0];
    const DRAG_MS: f64 = 18.0;
    let part = |role| KIT.role_note(role).expect("Lo-Fi plays every part a beat needs");
    let (kick, snare, clap) = (part(Role::Kick), part(Role::Snare), part(Role::Clap));
    let (hat, open) = (part(Role::ClosedHat), part(Role::OpenHat));
    let shaker = nth("shaker", 0);
    let percs = [nth("perc", 0), nth("perc", 1)];
    let at = |bar: usize, step: usize, late_ms: f64| sixteenth(BPM, SWING, bar, step) + (LOOSE_MS[step] + late_ms) * 0.001;
    let mut hits = Vec::new();
    for bar in 0..4 {
        let odd = bar % 2 == 1;
        let kicks: &[usize] = if odd { &[0, 3, 8, 10, 13] } else { &[0, 7, 10] };
        for &step in kicks {
            hits.push((at(bar, step, 0.0), kick, if step == 0 { 120 } else { 104 }));
        }
        for step in [4, 12] {
            hits.push((at(bar, step, DRAG_MS), snare, 118));
            hits.push((at(bar, step, DRAG_MS + 6.0), clap, 84));
        }
        if odd {
            hits.push((at(bar, 15, 6.0), snare, 40));
        } else {
            hits.push((at(bar, 9, 6.0), snare, 34));
        }
        for step in 0..16 {
            if odd && step == 14 {
                hits.push((at(bar, step, 0.0), open, 96));
            } else if step % 2 == 0 || bar == 3 {
                let velocity = if step % 4 == 0 { 100 } else if step % 2 == 0 { 74 } else { 50 };
                hits.push((at(bar, step, 0.0), hat, velocity));
            }
            if step % 2 == 1 {
                hits.push((at(bar, step, 3.0), shaker, if step % 4 == 3 { 76 } else { 58 }));
            }
        }
        if bar > 0 {
            hits.push((at(bar, if odd { 6 } else { 14 }, 0.0), percs[bar % 2], 92));
        }
    }
    hits
}

fn main() -> std::io::Result<()> {
    let folder = folder("lofi-kit")?;
    let label = KIT.label();
    write_sounds(label, drum_rack::lofi_sounds(), &folder)?;
    write_beat(&[(label, &beat())], "_beat-84bpm", &folder)?;
    println!("written to {}", folder.display());
    Ok(())
}
