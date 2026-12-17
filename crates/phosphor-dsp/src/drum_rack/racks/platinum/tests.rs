//! Platinum Era: the layout, the hi-hat, the panel, the loudness and the
//! real-time contract.

use super::super::super::tests::{decay_time, level_param, note_on, peak, strike, strongest, SR};
use super::super::super::*;
use super::super::kit_basement_tests::bands;
use super::{pad, Family, FIRST, PER_FAMILY};
use crate::level::saturation_input;

const KIT: usize = 19;

/// Every note the kit plays.
fn mapped() -> impl Iterator<Item = u8> {
    (0u8..128).filter(|&n| pad(n).is_some())
}

/// The kit's own notes.
fn own() -> std::ops::Range<u8> {
    FIRST..FIRST + (Family::ALL.len() * PER_FAMILY) as u8
}

/// The note a family's `k`th sound sits on.
fn note_of(family: Family, k: usize) -> u8 {
    let f = Family::ALL.iter().position(|&x| x == family).unwrap();
    FIRST + (f * PER_FAMILY + k) as u8
}

/// `notes` struck together at full velocity on one sample, rendered for
/// `seconds` through the real rack.
fn together(notes: &[u8], seconds: f64, knobs: &[(usize, f32)]) -> Vec<f32> {
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    for &(index, value) in knobs {
        rack.set_parameter(index, value);
    }
    let hits: Vec<MidiEvent> = notes.iter().map(|&n| note_on(n, 127, 0)).collect();
    let blocks = (seconds * SR / 256.0) as usize;
    let mut out = Vec::with_capacity(blocks * 256);
    let mut block = vec![0.0f32; 256];
    for b in 0..blocks {
        block.fill(0.0);
        rack.process(&[], &mut [&mut block], if b == 0 { &hits } else { &[] });
        out.extend_from_slice(&block);
    }
    out
}

#[test]
fn the_kit_is_appended_after_basement_twelve() {
    assert_eq!(KIT_COUNT, 20);
    assert_eq!(KIT_LABELS[KIT], "platinum");
    assert_eq!(DrumKit::from_index(KIT), DrumKit::KitPlatinum);
    assert_eq!(DrumKit::KitPlatinum.index(), KIT);
    assert_eq!(DrumKit::from_index(18), DrumKit::KitBasement, "the kits before it kept their places");
    assert_eq!(DrumKit::from_param(kit_knob(KIT)), DrumKit::KitPlatinum);
}

/// One family per octave from middle C, in the order the panel names them,
/// and twelve sounds in each.
#[test]
fn one_family_per_octave_from_middle_c() {
    assert_eq!(FIRST, 60);
    for (f, &family) in Family::ALL.iter().enumerate() {
        assert_eq!(family.sounds().len(), PER_FAMILY);
        for k in 0..PER_FAMILY {
            let note = FIRST + (f * PER_FAMILY + k) as u8;
            assert_eq!(pad(note), Some((family, k)), "note {note}");
        }
    }
    let listed: Vec<&str> = super::sounds().map(|(_, family, _, _)| family).collect();
    let expected: Vec<&str> =
        Family::ALL.iter().flat_map(|f| std::iter::repeat_n(f.name(), PER_FAMILY)).collect();
    assert_eq!(listed, expected);
}

/// The General MIDI drum notes play one sound of their family, sample for
/// sample: an alias, not a second sound. Every other note is silent.
#[test]
fn general_midi_notes_alias_their_family() {
    const ALIASES: [(u8, Family); 8] = [
        (35, Family::Kick),
        (36, Family::Kick),
        (38, Family::Snare),
        (39, Family::Clap),
        (40, Family::Snare),
        (42, Family::Hat),
        (44, Family::Hat),
        (46, Family::Open),
    ];
    for (gm, family) in ALIASES {
        let (f, k) = pad(gm).unwrap_or_else(|| panic!("note {gm} is silent"));
        assert_eq!(f, family, "note {gm}");
        let a = strike(KIT, gm, 110, 0.3, &[]);
        assert!(peak(&a) > 0.005, "note {gm} is silent");
        assert_eq!(a, strike(KIT, note_of(family, k), 110, 0.3, &[]), "note {gm}");
    }
    // The two kicks, the two snares and the two hats are different sounds.
    assert_ne!(pad(35), pad(36));
    assert_ne!(pad(38), pad(40));
    assert_ne!(pad(42), pad(44));
    assert_eq!(mapped().count(), 60 + ALIASES.len());
}

