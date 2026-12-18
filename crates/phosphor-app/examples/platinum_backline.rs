//! Render the Platinum Backline drum kit to WAV files for listening, and
//! print what each sound measures.
//!
//!     cargo run --release -p phosphor-app --example platinum_backline [-- <folder> [family]]
//!
//! Writes into `~/Desktop/phosphor-kits/platinum-backline/` unless a folder
//! is given: all eighty-eight sounds at velocity 127 as
//! `<note>-<family>-<nn>-<name>.wav` — or one family's, when one is named —
//! and `_beat-92bpm.wav`, a four-bar loop at 92 BPM: Platinum Era's kick,
//! snare, clap and hats on one rack and Backline's 808 bass line,
//! percussion, shaker, rim, cowbell and cymbals on another, mixed as two
//! tracks. 48 kHz, 24-bit, mono, at the kits' own level — nothing is
//! normalised. Each file is written under a `.part` name and renamed when
//! whole.

#[path = "kit_render/mod.rs"]
mod kit_render;

use kit_render::{folder, sixteenth, write_beat, write_sounds};
use phosphor_dsp::drum_rack::{self, DrumKit, DrumRole as Role};

const KIT: &str = "backline";
const BPM: f64 = 92.0;
const SWING: f64 = 0.54;

fn at(bar: usize, step: usize) -> f64 {
    sixteenth(BPM, SWING, bar, step)
}

/// The note of Backline's sound `name` in `family`.
fn sound(family: &str, name: &str) -> u8 {
    drum_rack::backline_sounds()
        .find(|s| s.1 == family && s.3 == name)
        .unwrap_or_else(|| panic!("no {family} {name}"))
        .0
}

/// Platinum Era's part: the kick skipping ahead of the beat, snare and clap
/// on two and four, eighth hats leaning on the downbeats.
fn drums() -> Vec<(f64, u8, u8)> {
    let part = |role| DrumKit::KitPlatinum.role_note(role).expect("Platinum Era plays every part");
    let [kick, snare, clap, hat] = [Role::Kick, Role::Snare, Role::Clap, Role::ClosedHat].map(part);
    let mut hits = Vec::new();
    for bar in 0..4 {
        for &step in if bar % 2 == 0 { &[0, 10][..] } else { &[0, 7, 10][..] } {
            hits.push((at(bar, step), kick, 118));
        }
        for step in [4, 12] {
            hits.push((at(bar, step), snare, 118));
            hits.push((at(bar, step), clap, 96));
        }
        for step in (0..16).step_by(2) {
            hits.push((at(bar, step), hat, if step % 4 == 0 { 100 } else { 72 }));
        }
    }
    hits
}

/// Backline's part: an 808 line under the kick — the classic glide through
/// the bar, the short one answering — sixteenth shakers, a woodblock and a
/// conga on the off-beats, a rim and a cowbell, a crash on the one and a
/// ride in the last bar.
fn backline() -> Vec<(f64, u8, u8)> {
    let (glide, short) = (sound("808", "glide"), sound("808", "short"));
    let shaker = sound("shaker", "egg");
    let (conga, wood) = (sound("perc", "tumba"), sound("perc", "woodblock"));
    let crash = DrumKit::KitBackline.role_note(Role::Crash).expect("a crash");
    let ride = DrumKit::KitBackline.role_note(Role::Ride).expect("a ride");
    let rim = DrumKit::KitBackline.role_note(Role::Rim).expect("a rim");
    let cowbell = sound("cowbell", "stick-bell");
    let _ = sound;
    let mut hits = Vec::new();
    for bar in 0..4 {
        hits.push((at(bar, 0), glide, 120));
        hits.push((at(bar, 10), short, 104));
        if bar % 2 == 1 {
            hits.push((at(bar, 7), short, 96));
        }
        for step in 0..16 {
            hits.push((at(bar, step), shaker, if step % 2 == 0 { 92 } else { 64 }));
        }
        for step in [3, 11] {
            hits.push((at(bar, step), wood, 84));
        }
        hits.push((at(bar, 14), conga, 90));
        hits.push((at(bar, 6), rim, 80));
        if bar == 2 {
            hits.push((at(bar, 8), cowbell, 88));
        }
        if bar == 3 {
            for step in (0..16).step_by(4) {
                hits.push((at(bar, step), ride, 90));
            }
        }
    }
    hits.push((at(0, 0), crash, 110));
    hits
}

fn main() -> std::io::Result<()> {
    let folder = folder("platinum-backline")?;
    let only = std::env::args().nth(2);
    write_sounds(KIT, drum_rack::backline_sounds().filter(|s| only.as_deref().is_none_or(|f| f == s.1)), &folder)?;
    if only.is_none() {
        write_beat(&[("platinum", &drums()), (KIT, &backline())], "_beat-92bpm", &folder)?;
    }
    println!("written to {}", folder.display());
    Ok(())
}
