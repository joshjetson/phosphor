//! Lo-Fi: the layout, the hi-hat, the panel, the loudness and the real-time
//! contract.

use super::super::super::tests::{decay_time, level_param, note_on, peak, strike, strongest, SR};
use super::super::super::*;
use super::super::produced_tests::{alike, print, together};
use super::super::{backline, platinum};
use super::{pad, role_note, sounds, Family, Sound, FIRST};
use crate::drum_rack::DrumRole as Role;
use crate::level::saturation_input;

const KIT: usize = LOFI_AT;

/// The sound a note plays.
fn sound(note: u8) -> &'static Sound {
    let (family, k) = pad(note).unwrap_or_else(|| panic!("Lo-Fi plays nothing on {note}"));
    &family.sounds()[k]
}

/// Every note the kit plays.
fn mapped() -> impl Iterator<Item = u8> {
    (0u8..128).filter(|&n| pad(n).is_some())
}

/// The kit's own notes: C2 up to its last sound.
fn own() -> std::ops::RangeInclusive<u8> {
    let count: usize = Family::ALL.iter().map(|f| f.sounds().len()).sum();
    FIRST..=FIRST + count as u8 - 1
}

/// The keys a family's run takes, in order.
fn run(family: Family) -> Vec<u8> {
    (family.first()..family.first() + family.sounds().len() as u8).collect()
}

/// The note that plays `name` in `family`.
fn note_of(family: Family, name: &str) -> u8 {
    super::stage::note_of(family, name).unwrap_or_else(|| panic!("no {name}"))
}

/// The note a role plays.
fn role(role: Role) -> u8 {
    role_note(role).unwrap_or_else(|| panic!("Lo-Fi has no {role:?}"))
}

/// Long enough to hear the whole of a sound `length` seconds long.
fn heard(length: f64) -> f64 {
    (length * 1.4 + 0.3).clamp(1.5, 6.0)
}

#[test]
fn the_kit_is_appended_after_platinum_backline() {
    assert_eq!(KIT_COUNT, LOFI_AT + 1);
    assert_eq!(DrumKit::from_index(LOFI_AT - 1), DrumKit::KitBackline, "the kits before it kept their places");
    assert_eq!(KIT_LABELS[KIT], "lofi");
    assert_eq!(DrumKit::from_index(KIT), DrumKit::KitLofi);
    assert_eq!(DrumKit::KitLofi.index(), KIT);
    assert_eq!(DrumKit::from_param(kit_knob(KIT)), DrumKit::KitLofi);
    assert!(!DrumKit::KitLofi.is_gm());
}

/// The families run up from C2 in the order the docs name them, each in one
/// unbroken run, tightest first; every other note is silent; and the runs
/// are the sizes the references held.
#[test]
fn the_families_run_up_from_c2() {
    assert_eq!(Family::ALL.map(|f| f.sounds().len()), [10, 14, 2, 11, 2, 1, 7]);
    let mut at = FIRST;
    for family in Family::ALL {
        for k in 0..family.sounds().len() {
            assert_eq!(pad(at), Some((family, k)), "note {at}");
            at += 1;
        }
        // Tight to big: each sound rings at least as long as the one below it.
        let lengths: Vec<f64> = family.sounds().iter().map(|s| s.length).collect();
        assert!(lengths.windows(2).all(|w| w[0] <= w[1]), "{} run is out of order: {lengths:?}", family.name());
        // No two sounds of a family share a name, which is how a role finds one.
        let names: Vec<&str> = family.sounds().iter().map(|s| s.name).collect();
        for (i, a) in names.iter().enumerate() {
            assert!(names[i + 1..].iter().all(|b| b != a), "two {} are called {a}", family.name());
        }
    }
    assert!(mapped().eq(own()), "a note outside the runs plays");
    assert_eq!(*own().end(), at - 1);
    let listed: Vec<(u8, &str)> = sounds().map(|(note, family, _, _)| (note, family)).collect();
    let expected: Vec<(u8, &str)> = own().map(|n| (n, pad(n).unwrap().0.name())).collect();
    assert_eq!(listed, expected);
}