#[test]
fn notes_off_the_map_are_silent_and_take_no_voice() {
    for note in 0u8..128 {
        let x = strike(KIT, note, 127, 0.05, &[]);
        if pad(note).is_some() {
            assert!(peak(&x) > 0.001, "note {note} should sound");
        } else {
            assert_eq!(peak(&x), 0.0, "note {note} should be silent");
        }
    }
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    let mut out = vec![0.0f32; 256];
    // Kicks and snares: nothing that chokes anything.
    let busy: Vec<u8> = own().take(16).collect();
    let hits: Vec<MidiEvent> = busy.iter().map(|&n| note_on(n, 127, 0)).collect();
    rack.process(&[], &mut [&mut out], &hits);
    let silent: Vec<MidiEvent> = (0u8..128).filter(|&n| pad(n).is_none()).map(|n| note_on(n, 127, 0)).collect();
    rack.process(&[], &mut [&mut out], &silent);
    assert!(rack.voices.iter().all(|v| busy.contains(&v.note)), "a silent note took a voice");
}

/// Peak over the RMS of everything above −40 dB, in dB: how hard a sound
/// was squeezed, which is a different sound and not a different level.
fn crest(x: &[f32]) -> f64 {
    let n = ((decay_time(x, -40.0) * SR) as usize).clamp(1, x.len());
    let rms = (x[..n].iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / n as f64).sqrt();
    20.0 * (f64::from(peak(x)) / rms.max(1e-12)).log10()
}

/// No two of the sixty are one sound at two pitches or two levels: every
/// pair differs in spectral shape by several dB across the bands, or in how
/// long it rings — to −20 dB, or to −40, which is where a gated sound and
/// one left to ring part company — or in how hard it was compressed.
#[test]
fn every_sound_is_its_own() {
    let rendered: Vec<(u8, Vec<f64>, [f64; 2], f64)> = own()
        .map(|note| {
            let x = strike(KIT, note, 127, 1.5, &[]);
            (note, bands(&x), [decay_time(&x, -20.0), decay_time(&x, -40.0)], crest(&x))
        })
        .collect();
    for (i, (a, ba, da, ca)) in rendered.iter().enumerate() {
        for (b, bb, db, cb) in &rendered[i + 1..] {
            let shape = (ba.iter().zip(bb).map(|(x, y)| (x - y).powi(2)).sum::<f64>() / ba.len() as f64).sqrt();
            let ring = (0..2).map(|k| (da[k] / db[k]).max(db[k] / da[k])).fold(0.0, f64::max);
            let squeeze = (ca - cb).abs();
            assert!(
                shape > 2.5 || ring > 1.4 || squeeze > 3.0,
                "notes {a} and {b} are too alike: {shape:.1} dB apart, rings {da:.3?}/{db:.3?} s, crests {ca:.1}/{cb:.1} dB"
            );
        }
    }
}

/// The long sounds are heard to the end of their own decay rather than cut
/// off by the rack: each takes as long as it was built to reach −60 dB, and
/// fades the last 20 dB of the way rather than stopping.
#[test]
fn the_long_sounds_ring_out() {
    for (family, k, at_least) in [(Family::Open, 9, 1.2), (Family::Open, 10, 1.4), (Family::Open, 11, 1.4), (Family::Kick, 11, 0.5), (Family::Clap, 11, 0.4)] {
        let note = note_of(family, k);
        let x = strike(KIT, note, 127, 4.0, &[]);
        let (forty, sixty) = (decay_time(&x, -40.0), decay_time(&x, -60.0));
        assert!(sixty > at_least, "note {note} reached −60 dB after {sixty:.3} s");
        assert!(sixty - forty > 0.02, "note {note} stopped rather than faded: {forty:.3} → {sixty:.3} s");
    }
}

/// What DECAY shortens against is the sound's real length: the −40 dB time
/// each recipe declares is within a quarter of what it measures.
#[test]
fn every_declared_length_is_measured() {
    for note in own() {
        let (family, k) = pad(note).unwrap();
        let declared = family.sounds()[k].length;
        let measured = decay_time(&strike(KIT, note, 127, 3.0, &[]), -40.0);
        let ratio = measured / declared;
        assert!((0.75..1.33).contains(&ratio), "note {note}: declared {declared:.3} s, measures {measured:.3} s");
    }
}

