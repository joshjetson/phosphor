//! Render the lo-fi drum kits — Late Night Tape, Dust Knock and Paper Room —
//! to WAV files for listening, and print what each sound measures.
//!
//!     cargo run --release -p phosphor-app --example lofi_kits [-- <kit> [<folder>]]
//!
//! With no kit named, renders all three, each into its own folder under
//! `~/Desktop/phosphor-kits/lofi/` (`late-night-tape`, `dust-knock`,
//! `paper-room`); name one (`tape`, `dust` or `paper`) to render only it,
//! into `<folder>` if one is given. Every sound at velocity 127 as
//! `<note>-<family>-<nn>-<name>.wav`, and `_beat-84bpm.wav`, a four-bar
//! laid-back loop on a loose swing played through the real drum rack.
//! 48 kHz, 24-bit, mono, at the kit's own level — nothing is normalised.
//! Each file is written under a `.part` name and renamed when whole.

#[path = "kit_render/mod.rs"]
mod kit_render;

use std::path::PathBuf;

use kit_render::{folder_in, sixteenth, write_beat, write_sounds};
use phosphor_dsp::drum_rack::{self, DrumKit, DrumRole as Role};

const BPM: f64 = 84.0;

/// Each kit's label in the rack, its folder, and the kit.
const KITS: [(&str, &str, DrumKit); 3] = [
    ("tape", "lofi/late-night-tape", DrumKit::KitTape),
    ("dust", "lofi/dust-knock", DrumKit::KitDust),
    ("paper", "lofi/paper-room", DrumKit::KitPaper),
];

/// A family's `k`th sound on `kit`, if it has that many.
fn nth(kit: DrumKit, family: &str, k: usize) -> Option<u8> {
    drum_rack::lofi_sounds(kit).filter(|s| s.1 == family).nth(k).map(|s| s.0)
}

/// Four bars at 84 BPM on a 60% sixteenth swing, played loose: every step a
/// few milliseconds off the grid by a fixed pattern, the snare dragging
/// behind the beat. The kick skips, the snare lands on two and four with a
/// clap under it where the kit has one, ghost snares, eighth hats with
/// sixteenths in the last bar, an open hat closing out every second bar, a
/// shaker on the off sixteenths and a found sound now and then.
fn beat(kit: DrumKit) -> Vec<(f64, u8, u8)> {
    const SWING: f64 = 0.6;
    const LOOSE_MS: [f64; 16] = [0.0, 4.0, -3.0, 6.0, 0.0, 5.0, -2.0, 7.0, 2.0, 3.0, -4.0, 6.0, 1.0, 4.0, -2.0, 8.0];
    const DRAG_MS: f64 = 18.0;
    let part = |role| kit.role_note(role);
    let kick = part(Role::Kick).expect("every lo-fi kit has a kick");
    let snare = part(Role::Snare).expect("every lo-fi kit has a snare");
    let hat = part(Role::ClosedHat).expect("every lo-fi kit has a closed hat");
    let (clap, open) = (part(Role::Clap), part(Role::OpenHat));
    let shaker = nth(kit, "shaker", 0);
    let percs = [nth(kit, "perc", 0), nth(kit, "perc", 1)];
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
            if let Some(clap) = clap {
                hits.push((at(bar, step, DRAG_MS + 6.0), clap, 84));
            }
        }
        if odd {
            hits.push((at(bar, 15, 6.0), snare, 40));
        } else {
            hits.push((at(bar, 9, 6.0), snare, 34));
        }
        for step in 0..16 {
            let closes_bar = odd && step == 14;
            match open.filter(|_| closes_bar) {
                Some(open) => hits.push((at(bar, step, 0.0), open, 96)),
                None if step % 2 == 0 || bar == 3 => {
                    let velocity = if step % 4 == 0 { 100 } else if step % 2 == 0 { 74 } else { 50 };
                    hits.push((at(bar, step, 0.0), hat, velocity));
                }
                None => {}
            }
            if let Some(shaker) = shaker.filter(|_| step % 2 == 1) {
                hits.push((at(bar, step, 3.0), shaker, if step % 4 == 3 { 76 } else { 58 }));
            }
        }
        if let Some(perc) = percs[bar % 2].filter(|_| bar > 0) {
            hits.push((at(bar, if odd { 6 } else { 14 }, 0.0), perc, 92));
        }
    }
    hits
}

fn main() -> std::io::Result<()> {
    let only = std::env::args().nth(1);
    let given = std::env::args().nth(2).map(PathBuf::from);
    for (label, name, kit) in KITS {
        if only.as_deref().is_some_and(|o| o != label) {
            continue;
        }
        let folder = folder_in(given.clone(), name)?;
        println!("\n===== {label}");
        write_sounds(label, drum_rack::lofi_sounds(kit), &folder)?;
        write_beat(&[(label, &beat(kit))], "_beat-84bpm", &folder)?;
        println!("written to {}", folder.display());
    }
    Ok(())
}
