//! Platinum Backline: the layout, the cuts, the panel, the loudness and the
//! real-time contract.

use super::super::super::tests::{decay_time, level_param, note_on, peak, strike, strongest, SR};
use super::super::super::*;
use super::super::produced_tests::{alike, print};
use super::super::platinum;
use super::{pad, role_note, Family, FIRST, LAST};
use crate::drum_rack::DrumRole as Role;
use crate::level::saturation_input;

const KIT: usize = 20;
const PLATINUM: usize = 19;

/// Every note the kit plays.
fn mapped() -> impl Iterator<Item = u8> {
    (0u8..128).filter(|&n| pad(n).is_some())
}

/// The kit's own notes: the whole keyboard.
fn own() -> std::ops::RangeInclusive<u8> {
    FIRST..=LAST
}

/// The note a family's sound called `name` sits on.
fn note_of(family: Family, name: &str) -> u8 {
    super::stage::note_of(family, name).unwrap_or_else(|| panic!("no {name}"))
}

/// The last key of a family's run.
fn last_of(family: Family) -> u8 {
    family.first() + family.sounds().len() as u8 - 1
}

/// The note a role plays.
fn role(role: Role) -> u8 {
    role_note(role).unwrap_or_else(|| panic!("{role:?} has no note"))
}

/// The `k`th sound of every family that has one.
fn kth(k: usize) -> Vec<u8> {
    Family::ALL.iter().filter(|f| k < f.sounds().len()).map(|f| f.first() + k as u8).collect()
}

/// A fresh rack on this kit.
fn rack() -> DrumRack {
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    rack
}

/// `notes` struck together at full velocity on one sample, rendered for
/// `seconds` through the real rack.
fn together(notes: &[u8], seconds: f64, knobs: &[(usize, f32)]) -> Vec<f32> {
    super::super::produced_tests::together(KIT, notes, seconds, knobs)
}

// Kits appended after it keep it where it is.
const _: () = assert!(KIT_COUNT > KIT);

#[test]
fn the_kit_is_appended_after_platinum_era() {
    assert_eq!(KIT_LABELS[KIT], "backline");
    assert_eq!(DrumKit::from_index(KIT), DrumKit::KitBackline);
    assert_eq!(DrumKit::KitBackline.index(), KIT);
    assert_eq!(DrumKit::from_index(PLATINUM), DrumKit::KitPlatinum, "the kits before it kept their places");
    assert_eq!(DrumKit::from_param(kit_knob(KIT)), DrumKit::KitBackline);
}

/// The eighty-eight keys of a piano, A0 to C8, every one a sound, each
/// family in one unbroken run in the order the docs name them, the runs
/// sized by the character the references hold.
#[test]
fn the_families_run_up_the_keyboard() {
    assert_eq!((FIRST, LAST), (21, 108));
    let sizes: Vec<usize> = Family::ALL.iter().map(|f| f.sounds().len()).collect();
    assert_eq!(sizes, [10, 4, 29, 7, 3, 11, 2, 7, 6, 7, 2]);
    let mut at = FIRST;
    for family in Family::ALL {
        assert_eq!(family.first(), at, "{} starts on the key after the last family", family.name());
        for k in 0..family.sounds().len() {
            assert_eq!(pad(at), Some((family, k)), "note {at}");
            at += 1;
        }
    }
    assert_eq!(at, LAST + 1);
    assert_eq!(mapped().count(), 88);
    assert!(mapped().eq(own()), "a note outside A0 to C8 plays");
    let listed: Vec<(u8, &str)> = super::sounds().map(|(note, family, _, _)| (note, family)).collect();
    let expected: Vec<(u8, &str)> = own().map(|n| (n, pad(n).unwrap().0.name())).collect();
    assert_eq!(listed, expected);
    // No two sounds of a family share a name, which is how a role finds one.
    for family in Family::ALL {
        let names = family.sounds().iter().map(|s| s.name);
        for (i, a) in names.clone().enumerate() {
            assert!(names.clone().skip(i + 1).all(|b| b != a), "two {} are called {a}", family.name());
        }
    }
}