/// Any hat takes the hi-hat from a ringing open one — the closed hats, the
/// General MIDI hat notes, and another open hat — and a clap takes nothing.
#[test]
fn the_kit_has_one_hi_hat() {
    let open = note_of(Family::Open, 11);
    let other_open = note_of(Family::Open, 9);
    for cut in [note_of(Family::Hat, 0), note_of(Family::Hat, 11), 42, 44, 46, other_open] {
        let mut rack = DrumRack::new();
        rack.init(SR, 256);
        rack.set_parameter(P_KIT, kit_knob(KIT));
        let mut out = vec![0.0f32; 256];
        rack.process(&[], &mut [&mut out], &[note_on(open, 127, 0)]);
        rack.process(&[], &mut [&mut out], &[note_on(cut, 127, 0)]);
        assert!(
            rack.voices.iter().any(|v| v.note == open && v.choked_at.is_finite()),
            "note {cut} did not choke the open hat"
        );
    }
    // And it is heard to stop: the tightest closed hat is over in 60 ms, and
    // 100 ms after it the open hat is gone too.
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    let mut out = vec![0.0f32; 256];
    let mut tail = 0.0f32;
    for block in 0..60 {
        let events: &[MidiEvent] = match block {
            0 => &[note_on(open, 127, 0)],
            20 => &[note_on(note_of(Family::Hat, 0), 127, 0)],
            _ => &[],
        };
        out.fill(0.0);
        rack.process(&[], &mut [&mut out], events);
        if block >= 40 {
            tail = tail.max(peak(&out));
        }
    }
    let alone = strike(KIT, open, 127, 0.35, &[]);
    let uncut = peak(&alone[40 * 256..]);
    assert!(tail < uncut * 0.1, "the open hat rang on at {tail:.5} after the closed one; alone {uncut:.5}");
    // A clap on top of an open hat leaves it alone.
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    let mut out = vec![0.0f32; 256];
    rack.process(&[], &mut [&mut out], &[note_on(open, 127, 0), note_on(note_of(Family::Clap, 5), 127, 1)]);
    assert!(rack.voices.iter().any(|v| v.note == open && v.active && v.choked_at.is_infinite()));
}

/// Velocity 40 is a ghost note, well down, on the sampler-era curve.
#[test]
fn velocity_reaches_down_to_a_ghost_note() {
    let snare = note_of(Family::Snare, 6);
    let full = peak(&strike(KIT, snare, 127, 0.3, &[]));
    let ghost = peak(&strike(KIT, snare, 40, 0.3, &[]));
    let down = 20.0 * (ghost / full).log10();
    assert!((-20.0..-15.0).contains(&down), "velocity 40 is {down:.1} dB");
}

/// Each sound answers its own family's fader and no other, and that fader is
/// live.
#[test]
fn every_family_answers_its_own_strip() {
    let machine = DrumKit::KitPlatinum;
    for family in Family::ALL {
        let note = note_of(family, 3);
        let own = level_param(instrument_of(note, machine));
        assert!(machine.is_live(own), "{} plays from a dead fader", family.name());
        assert_eq!(peak(&strike(KIT, note, 127, 0.2, &[(own, 0.0)])), 0.0, "{}", family.name());
        let other = if own == P_BD_LEVEL { P_SD_LEVEL } else { P_BD_LEVEL };
        assert_eq!(strike(KIT, note, 127, 0.2, &[(other, 0.0)]), strike(KIT, note, 127, 0.2, &[]), "{}", family.name());
    }
}

/// TUNE on the kick and snare strips is a sampler's pitch slider: the sound
/// comes out higher and shorter together.
#[test]
fn tune_moves_pitch_and_length_together() {
    let kick = note_of(Family::Kick, 10);
    let low = strike(KIT, kick, 127, 2.0, &[(P_BD_TUNE, 0.0)]);
    let high = strike(KIT, kick, 127, 2.0, &[(P_BD_TUNE, 1.0)]);
    let from = (0.15 * SR) as usize;
    let pitch = |x: &[f32]| strongest(&x[from..from + 8192], 25.0, 80.0, 0.25);
    let ratio = pitch(&high) / pitch(&low);
    assert!((ratio - 1.32).abs() < 0.06, "pitch moved by {ratio:.3}");
    assert!(decay_time(&high, -40.0) < decay_time(&low, -40.0) / 1.2);
}

/// DECAY from the centre up plays the whole sound, sample for sample; below
/// it, the sound is shortened, more the further down.
#[test]
fn decay_only_shortens() {
    let open = note_of(Family::Open, 10);
    let whole = strike(KIT, open, 127, 2.0, &[]);
    assert_eq!(whole, strike(KIT, open, 127, 2.0, &[(P_OH_DECAY, 1.0)]));
    let half = decay_time(&strike(KIT, open, 127, 2.0, &[(P_OH_DECAY, 0.25)]), -40.0);
    let least = decay_time(&strike(KIT, open, 127, 2.0, &[(P_OH_DECAY, 0.0)]), -40.0);
    let full = decay_time(&whole, -40.0);
    assert!(half < full * 0.75 && least < half * 0.6, "{full:.3} → {half:.3} → {least:.3} s");
}

