//! Builds `src/juno/juno106_patches.bin` from the Juno-106 factory bank.
//!
//! ```text
//! cargo run -p phosphor-dsp --example j106_rom -- Factory_Patches.pat
//! cargo run -p phosphor-dsp --example j106_rom -- Factory_Patches.pat --check
//! ```
//!
//! ## Where the bytes come from
//!
//! `Factory_Patches.pat` from Edy Hinzen's "Juno-106 Connection",
//! <http://www.hinzen.de/midi/juno-106/Factory_Patches.pat> (plain HTTP; the
//! HTTPS address does not answer). 8,589 bytes,
//! SHA-256 `d9579f1cbb682022de3b7dd9582eeede14b38db64766808f89ecc7578959ecd1`,
//! SHA-1 `d3d1d9e043a92d865778b9db24296630994f6936`. With no hashing crate in
//! the tree, this program checks the file by its length and an FNV-1a-64 of
//! its bytes, `0x22c8b68fe5940144`, which those two digests were taken
//! beside.
//!
//! Two independent archives agree with it byte for byte in the patch data:
//! the KR-106 project's copy of the same bank, and the jarvik7 librarian's
//! `factory_patches.zip`, whose 128 records each match one row here in all
//! sixteen sliders (as exact multiples, the librarian's own scale) with the
//! same zeros. Only the bytes are taken from this file: its names were
//! edited by a user, so the factory names come from the list `patch.rs`
//! cites instead.
//!
//! ## What it does
//!
//! The file is 128 lines, A11 to A88 then B11 to B88, each eighteen hex
//! bytes and a name:
//!
//! ```text
//! 14 31 00 66 00 23 0D 3A 00 56 6C 03 31 2D 20 00 51 11,Brass Set 1
//! ```
//!
//! The eighteen bytes are the payload of the instrument's own patch dump
//! (`F0 41 30 0n pp … F7`): sixteen sliders 0-127 and the two switch bytes.
//! They are written out unchanged, 128 × 18 = 2,304 bytes, in bank order;
//! `juno/j106/patch.rs` reads them back with the byte map documented there.
//! The result's FNV-1a-64 is `0xa78dab9d5bafb386` (SHA-256
//! `394ae874da33aa63fa4833932fbf415546d2ad66b1b6b9a36315601799eeec21`).
//!
//! ## Checks
//!
//! The input's length and hash; every line for eighteen bytes; every slider
//! for 0-127; every first switch byte for exactly one octave bit and bit 7
//! clear; every second switch byte for bits 5-7 clear. A failure anywhere
//! aborts without writing.

use std::fmt::Write as _;

const PATCH_COUNT: usize = 128;
const PATCH_BYTES: usize = 18;
const SOURCE_LEN: usize = 8_589;
const SOURCE_FNV: u64 = 0x22c8_b68f_e594_0144;
const OUTPUT_FNV: u64 = 0xa78d_ab9d_5baf_b386;

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(1);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: j106_rom <Factory_Patches.pat> [--check]");
        std::process::exit(2);
    };
    let check_only = args.next().as_deref() == Some("--check");

    let raw = std::fs::read(&path).unwrap_or_else(|e| fail(&format!("{path}: {e}")));
    if raw.len() != SOURCE_LEN || fnv1a(&raw) != SOURCE_FNV {
        fail(&format!(
            "{path}: {} bytes, FNV {:#018x}; expected {SOURCE_LEN} bytes, FNV {SOURCE_FNV:#018x}",
            raw.len(),
            fnv1a(&raw)
        ));
    }

    let mut rom = Vec::with_capacity(PATCH_COUNT * PATCH_BYTES);
    let mut report = String::new();
    let lines: Vec<&[u8]> = raw.split(|&b| b == b'\n').filter(|l| !l.trim_ascii().is_empty()).collect();
    if lines.len() != PATCH_COUNT {
        fail(&format!("{path}: {} lines, expected {PATCH_COUNT}", lines.len()));
    }
    for (index, line) in lines.iter().enumerate() {
        let mut problem = |why: String| {
            let _ = writeln!(report, "  line {}: {why}", index + 1);
        };
        // The hex bytes run up to the comma; the name after it is not used.
        let data = line.split(|&b| b == b',').next().unwrap_or_default();
        let bytes: Vec<u8> = String::from_utf8_lossy(data)
            .split_whitespace()
            .filter_map(|h| u8::from_str_radix(h, 16).ok())
            .collect();
        if bytes.len() != PATCH_BYTES {
            problem(format!("{} bytes, expected {PATCH_BYTES}", bytes.len()));
            continue;
        }
        if let Some(slider) = bytes[..16].iter().position(|&b| b > 127) {
            problem(format!("slider {slider} is {}", bytes[slider]));
        }
        let (sw1, sw2) = (bytes[16], bytes[17]);
        if (sw1 & 0b111).count_ones() != 1 || sw1 & 0x80 != 0 {
            problem(format!("switch byte 1 {sw1:#04x} has no single octave, or bit 7 set"));
        }
        if sw2 & 0xE0 != 0 {
            problem(format!("switch byte 2 {sw2:#04x} has bits 5-7 set"));
        }
        rom.extend_from_slice(&bytes);
    }
    if !report.is_empty() {
        fail(&format!("problems:\n{report}"));
    }
    if fnv1a(&rom) != OUTPUT_FNV {
        fail(&format!("the bank hashes to {:#018x}, expected {OUTPUT_FNV:#018x}", fnv1a(&rom)));
    }
    println!("{PATCH_COUNT} patches, {} bytes, FNV {OUTPUT_FNV:#018x}", rom.len());

    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/juno/juno106_patches.bin");
    if check_only {
        match std::fs::read(&out) {
            Ok(existing) if existing == rom => println!("{} is up to date", out.display()),
            Ok(_) => fail(&format!("{} differs from the patch file", out.display())),
            Err(e) => fail(&format!("{}: {e}", out.display())),
        }
    } else if let Err(e) = std::fs::write(&out, &rom) {
        fail(&format!("{}: {e}", out.display()));
    } else {
        println!("wrote {}", out.display());
    }
}
