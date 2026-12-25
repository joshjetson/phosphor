//! The chord knob: what each setting spells, how the bigger chords are
//! voiced, and that a session saved with the old 7ths knob plays exactly as
//! it did.

use super::tests::{off, on, BLOCK, SR};
use super::*;

/// A fixed performance in `mode`, every note and knob turn from a seeded
/// sequence, played through a fresh device: every event it sends, hashed.
/// Each knob the old 7ths knob touched — the knob itself, its voicing key,
/// a turn while keys are down — is in it, and plays and laps go by.
fn performance(mode: f32, keys: (u8, u8), params: &[(usize, f32)]) -> (u64, usize) {
    let mut d = Tonnetz::new();
    d.init(f64::from(SR), BLOCK as usize);
    d.set_parameter(TONNETZ_MODE_PARAM, mode);
    for &(p, v) in params {
        d.set_parameter(p, v);
    }
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut count = 0;
    let mut mix = |out: &[MidiEvent]| {
        count += out.len();
        for ev in out {
            for byte in ev.sample_offset.to_le_bytes().into_iter().chain([ev.status, ev.data1, ev.data2]) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
            }
        }
    };
    let mut held: Vec<u8> = Vec::new();
    let mut out = Vec::with_capacity(512);
    let mut ctx = MidiFxContext::bare(SR, BLOCK);
    let span = u64::from(keys.1 - keys.0 + 1);
    for block in 0..600 {
        let mut input = Vec::new();
        for _ in 0..next(3) {
            let at = next(u64::from(BLOCK)) as u32;
            match next(10) {
                0..=4 if held.len() < 6 => {
                    let key = keys.0 + next(span) as u8;
                    if !held.contains(&key) {
                        held.push(key);
                        input.push(MidiEvent { data2: 40 + next(80) as u8, ..on(at, key) });
                    }
                }
                0..=7 if !held.is_empty() => {
                    let key = held.remove(next(held.len() as u64) as usize);
                    input.push(off(at, key));
                }
                _ => {}
            }
        }
        input.sort_by_key(|e| e.sample_offset);
        match next(40) {
            0 => d.set_parameter(TONNETZ_SEVENTHS_PARAM, next(2) as f32),
            1 => d.set_parameter(TONNETZ_BASS_PARAM, next(3) as f32),
            2 => d.set_parameter(TONNETZ_VOICING_PARAM, next(2) as f32),
            _ => {}
        }
        // Stopped for a while, then playing in laps of 64 blocks.
        ctx.playing = block >= 200;
        ctx.first_tick = i64::from((block % 64) * 100);
        out.clear();
        d.process(&input, &mut out, &ctx);
        mix(&out);
    }
    out.clear();
    let input: Vec<MidiEvent> = held.iter().map(|&k| off(0, k)).collect();
    d.process(&input, &mut out, &ctx);
    d.flush(&mut out);
    mix(&out);
    (hash, count)
}

/// Every mode, 7ths off and on, played with the knobs around it: the
/// events are the ones the device sent before the chord knob came, so a
/// session saved with 7ths off or on plays note for note as it did.
#[test]
fn the_old_sevenths_play_as_they_always_did() {
    let cases: [(&str, f32, (u8, u8), &[(usize, f32)]); 10] = [
        ("simple", 0.0, (36, 96), &[]),
        ("simple 7ths", 0.0, (36, 96), &[(TONNETZ_SEVENTHS_PARAM, 1.0), (TONNETZ_BASS_PARAM, 1.0)]),
        ("layers", 1.0, (21, 108), &[]),
        ("layers 7ths", 1.0, (21, 108), &[(TONNETZ_SEVENTHS_PARAM, 1.0)]),
        ("pads", 2.0, (11, 88), &[]),
        ("pads 7ths", 2.0, (11, 88), &[(TONNETZ_SEVENTHS_PARAM, 1.0), (TONNETZ_LATCH_PARAM, 1.0)]),
        ("grid", 3.0, (36, 96), &[]),
        ("grid 7ths", 3.0, (36, 96), &[(TONNETZ_SEVENTHS_PARAM, 1.0), (TONNETZ_BASS_PARAM, 2.0)]),
        ("stack", 3.0, (36, 96), &[(TONNETZ_KEYS_PARAM, 1.0)]),
        ("stack 7ths", 3.0, (36, 96), &[(TONNETZ_KEYS_PARAM, 1.0), (TONNETZ_SEVENTHS_PARAM, 1.0)]),
    ];
    let heard: Vec<String> =
        cases.iter().map(|(name, mode, keys, params)| {
            let (hash, count) = performance(*mode, *keys, params);
            format!("{name}: {count} {hash:016x}")
        }).collect();
    let want = [
        "simple: 1239 4da3b4f6202c111d",
        "simple 7ths: 1305 14f5f5c07e49cb40",
        "layers: 1190 131b334f3c6a45e3",
        "layers 7ths: 1196 e8708568bd23803a",
        "pads: 688 be1573a51bed2a63",
        "pads 7ths: 696 4aa97d2f91fbb6b4",
        "grid: 2067 398926dc2851e1ed",
        "grid 7ths: 2145 9233b7ebf069081e",
        "stack: 1613 66814df99fce4857",
        "stack 7ths: 1619 f110e6dec63dfff9",
    ];
    assert_eq!(heard, want, "\n{}", heard.join("\n"));
}