/// The kit names each part by what does its job here — the 808 its kick,
/// the shakers its hats, the snap its clap — beside its rim, its three toms
/// (low under mid under high), its crash and its ride, each a sound of the
/// family the panel plays it from; and it names no snare.
#[test]
fn the_kit_names_its_parts() {
    for (r, family) in [
        (Role::Kick, Family::Eight),
        (Role::AltKick, Family::Eight),
        (Role::Clap, Family::Snap),
        (Role::ClosedHat, Family::Shaker),
        (Role::PedalHat, Family::Shaker),
        (Role::OpenHat, Family::Shaker),
        (Role::Rim, Family::Rim),
        (Role::LowTom, Family::Tom),
        (Role::MidTom, Family::Tom),
        (Role::HighTom, Family::Tom),
        (Role::Crash, Family::Crash),
        (Role::Ride, Family::Ride),
    ] {
        assert_eq!(pad(role(r)).map(|(f, _)| f), Some(family), "{r:?}");
        assert_eq!(DrumKit::KitBackline.role_note(r), Some(role(r)));
    }
    for r in [Role::Snare, Role::AltSnare] {
        assert_eq!(role_note(r), None, "{r:?}");
    }
    assert_ne!(role(Role::Kick), role(Role::AltKick));
    // The hats run tight, closed, open.
    let ring = |r| decay_time(&strike(KIT, role(r), 127, 1.0, &[]), -40.0);
    assert!(ring(Role::PedalHat) < ring(Role::ClosedHat) && ring(Role::ClosedHat) < ring(Role::OpenHat));
    assert!(!DrumKit::KitBackline.is_gm());
    let pitch = |r| {
        let x = strike(KIT, role(r), 127, 0.5, &[]);
        strongest(&x[(0.01 * SR) as usize..(0.01 * SR) as usize + 8192], 40.0, 600.0, 1.0)
    };
    let (low, mid, high) = (pitch(Role::LowTom), pitch(Role::MidTom), pitch(Role::HighTom));
    assert!(low < mid && mid < high, "toms at {low:.0}, {mid:.0}, {high:.0} Hz");
}

#[test]
fn notes_off_the_map_are_silent_and_take_no_voice() {
    for note in 0u8..128 {
        // Long enough for the slowest of them, a bow swelling in, to speak.
        let x = strike(KIT, note, 127, 0.3, &[]);
        if pad(note).is_some() {
            assert!(peak(&x) > 0.001, "note {note} should sound");
        } else {
            assert_eq!(peak(&x), 0.0, "note {note} should be silent");
        }
    }
    let mut rack = rack();
    let mut out = vec![0.0f32; 256];
    // Percussion: nothing that cuts anything.
    let busy: Vec<u8> = (Family::Perc.first()..).take(16).collect();
    let hits: Vec<MidiEvent> = busy.iter().map(|&n| note_on(n, 127, 0)).collect();
    rack.process(&[], &mut [&mut out], &hits);
    let silent: Vec<MidiEvent> = (0u8..128).filter(|&n| pad(n).is_none()).map(|n| note_on(n, 127, 0)).collect();
    rack.process(&[], &mut [&mut out], &silent);
    assert!(rack.voices.iter().all(|v| busy.contains(&v.note)), "a silent note took a voice");
}

/// Long enough to hear the whole of a sound `length` seconds long.
fn heard(length: f64) -> f64 {
    (length * 1.4 + 0.3).clamp(1.5, 6.0)
}

/// No two of the eighty-eight are one sound at two pitches or two levels,
/// and none is one of Platinum Era's eighty-eight either: every pair differs
/// in spectral shape by several dB across the bands, in how long it rings,
/// or in how hard it was compressed.
#[test]
fn every_sound_is_its_own_in_both_kits() {
    let ours: Vec<_> = own()
        .map(|note| {
            let (family, k) = pad(note).unwrap();
            let s = &family.sounds()[k];
            print(KIT, note, heard(s.length), format!("{note} {}-{}", family.name(), s.name))
        })
        .collect();
    let theirs: Vec<_> = own()
        .map(|note| {
            let (family, k) = platinum::pad(note).unwrap();
            let s = &family.sounds()[k];
            print(PLATINUM, note, heard(s.length), format!("Platinum Era {} {}", family.name(), s.name))
        })
        .collect();
    let mut found = Vec::new();
    for (i, a) in ours.iter().enumerate() {
        found.extend(ours[i + 1..].iter().chain(&theirs).filter_map(|b| alike(a, b)));
    }
    assert!(found.is_empty(), "too alike:\n{}", found.join("\n"));
}