/// The kit names every part from its own family — the pedal hat the
/// tightest closed hat, the closed hat another, the kick and snare each a
/// second — and has no toms or cymbals.
#[test]
fn the_kit_names_its_parts() {
    let families = [
        (Role::Kick, Family::Kick),
        (Role::AltKick, Family::Kick),
        (Role::Snare, Family::Snare),
        (Role::AltSnare, Family::Snare),
        (Role::Clap, Family::Clap),
        (Role::ClosedHat, Family::Hat),
        (Role::PedalHat, Family::Hat),
        (Role::OpenHat, Family::Open),
        (Role::Rim, Family::Perc),
    ];
    for (r, family) in families {
        assert_eq!(pad(role(r)).map(|(f, _)| f), Some(family), "{r:?}");
        assert_eq!(DrumKit::KitLofi.role_note(r), Some(role(r)));
    }
    for r in [Role::LowTom, Role::MidTom, Role::HighTom, Role::Crash, Role::Ride] {
        assert_eq!(role_note(r), None, "{r:?}");
    }
    assert_ne!(role(Role::Kick), role(Role::AltKick));
    assert_ne!(role(Role::Snare), role(Role::AltSnare));
    assert_ne!(role(Role::ClosedHat), role(Role::PedalHat));
    assert_eq!(role(Role::PedalHat), run(Family::Hat)[0]);
}