/// The rack's ceiling holds with the kit at its loudest: every sound alone,
/// and one of each family struck on one sample, at full velocity — the
/// worst a quantised fill does — clear −1 dBFS with the output saturator
/// working less than 2 dB, as every other kit does.
#[test]
fn the_kit_stays_under_the_ceiling() {
    const TARGET: f32 = 0.891;
    let mut worst = (0.0f32, String::new());
    let mut check = |x: &[f32], what: String| {
        let p = peak(x);
        let squeeze = 20.0 * (saturation_input(p) / p).log10();
        assert!(p <= TARGET, "{what}: peak {p:.3}");
        assert!(squeeze <= 2.0, "{what}: saturator at {squeeze:.2} dB");
        if p > worst.0 {
            worst = (p, what);
        }
    };
    for note in own() {
        check(&together(&[note], 0.3, &[]), format!("note {note}"));
    }
    for k in 0..PER_FAMILY {
        let notes: Vec<u8> = Family::ALL.iter().map(|&f| note_of(f, k)).collect();
        check(&together(&notes, 0.3, &[]), format!("family set {k}"));
        check(&together(&notes, 0.3, &[(P_DRIVE, 1.0), (P_BD_TUNE, 1.0), (P_SD_TUNE, 1.0)]), format!("family set {k} driven"));
    }
    // The heaviest stack a producer makes: every kick under the backbeat's
    // snare and clap and a hat.
    for k in 0..PER_FAMILY {
        check(&together(&[note_of(Family::Kick, k), 38, 39, 42], 0.3, &[]), format!("kick {k} on the backbeat"));
    }
    assert!(worst.0 > 0.6, "the kit never comes near full scale: {worst:?}");
}

/// Playing, choking and retriggering every sound never reaches the
/// allocator.
#[test]
fn the_kit_never_reaches_the_allocator() {
    use crate::synth::tests::allocations_during;
    let mut rack = DrumRack::new();
    rack.init(SR, 512);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    let hits: Vec<MidiEvent> = mapped().map(|n| note_on(n, 100, u32::from(n) % 64)).collect();
    let mut out = vec![0.0f32; 512];
    let allocations = allocations_during(|| {
        rack.process(&[], &mut [&mut out], &hits);
        for _ in 0..100 {
            rack.process(&[], &mut [&mut out], &[]);
        }
        rack.process(&[], &mut [&mut out], &hits);
    });
    assert_eq!(allocations, 0, "the Platinum Era voice path allocated");
}

/// Neighbouring velocities are different takes — not one waveform scaled —
/// but only a little different.
#[test]
fn every_velocity_is_its_own_take() {
    let snare = note_of(Family::Snare, 6);
    let a = strike(KIT, snare, 100, 0.3, &[]);
    let b = strike(KIT, snare, 101, 0.3, &[]);
    let dot: f64 = a.iter().zip(&b).map(|(&x, &y)| f64::from(x) * f64::from(y)).sum();
    let energy = |x: &[f32]| x.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
    let alike = dot / (energy(&a) * energy(&b)).sqrt();
    assert!(alike < 0.99, "velocities 100 and 101 are one waveform: correlation {alike:.4}");
    let level = 20.0 * (peak(&b) / peak(&a)).log10();
    assert!(level.abs() < 1.0, "neighbouring takes differ by {level:.2} dB");
}

/// The same hit is the same sound whatever was played before it — on the
/// same voice, after other sounds, through every comb, room and set of wires
/// — so an export is exactly what was heard.
#[test]
fn a_hit_does_not_remember_the_last_one() {
    let notes = [
        note_of(Family::Kick, 11),
        note_of(Family::Snare, 2),
        note_of(Family::Snare, 5),
        note_of(Family::Snare, 9),
        note_of(Family::Clap, 7),
        note_of(Family::Hat, 5),
        note_of(Family::Open, 7),
        note_of(Family::Open, 10),
        note_of(Family::Open, 11),
    ];
    for note in notes {
        let fresh = strike(KIT, note, 110, 0.3, &[]);
        let mut rack = DrumRack::new();
        rack.init(SR, 256);
        rack.set_parameter(P_KIT, kit_knob(KIT));
        let mut block = vec![0.0f32; 256];
        // Everything else first, then this note, rung out.
        let before: Vec<MidiEvent> = own().map(|n| note_on(n, 127, 0)).collect();
        rack.process(&[], &mut [&mut block], &before);
        for _ in 0..700 {
            rack.process(&[], &mut [&mut block], &[]);
        }
        let mut again = Vec::new();
        for b in 0..(fresh.len() / 256) {
            block.fill(0.0);
            let hit = [note_on(note, 110, 0)];
            rack.process(&[], &mut [&mut block], if b == 0 { &hit[..] } else { &[] });
            again.extend_from_slice(&block);
        }
        let worst = fresh.iter().zip(&again).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-6, "note {note} remembered an earlier hit: {worst:e}");
    }
}