/// The long sounds are heard to the end of their own decay rather than cut
/// off by the rack: the longest of each long family takes as long as it was
/// built to reach −60 dB, and fades the last 20 dB of the way.
#[test]
fn the_long_sounds_ring_out() {
    for family in [Family::Eight, Family::Chime, Family::Crash, Family::Ride, Family::Triangle] {
        let note = last_of(family);
        let length = family.sounds().last().unwrap().length;
        let x = strike(KIT, note, 127, length * 1.6 + 0.5, &[]);
        let (forty, sixty) = (decay_time(&x, -40.0), decay_time(&x, -60.0));
        assert!(sixty > length * 0.9, "{} {note} reached −60 dB after {sixty:.3} s", family.name());
        assert!(sixty - forty > 0.02, "{} {note} stopped rather than faded: {forty:.3} → {sixty:.3} s", family.name());
    }
}

/// What DECAY shortens against is the sound's real length: the −40 dB time
/// each recipe declares is within a quarter of what it measures.
#[test]
fn every_declared_length_is_measured() {
    for note in own() {
        let (family, k) = pad(note).unwrap();
        let declared = family.sounds()[k].length;
        let measured = decay_time(&strike(KIT, note, 127, declared * 1.6 + 0.3, &[]), -40.0);
        let ratio = measured / declared;
        assert!((0.75..1.33).contains(&ratio), "note {note}: declared {declared:.3} s, measures {measured:.3} s");
    }
}

/// Whether striking `cut` after `ringing` cuts the ringing one off.
fn cuts(ringing: u8, cut: u8) -> bool {
    let mut rack = rack();
    let mut out = vec![0.0f32; 256];
    rack.process(&[], &mut [&mut out], &[note_on(ringing, 127, 0)]);
    rack.process(&[], &mut [&mut out], &[note_on(cut, 127, 0)]);
    rack.voices.iter().any(|v| v.note == ringing && v.choked_at.is_finite())
}

/// An 808 cuts a ringing 808 and a triangle a ringing triangle — both ends
/// of each run — and nothing else cuts anything: not each other, not the
/// cymbals, not the neighbours of either run.
#[test]
fn the_808s_and_the_triangles_cut_themselves() {
    for family in [Family::Eight, Family::Triangle] {
        let (first, last) = (family.first(), last_of(family));
        assert!(cuts(last, first) && cuts(first, last), "{} do not cut each other", family.name());
        for other in [first - 1, last + 1].into_iter().filter(|&n| pad(n).is_some()) {
            assert!(!cuts(last, other), "note {other} cut the {}", family.name());
        }
    }
    assert!(!cuts(last_of(Family::Eight), Family::Triangle.first()));
    assert!(!cuts(last_of(Family::Triangle), FIRST));
    for (ringing, cut) in [
        (role(Role::Crash), last_of(Family::Crash)),
        (last_of(Family::Chime), Family::Chime.first()),
        (last_of(Family::Shaker), Family::Shaker.first()),
        (last_of(Family::Perc), Family::Perc.first()),
    ] {
        assert!(!cuts(ringing, cut), "note {cut} cut note {ringing}");
    }
    // And it is heard to stop: 100 ms after the next 808, all that is left
    // is that 808 — the rack plays what the short one plays alone.
    let long = last_of(Family::Eight);
    let play = |events: &[(usize, u8)]| {
        let mut rack = rack();
        let mut out = vec![0.0f32; 256];
        let mut heard = Vec::new();
        for block in 0..60 {
            let hits: Vec<MidiEvent> =
                events.iter().filter(|e| e.0 == block).map(|e| note_on(e.1, 127, 0)).collect();
            out.fill(0.0);
            rack.process(&[], &mut [&mut out], &hits);
            if block >= 40 {
                heard.extend_from_slice(&out);
            }
        }
        heard
    };
    let both = play(&[(0, long), (20, FIRST)]);
    let short = play(&[(20, FIRST)]);
    let left = both.iter().zip(&short).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    let uncut = peak(&play(&[(0, long)]));
    assert!(left < uncut * 0.1, "the long 808 rang on at {left:.5} after the short one; alone {uncut:.5}");
}