#[test]
fn notes_off_the_map_are_silent_and_take_no_voice() {
    for note in 0u8..128 {
        let x = strike(KIT, note, 127, 0.3, &[]);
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
    // As many voices busy with the kit's own notes as there are voices; a
    // hat may choke an open one, but a choked voice keeps its note.
    let busy: Vec<u8> = own().take(rack.voices.len()).collect();
    let hits: Vec<MidiEvent> = busy.iter().map(|&n| note_on(n, 127, 0)).collect();
    rack.process(&[], &mut [&mut out], &hits);
    let silent: Vec<MidiEvent> = (0u8..128).filter(|&n| pad(n).is_none()).map(|n| note_on(n, 127, 0)).collect();
    rack.process(&[], &mut [&mut out], &silent);
    assert!(rack.voices.iter().all(|v| !v.active || pad(v.note).is_some()), "a silent note took a voice");
    for note in busy {
        assert!(rack.voices.iter().any(|v| v.active && v.note == note), "a silent note stole {note}");
    }
}

/// No two of the kit's sounds are one sound at two pitches or two levels,
/// and none is one of Platinum Era's or Platinum Backline's eighty-eight
/// either.
#[test]
fn every_sound_is_its_own() {
    let ours: Vec<_> = own()
        .map(|note| {
            let s = sound(note);
            print(KIT, note, heard(s.length), format!("Lo-Fi {note} {}", s.name))
        })
        .collect();
    let platinum = DrumKit::KitPlatinum.index();
    let backline = DrumKit::KitBackline.index();
    let theirs: Vec<_> = (platinum::FIRST..=platinum::LAST)
        .map(|note| {
            let (family, k) = platinum::pad(note).unwrap();
            let s = &family.sounds()[k];
            print(platinum, note, heard(s.length), format!("Platinum Era {} {}", family.name(), s.name))
        })
        .chain((backline::FIRST..=backline::LAST).map(|note| {
            let (family, k) = backline::pad(note).unwrap();
            let s = &family.sounds()[k];
            print(backline, note, heard(s.length), format!("Platinum Backline {} {}", family.name(), s.name))
        }))
        .collect();
    let mut found = Vec::new();
    for (i, a) in ours.iter().enumerate() {
        found.extend(ours[i + 1..].iter().chain(&theirs).filter_map(|b| alike(a, b)));
    }
    assert!(found.is_empty(), "too alike:\n{}", found.join("\n"));
}

/// The long sounds are heard to the end of their own decay rather than cut
/// off by the rack: the longest of the kick, open hat and found-sound runs
/// takes as long as it was built to reach −40 dB and more, and fades the
/// last 20 dB rather than stopping.
#[test]
fn the_long_sounds_ring_out() {
    for family in [Family::Kick, Family::Open, Family::Perc] {
        let note = *run(family).last().unwrap();
        let length = sound(note).length;
        let x = strike(KIT, note, 127, length * 1.6 + 0.5, &[]);
        let (forty, sixty) = (decay_time(&x, -40.0), decay_time(&x, -60.0));
        assert!(sixty > length * 0.9, "{note} reached −60 dB after {sixty:.3} s");
        assert!(sixty - forty > 0.02, "{note} stopped rather than faded: {forty:.3} → {sixty:.3} s");
    }
}

/// What DECAY shortens against is the sound's real length: the −40 dB time
/// each recipe declares is within a quarter of what it measures.
#[test]
fn every_declared_length_is_measured() {
    for note in own() {
        let declared = sound(note).length;
        let measured = decay_time(&strike(KIT, note, 127, declared * 1.6 + 0.3, &[]), -40.0);
        let ratio = measured / declared;
        assert!((0.75..1.33).contains(&ratio), "note {note}: declared {declared:.3} s, measures {measured:.3} s");
    }
}

/// Whether striking `cut` after `ringing` chokes the ringing one.
fn chokes(ringing: u8, cut: u8) -> bool {
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    let mut out = vec![0.0f32; 256];
    rack.process(&[], &mut [&mut out], &[note_on(ringing, 127, 0)]);
    rack.process(&[], &mut [&mut out], &[note_on(cut, 127, 0)]);
    rack.voices.iter().any(|v| v.note == ringing && v.choked_at.is_finite())
}

/// The kit has one hi-hat: every closed hat and the other open hat cut a
/// ringing open hat off, and nothing else does — not the shaker, not a
/// snare, not a kick.
#[test]
fn the_kit_has_one_hi_hat() {
    let opens = run(Family::Open);
    for &open in &opens {
        for cut in run(Family::Hat).into_iter().chain(opens.iter().copied().filter(|&o| o != open)) {
            assert!(chokes(open, cut), "note {cut} did not choke the open hat on {open}");
        }
        for family in [Family::Kick, Family::Snare, Family::Clap, Family::Shaker, Family::Perc] {
            for spare in run(family) {
                assert!(!chokes(open, spare), "note {spare} choked the open hat on {open}");
            }
        }
    }
}

/// Velocity 40 is a ghost note, well down, on the sampler-era curve.
#[test]
fn velocity_reaches_down_to_a_ghost_note() {
    let snare = role(Role::Snare);
    let full = peak(&strike(KIT, snare, 127, 0.3, &[]));
    let ghost = peak(&strike(KIT, snare, 40, 0.3, &[]));
    let down = 20.0 * (ghost / full).log10();
    assert!((-20.0..-15.0).contains(&down), "velocity 40 is {down:.1} dB");
}

/// Each sound answers its own family's fader and no other, and that fader is
/// live — at both ends of every run; the faders with no family behind them
/// are dead.
#[test]
fn every_family_answers_its_own_strip() {
    let kit = DrumKit::KitLofi;
    for family in Family::ALL {
        let keys = run(family);
        for note in [keys[0], keys[keys.len() - 1]] {
            let own = level_param(instrument_of(note, kit));
            assert!(kit.is_live(own), "{} plays from a dead fader", family.name());
            assert_eq!(peak(&strike(KIT, note, 127, 0.2, &[(own, 0.0)])), 0.0, "{note}");
            let other = if own == P_BD_LEVEL { P_SD_LEVEL } else { P_BD_LEVEL };
            let alone = strike(KIT, note, 127, 0.2, &[]);
            assert_eq!(strike(KIT, note, 127, 0.2, &[(other, 0.0)]), alone, "{note}");
        }
    }
    for dead in [P_LT_LEVEL, P_MT_LEVEL, P_HT_LEVEL, P_CB_LEVEL, P_CY_LEVEL, P_RD_LEVEL] {
        assert!(!kit.is_live(dead), "{dead} is live");
    }
}

/// TUNE on the kick strip is a sampler's pitch slider: the kick comes out
/// higher and shorter together.
#[test]
fn tune_moves_pitch_and_length_together() {
    let kick = note_of(Family::Kick, "boom");
    let low = strike(KIT, kick, 127, 2.0, &[(P_BD_TUNE, 0.0)]);
    let high = strike(KIT, kick, 127, 2.0, &[(P_BD_TUNE, 1.0)]);
    let from = (0.12 * SR) as usize;
    // Wide enough to hold the drum's two modes at either end of the slider:
    // the whole recording is played faster, so the same one stays loudest.
    let pitch = |x: &[f32]| strongest(&x[from..from + 8192], 60.0, 260.0, 0.25);
    let ratio = pitch(&high) / pitch(&low);
    assert!((ratio - 1.32).abs() < 0.06, "pitch moved by {ratio:.3}");
    assert!(decay_time(&high, -40.0) < decay_time(&low, -40.0) / 1.2);
}

/// DECAY from the centre up plays the whole sound, sample for sample; below
/// it, the sound is shortened, more the further down, and the panel reads it
/// as a share kept.
#[test]
fn decay_only_shortens() {
    let open = note_of(Family::Open, "worn-open");
    for (note, knob) in [(open, P_OH_DECAY), (note_of(Family::Kick, "boom"), P_BD_DECAY)] {
        let whole = strike(KIT, note, 127, 2.0, &[]);
        assert_eq!(whole, strike(KIT, note, 127, 2.0, &[(knob, 1.0)]), "note {note}");
        let half = decay_time(&strike(KIT, note, 127, 2.0, &[(knob, 0.25)]), -40.0);
        let least = decay_time(&strike(KIT, note, 127, 2.0, &[(knob, 0.0)]), -40.0);
        let full = decay_time(&whole, -40.0);
        assert!(half < full * 0.75 && least < half * 0.6, "note {note}: {full:.3} → {half:.3} → {least:.3} s");
    }
    assert_eq!(param_share(DrumKit::KitLofi, P_BD_DECAY, 0.25), Some(0.55));
    assert_eq!(param_share(DrumKit::KitLofi, P_SD_TUNE, 0.25), None);
}

/// The rack's ceiling holds with the kit at its loudest: every sound alone,
/// the backbeat — every kick under the snare, the clap and a hat — and one
/// of each family struck on one sample, at full velocity, plain and with
/// DRIVE and TUNE at the top, clear −1 dBFS with the output saturator
/// working less than 2 dB, as every other kit does.
#[test]
fn the_kit_stays_under_the_ceiling() {
    const TARGET: f32 = 0.891;
    let squeeze = |p: f32| 20.0 * (saturation_input(p) / p).log10();
    let driven = [(P_DRIVE, 1.0), (P_BD_TUNE, 1.0), (P_SD_TUNE, 1.0)];
    let mut worst = (0.0f32, String::new());
    let mut check = |notes: &[u8], what: String| {
        for (knobs, how) in [(&[][..], ""), (&driven[..], " driven")] {
            let p = peak(&together(KIT, notes, 0.5, knobs));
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
    let backbeat = [role(Role::Snare), role(Role::Clap), role(Role::ClosedHat)];
    for kick in run(Family::Kick) {
        let mut notes = vec![kick];
        notes.extend(backbeat);
        check(&notes, format!("kick {kick} on the backbeat"));
    }
    let longest = Family::ALL.iter().map(|f| f.sounds().len()).max().unwrap();
    for k in 0..longest {
        let set: Vec<u8> = Family::ALL.iter().filter_map(|&f| run(f).get(k).copied()).collect();
        check(&set, format!("family set {k}"));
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
    assert_eq!(allocations, 0, "the voice path allocated");
}

/// Neighbouring velocities are different takes — not one waveform scaled —
/// but only a little different.
#[test]
fn every_velocity_is_its_own_take() {
    for note in [role(Role::Kick), role(Role::Snare), role(Role::ClosedHat)] {
        let a = strike(KIT, note, 100, 0.3, &[]);
        let b = strike(KIT, note, 101, 0.3, &[]);
        let dot: f64 = a.iter().zip(&b).map(|(&x, &y)| f64::from(x) * f64::from(y)).sum();
        let energy = |x: &[f32]| x.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
        let alike = dot / (energy(&a) * energy(&b)).sqrt();
        assert!(alike < 0.999, "{note}: velocities 100 and 101 are one waveform: {alike:.4}");
        // Loudness, not peak: these drums are barely limited, so a take's
        // noise lands its highest sample a decibel or two either way, which
        // is a different spike and not a different level.
        let level = 10.0 * (energy(&b) / energy(&a)).log10();
        assert!(level.abs() < 1.0, "{note}: neighbouring takes differ by {level:.2} dB");
    }
}

/// The same hit is the same sound whatever was played before it — on the
/// same voice, after every other sound of the kit, through every comb, room,
/// line, register and bank — so an export is exactly what was heard.
#[test]
fn a_hit_does_not_remember_the_last_one() {
    for note in own() {
        let fresh = strike(KIT, note, 110, 0.3, &[]);
        let mut rack = DrumRack::new();
        rack.init(SR, 256);
        rack.set_parameter(P_KIT, kit_knob(KIT));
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
