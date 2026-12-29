//! The guard on the sound: every patch through one fixed phrase, hashed.

use super::*;

/// Every factory patch played through one fixed phrase, hashed: FNV-1a
/// over the exact bits of every output sample, both channels.
///
/// The phrase has no pitch bend and no mod wheel on purpose. It is the
/// proof that work done around this instrument — the code shared with the
/// Juno-106, and the speed-ups — leaves what an ordinary note sounds like
/// untouched to the bit, so it has to keep meaning that after the bender
/// arrives.
fn every_patch_fingerprint() -> u64 {
    const RATE: f64 = 48_000.0;
    const BLOCK: usize = 128;
    // (seconds, status, key, velocity): a low note, a chord over it, a
    // release mid-block, a short note after, and a tail.
    const PHRASE: &[(f64, u8, u8, u8)] = &[
        (0.000, 0x90, 48, 100),
        (0.150, 0x90, 60, 40),
        (0.150, 0x90, 64, 80),
        (0.150, 0x90, 67, 127),
        (0.403, 0x80, 48, 0),
        (0.500, 0x80, 60, 0),
        (0.501, 0x80, 64, 0),
        (0.502, 0x80, 67, 0),
        (0.600, 0x90, 72, 90),
        (0.700, 0x80, 72, 0),
    ];
    let total = (0.9 * RATE) as usize;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for pi in 0..PATCH_COUNT {
        let mut s = Juno60Synth::new();
        s.init(RATE, BLOCK);
        s.set_parameter(P_PATCH, patch_knob(pi));
        let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        let mut start = 0;
        while start < total {
            let n = BLOCK.min(total - start);
            let events: Vec<MidiEvent> = PHRASE
                .iter()
                .map(|&(at, status, data1, data2)| ((at * RATE) as usize, status, data1, data2))
                .filter(|&(frame, ..)| (start..start + n).contains(&frame))
                .map(|(frame, status, data1, data2)| MidiEvent {
                    sample_offset: (frame - start) as u32,
                    status,
                    data1,
                    data2,
                })
                .collect();
            s.process(&[], &mut [&mut left[..n], &mut right[..n]], &events);
            for sample in left[..n].iter().chain(&right[..n]) {
                for byte in sample.to_bits().to_le_bytes() {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(0x0100_0000_01b3);
                }
            }
            start += n;
        }
    }
    hash
}

/// The constant is the hash this phrase gives on the owner's Mac. It was
/// first taken before the Juno-60's code was split up to share its parts
/// with the Juno-106, and held through that work to the bit. It moved once,
/// on purpose, for four improvements together:
///
/// - the six voices start at the free-running phases of `JunoDco::for_voice`
///   rather than all at zero;
/// - a resonant ladder asks for the corner that cancels its loop's
///   half-sample delay (`ringing_at`), so a self-oscillating patch rings in
///   tune — 3% sharper at 1 kHz than it was, as much as it had been flat;
/// - the filter's gain comes from tables within 1e-5 of the `powf` and
///   `tan` it replaced, which cost two calls a voice a sample in a sweep;
/// - the vibrato's ratio is an `exp2` rather than a `powf`, the same value
///   to the last bit or two.
///
/// It moved again, on purpose, when the pulse was coupled into the filter
/// with no offset and the voice sum left through a 12 Hz coupling
/// capacitor: before, a narrowed pulse put a DC level on 31 of the 56
/// patches, thumping with the envelope and pushing the speakers. The
/// output trim rose with it (0.277 to 0.305), the DC having been counted as
/// loudness.
///
/// And once more when the output jack got a coupling of its own, after the
/// chorus: the chorus lines bend a lopsided wave into an offset the voice
/// sum's coupling cannot see — 1.6% of 68 SPACE 2's level, held. Its
/// corner is 5 Hz, so a bass's lowest notes keep their level.
///
/// macOS only: `sin`, `exp` and `powf` are not correctly rounded and their
/// last bits differ between platforms' maths libraries, so the same code
/// hashes differently elsewhere. The fingerprint example's `check` is the
/// cross-platform before-and-after proof; this is the one that runs with
/// every test pass.
#[cfg(target_os = "macos")]
#[test]
fn juno60_renders_are_unchanged() {
    assert_eq!(every_patch_fingerprint(), 0xad70_c69b_c2e6_be73, "a Juno-60 patch sounds different");
}