/// Velocity 40 is a ghost note, well down, on the sampler-era curve.
#[test]
fn velocity_reaches_down_to_a_ghost_note() {
    let rim = role(Role::Rim);
    let full = peak(&strike(KIT, rim, 127, 0.3, &[]));
    let ghost = peak(&strike(KIT, rim, 40, 0.3, &[]));
    let down = 20.0 * (ghost / full).log10();
    assert!((-20.0..-15.0).contains(&down), "velocity 40 is {down:.1} dB");
}

/// Each sound answers its own family's fader and no other, and that fader is
/// live — at both ends of every run. The snare's strip is the one dead one.
#[test]
fn every_family_answers_its_own_strip() {
    let machine = DrumKit::KitBackline;
    assert!(!machine.is_live(P_SD_LEVEL));
    for family in Family::ALL {
        for note in [family.first(), last_of(family)] {
            let own = level_param(instrument_of(note, machine));
            assert!(machine.is_live(own), "{} plays from a dead fader", family.name());
            assert_eq!(peak(&strike(KIT, note, 127, 0.2, &[(own, 0.0)])), 0.0, "{note}");
            let other = if own == P_BD_LEVEL { P_SD_LEVEL } else { P_BD_LEVEL };
            assert_eq!(strike(KIT, note, 127, 0.2, &[(other, 0.0)]), strike(KIT, note, 127, 0.2, &[]), "{note}");
        }
    }
}

/// TUNE on the 808s' strip is a sampler's pitch slider: the 808 comes out
/// higher and shorter together.
#[test]
fn tune_moves_pitch_and_length_together() {
    let eight = last_of(Family::Eight);
    let low = strike(KIT, eight, 127, 6.0, &[(P_BD_TUNE, 0.0)]);
    let high = strike(KIT, eight, 127, 6.0, &[(P_BD_TUNE, 1.0)]);
    let from = (0.4 * SR) as usize;
    let pitch = |x: &[f32]| strongest(&x[from..from + 16384], 20.0, 120.0, 0.25);
    let ratio = pitch(&high) / pitch(&low);
    assert!((ratio - 1.32).abs() < 0.06, "pitch moved by {ratio:.3}");
    assert!(decay_time(&high, -40.0) < decay_time(&low, -40.0) / 1.2);
}

/// DECAY from the centre up plays the whole sound, sample for sample; below
/// it, the sound is shortened, more the further down — on the 808s, the
/// crashes and the percussion, and the panel reads it as a share kept.
#[test]
fn decay_only_shortens() {
    for (note, knob) in [
        (last_of(Family::Eight), P_BD_DECAY),
        (role(Role::Crash), P_CY_DECAY),
        (last_of(Family::Perc), P_MT_DECAY),
    ] {
        let seconds = 5.0;
        let whole = strike(KIT, note, 127, seconds, &[]);
        assert_eq!(whole, strike(KIT, note, 127, seconds, &[(knob, 1.0)]), "note {note}");
        let half = decay_time(&strike(KIT, note, 127, seconds, &[(knob, 0.25)]), -40.0);
        let least = decay_time(&strike(KIT, note, 127, seconds, &[(knob, 0.0)]), -40.0);
        let full = decay_time(&whole, -40.0);
        assert!(half < full * 0.75 && least < half * 0.6, "note {note}: {full:.3} → {half:.3} → {least:.3} s");
        assert_eq!(param_share(DrumKit::KitBackline, knob, 0.25), Some(0.55));
    }
    assert_eq!(param_share(DrumKit::KitBackline, P_SD_TUNE, 0.25), None);
}

