//! Old songs export as they always did, to the byte: two songs saved before
//! sends became returns — one with the old `send_a` / `send_b` levels and
//! its two buses, one with no buses section at all — exported here as
//! `phosphor --export` exports them, and the files compared with what the
//! v0.3.155 release wrote for the same songs, by a hash of every byte.
//!
//! When an intended change to the sound makes these move, the change says
//! so and the hashes are taken again from the new files; until then a
//! moved hash is an old song that no longer sounds as its maker left it.
//!
//! Moved once, on purpose: every instrument's output got the coupling
//! capacitor the hardware has (`phosphor_dsp`'s `dc_block::Coupling`), so a
//! steady offset no longer reaches the mix. The coupling's 5 Hz corner
//! takes out what these songs' Juno-60, Jupiter-8, DX7 and synth carried
//! as offset and touches their lowest bass by about a tenth of a decibel
//! at 30 Hz, so every sample moves a little.
//!
//! Not on Windows: its maths library rounds `exp`, `sin` and `powf` in the
//! last bits differently from the macOS and Linux ones the hashes were
//! taken on, so the same song is a few ulps apart there and a byte hash
//! can't compare it. The guarantee is per platform, and macOS and Linux
//! keep it, as the instrument fingerprint guards do.

#![cfg(not(windows))]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use phosphor_app::export::headless::{export, Request};
use phosphor_app::render::Progress;

/// FNV-1a over 64 bits: enough to tell two files apart, with nothing to
/// depend on.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn exported(song: &str) -> u64 {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(song);
    let out: PathBuf = std::env::temp_dir().join(format!("phosphor-old-song-{}-{song}.wav", std::process::id()));
    let request = Request { session: &fixture, out: &out, brace: false, rate: None };
    export(&request, &Arc::new(Progress::default()), |_| {}, None).unwrap_or_else(|_| panic!("{song} did not export"));
    let bytes = std::fs::read(&out).expect("the export wrote its file");
    let _ = std::fs::remove_file(&out);
    hash(&bytes)
}

#[test]
fn an_old_song_with_two_sends_exports_as_v0_3_155_did() {
    assert_eq!(exported("v0_3_155_sends.phos"), 0x76bc_2e1e_3891_cb42, "the old song with sends no longer renders as it did");
}

#[test]
fn an_old_song_with_no_buses_exports_as_v0_3_155_did() {
    assert_eq!(exported("v0_3_155_no_buses.phos"), 0x3601_8ffb_a8b6_12b4, "the old song with no buses no longer renders as it did");
}

/// Three CS-80 tracks saved by v0.3.177, when the patch knob held 27
/// patches: A03, B07 with a lever moved by hand, and A11. The library banks
/// that came after are counted on past B16, so these open on the same
/// patches, the moved lever where it was, and export to the same bytes.
#[test]
fn an_old_cs80_song_exports_as_v0_3_177_did() {
    assert_eq!(exported("v0_3_177_cs80.phos"), 0x2689_057c_5083_5099, "the old CS-80 song no longer renders as it did");
}