/// The rack's ceiling holds with the kit at its loudest in anything a
/// producer plays: every sound alone, each 808 on a downbeat of crash, rim,
/// shaker and conga, and the kit's eight parts of a full-kit fill, at full
/// velocity, plain and with DRIVE and TUNE at the top, clear −1 dBFS with
/// the output saturator working less than 2 dB, as every other kit does. One
/// of each of the eleven families struck on one sample is past anything a
/// part plays: there the saturator may bound the peak, by no more than 2 dB.
#[test]
fn the_kit_stays_under_the_ceiling() {
    const TARGET: f32 = 0.891;
    let squeeze = |p: f32| 20.0 * (saturation_input(p) / p).log10();
    let driven = [(P_DRIVE, 1.0), (P_BD_TUNE, 1.0), (P_LT_TUNE, 1.0), (P_MT_TUNE, 1.0)];
    let mut worst = (0.0f32, String::new());
    let mut check = |notes: &[u8], what: String| {
        for (knobs, how) in [(&[][..], ""), (&driven[..], " driven")] {
            let p = peak(&together(notes, 0.5, knobs));
            assert!(p <= TARGET, "{what}{how}: peak {p:.3}");
            assert!(squeeze(p) <= 2.0, "{what}{how}: saturator at {:.2} dB", squeeze(p));
            if p > worst.0 {
                worst = (p, format!("{what}{how}"));
            }
        }
    };
    for note in own() {
        check(&[note], format!("note {note}"));
    }
    let downbeat = [role(Role::Crash), role(Role::Rim), role(Role::ClosedHat), note_of(Family::Perc, "tumba")];
    for eight in Family::Eight.first()..Family::Tom.first() {
        let mut notes = vec![eight];
        notes.extend(downbeat);
        check(&notes, format!("808 {eight} on the downbeat"));
    }
    // A full-kit fill's eight parts, the rim standing in for the snare the
    // kit does not have.
    let fill = [Role::Kick, Role::Rim, Role::LowTom, Role::ClosedHat, Role::MidTom, Role::OpenHat, Role::Crash, Role::Ride];
    check(&fill.map(role), "the full kit".into());
    assert!(worst.0 > 0.6, "the kit never comes near full scale: {worst:?}");
    let longest = Family::ALL.iter().map(|f| f.sounds().len()).max().unwrap();
    for k in 0..longest {
        for (knobs, how) in [(&[][..], ""), (&driven[..], " driven")] {
            let p = peak(&together(&kth(k), 0.5, knobs));
            assert!(squeeze(p) <= 2.0, "family set {k}{how}: saturator at {:.2} dB", squeeze(p));
        }
    }
}

/// Playing, cutting and retriggering every sound never reaches the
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
    assert_eq!(allocations, 0, "the Platinum Backline voice path allocated");
}

/// Neighbouring velocities are different takes — not one waveform scaled —
/// but only a little different; and a tuned sound's takes never move its
/// pitch, so an 808 at any velocity is in tune with the last.
#[test]
fn every_velocity_is_its_own_take() {
    for note in [role(Role::Rim), role(Role::Crash), role(Role::ClosedHat), last_of(Family::Eight)] {
        let a = strike(KIT, note, 100, 0.6, &[]);
        let b = strike(KIT, note, 101, 0.6, &[]);
        let level = 20.0 * (peak(&b) / peak(&a)).log10();
        assert!(level.abs() < 1.0, "note {note}: neighbouring takes differ by {level:.2} dB");
        if note < Family::Tom.first() {
            let from = (0.2 * SR) as usize;
            let pitch = |x: &[f32]| strongest(&x[from..from + 8192], 20.0, 120.0, 0.25);
            assert_eq!(pitch(&a), pitch(&b), "note {note}: a take moved the 808's pitch");
        } else {
            let dot: f64 = a.iter().zip(&b).map(|(&x, &y)| f64::from(x) * f64::from(y)).sum();
            let energy = |x: &[f32]| x.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
            let alike = dot / (energy(&a) * energy(&b)).sqrt();
            assert!(alike < 0.99, "note {note}: velocities 100 and 101 are one waveform: correlation {alike:.4}");
        }
    }
}

/// The same hit is the same sound whatever was played before it — on the
/// same voice, after every other sound of the kit, through every comb, room,
/// line and bank — so an export is exactly what was heard.
#[test]
fn a_hit_does_not_remember_the_last_one() {
    for note in own().step_by(4) {
        let fresh = strike(KIT, note, 110, 0.3, &[]);
        let mut rack = rack();
        let mut block = vec![0.0f32; 256];
        // Everything else first, rung out to silence, then this note.
        let before: Vec<MidiEvent> = own().map(|n| note_on(n, 127, 0)).collect();
        rack.process(&[], &mut [&mut block], &before);
        while rack.voices.iter().any(|v| v.active) {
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
