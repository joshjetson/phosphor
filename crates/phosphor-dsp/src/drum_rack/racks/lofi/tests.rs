//! The lo-fi kits: the layout, the hi-hat, the panel, the loudness and the
//! real-time contract, held for all three of them.

use super::super::super::tests::{decay_time, level_param, note_on, peak, strike, strongest, SR};
use super::super::super::*;
use super::super::dust::Dust;
use super::super::paper::Paper;
use super::super::produced_tests::{alike, print, together};
use super::super::tape::Tape;
use super::super::{backline, platinum};
use super::{pad, sounds, Family, Kit, Sound, Table, FIRST};
use crate::drum_rack::DrumRole as Role;
use crate::level::saturation_input;

/// The three kits, in the order they sit in the selector.
const KITS: [DrumKit; 3] = [DrumKit::KitTape, DrumKit::KitDust, DrumKit::KitPaper];

/// Every family, in the order the runs go up the keyboard.
const FAMILIES: [Family; 7] =
    [Family::Kick, Family::Snare, Family::Clap, Family::Hat, Family::Open, Family::Shaker, Family::Perc];

fn table(kit: DrumKit) -> &'static Kit {
    match kit {
        DrumKit::KitTape => Tape::KIT,
        DrumKit::KitDust => Dust::KIT,
        DrumKit::KitPaper => Paper::KIT,
        _ => unreachable!("not a lo-fi kit"),
    }
}

/// The sound a note plays.
fn sound(kit: DrumKit, note: u8) -> &'static Sound {
    let (family, k) = pad(kit, note).unwrap_or_else(|| panic!("{} plays nothing on {note}", kit.label()));
    &table(kit).sounds(family)[k]
}

/// Every note the kit plays.
fn mapped(kit: DrumKit) -> impl Iterator<Item = u8> {
    (0u8..128).filter(move |&n| pad(kit, n).is_some())
}

/// The kit's own notes: C2 up to its last sound.
fn own(kit: DrumKit) -> std::ops::RangeInclusive<u8> {
    let count: usize = FAMILIES.iter().map(|&f| table(kit).sounds(f).len()).sum();
    FIRST..=FIRST + count as u8 - 1
}

/// The keys a family's run takes, in order.
fn run(kit: DrumKit, family: Family) -> Vec<u8> {
    own(kit).filter(|&n| pad(kit, n).is_some_and(|(f, _)| f == family)).collect()
}

/// The note that plays `name` in `family`.
fn note_of(kit: DrumKit, family: Family, name: &str) -> u8 {
    let k = table(kit).sounds(family).iter().position(|s| s.name == name).unwrap_or_else(|| panic!("no {name}"));
    run(kit, family)[k]
}

/// The note a role plays.
fn role(kit: DrumKit, role: Role) -> u8 {
    kit.role_note(role).unwrap_or_else(|| panic!("{} has no {role:?}", kit.label()))
}

/// Long enough to hear the whole of a sound `length` seconds long.
fn heard(length: f64) -> f64 {
    (length * 1.4 + 0.3).clamp(1.5, 6.0)
}

#[test]
fn the_kits_are_appended_after_platinum_backline() {
    assert_eq!(KIT_COUNT, LOFI_AT + 3);
    assert_eq!(DrumKit::from_index(LOFI_AT - 1), DrumKit::KitBackline, "the kits before them kept their places");
    for (k, (kit, label)) in KITS.iter().zip(["tape", "dust", "paper"]).enumerate() {
        let index = LOFI_AT + k;
        assert_eq!(KIT_LABELS[index], label);
        assert_eq!(DrumKit::from_index(index), *kit);
        assert_eq!(kit.index(), index);
        assert_eq!(DrumKit::from_param(kit_knob(index)), *kit);
        assert!(!kit.is_gm());
    }
}

/// Each kit's families run up from C2 in the order the docs name them, each
/// in one unbroken run, a family it lacks taking no keys; every other note
/// is silent; and the runs are the sizes the references held.
#[test]
fn the_families_run_up_from_c2() {
    let sizes = |kit| FAMILIES.map(|f| table(kit).sounds(f).len());
    assert_eq!(sizes(DrumKit::KitTape), [3, 5, 1, 4, 1, 1, 2]);
    assert_eq!(sizes(DrumKit::KitDust), [4, 5, 0, 4, 1, 0, 1]);
    assert_eq!(sizes(DrumKit::KitPaper), [3, 4, 1, 3, 0, 0, 4]);
    for kit in KITS {
        let mut at = FIRST;
        for family in FAMILIES {
            for k in 0..table(kit).sounds(family).len() {
                assert_eq!(pad(kit, at), Some((family, k)), "{} note {at}", kit.label());
                at += 1;
            }
        }
        assert!(mapped(kit).eq(own(kit)), "{}: a note outside its runs plays", kit.label());
        assert_eq!(*own(kit).end(), at - 1);
        let listed: Vec<(u8, &str)> = sounds(kit).map(|(note, family, _, _)| (note, family)).collect();
        let expected: Vec<(u8, &str)> = own(kit).map(|n| (n, pad(kit, n).unwrap().0.name())).collect();
        assert_eq!(listed, expected);
        // No two sounds of a family share a name, which is how a role finds one.
        for family in FAMILIES {
            let names: Vec<&str> = table(kit).sounds(family).iter().map(|s| s.name).collect();
            for (i, a) in names.iter().enumerate() {
                assert!(names[i + 1..].iter().all(|b| b != a), "{}: two {} are called {a}", kit.label(), family.name());
            }
        }
    }
    assert_eq!(sounds(DrumKit::KitBackline).count(), 0);
}

/// Each kit names the parts it has, each from its own family, and none it
/// lacks: the pedal hat is its tightest closed hat, the closed hat another,
/// the kick and snare each have a second, a kit with no open hat plays that
/// part on its loosest hat, and nobody has toms or cymbals.
#[test]
fn every_kit_names_its_parts() {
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
    for kit in KITS {
        for (r, family) in families {
            match kit.role_note(r) {
                // A kit with no open hat plays that part on its loosest hat.
                Some(note) if r == Role::OpenHat && table(kit).sounds(Family::Open).is_empty() => {
                    assert_eq!(Some(note), run(kit, Family::Hat).last().copied(), "{}", kit.label());
                }
                Some(note) => assert_eq!(pad(kit, note).map(|(f, _)| f), Some(family), "{} {r:?}", kit.label()),
                None => assert!(
                    table(kit).sounds(family).is_empty() || matches!(r, Role::Rim),
                    "{} has a {} but names no {r:?}",
                    kit.label(),
                    family.name()
                ),
            }
        }
        for r in [Role::LowTom, Role::MidTom, Role::HighTom, Role::Crash, Role::Ride] {
            assert_eq!(kit.role_note(r), None, "{} {r:?}", kit.label());
        }
        assert_ne!(role(kit, Role::Kick), role(kit, Role::AltKick));
        assert_ne!(role(kit, Role::Snare), role(kit, Role::AltSnare));
        assert_ne!(role(kit, Role::ClosedHat), role(kit, Role::PedalHat));
        assert_eq!(role(kit, Role::PedalHat), run(kit, Family::Hat)[0], "{}", kit.label());
    }
    assert_eq!(DrumKit::KitDust.role_note(Role::Clap), None);
}

#[test]
fn notes_off_the_map_are_silent_and_take_no_voice() {
    for kit in KITS {
        for note in 0u8..128 {
            let x = strike(kit.index(), note, 127, 0.3, &[]);
            if pad(kit, note).is_some() {
                assert!(peak(&x) > 0.001, "{} note {note} should sound", kit.label());
            } else {
                assert_eq!(peak(&x), 0.0, "{} note {note} should be silent", kit.label());
            }
        }
        let mut rack = DrumRack::new();
        rack.init(SR, 256);
        rack.set_parameter(P_KIT, kit_knob(kit.index()));
        let mut out = vec![0.0f32; 256];
        // As many voices busy with the kit's own notes as it has sounds; a
        // hat may choke an open one, but a choked voice keeps its note.
        let busy: Vec<u8> = own(kit).take(rack.voices.len()).collect();
        let hits: Vec<MidiEvent> = busy.iter().map(|&n| note_on(n, 127, 0)).collect();
        rack.process(&[], &mut [&mut out], &hits);
        let silent: Vec<MidiEvent> =
            (0u8..128).filter(|&n| pad(kit, n).is_none()).map(|n| note_on(n, 127, 0)).collect();
        rack.process(&[], &mut [&mut out], &silent);
        let label = kit.label();
        assert!(rack.voices.iter().all(|v| !v.active || pad(kit, v.note).is_some()), "{label}: a silent note took a voice");
        for note in busy {
            assert!(rack.voices.iter().any(|v| v.active && v.note == note), "{label}: a silent note stole {note}");
        }
    }
}

/// No two of the lo-fi kits' sounds are one sound at two pitches or two
/// levels, in one kit or across the three, and none is one of Platinum
/// Era's or Platinum Backline's eighty-eight either.
#[test]
fn every_sound_is_its_own_across_the_kits() {
    let ours: Vec<_> = KITS
        .iter()
        .flat_map(|&kit| {
            own(kit).map(move |note| {
                let s = sound(kit, note);
                print(kit.index(), note, heard(s.length), format!("{} {note} {}", kit.label(), s.name))
            })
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
/// off by the rack: the longest of every kit's runs takes as long as it was
/// built to reach −40 dB and more, and fades the last 20 dB rather than
/// stopping.
#[test]
fn the_long_sounds_ring_out() {
    for kit in KITS {
        for family in [Family::Kick, Family::Open, Family::Perc] {
            let Some(&note) = run(kit, family).last() else { continue };
            let length = sound(kit, note).length;
            let x = strike(kit.index(), note, 127, length * 1.6 + 0.5, &[]);
            let (forty, sixty) = (decay_time(&x, -40.0), decay_time(&x, -60.0));
            assert!(sixty > length * 0.9, "{} {note} reached −60 dB after {sixty:.3} s", kit.label());
            let label = kit.label();
            assert!(sixty - forty > 0.02, "{label} {note} stopped rather than faded: {forty:.3} → {sixty:.3} s");
        }
    }
}

/// What DECAY shortens against is the sound's real length: the −40 dB time
/// each recipe declares is within a quarter of what it measures.
#[test]
fn every_declared_length_is_measured() {
    for kit in KITS {
        for note in own(kit) {
            let declared = sound(kit, note).length;
            let measured = decay_time(&strike(kit.index(), note, 127, declared * 1.6 + 0.3, &[]), -40.0);
            let ratio = measured / declared;
            assert!(
                (0.75..1.33).contains(&ratio),
                "{} note {note}: declared {declared:.3} s, measures {measured:.3} s",
                kit.label()
            );
        }
    }
}

/// Whether striking `cut` after `ringing` on `kit` chokes the ringing one.
fn chokes(kit: DrumKit, ringing: u8, cut: u8) -> bool {
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(kit.index()));
    let mut out = vec![0.0f32; 256];
    rack.process(&[], &mut [&mut out], &[note_on(ringing, 127, 0)]);
    rack.process(&[], &mut [&mut out], &[note_on(cut, 127, 0)]);
    rack.voices.iter().any(|v| v.note == ringing && v.choked_at.is_finite())
}

/// Each kit with an open hat has one hi-hat: every closed hat cuts a
/// ringing open hat off, and nothing else does — not a shaker, not a snare,
/// not a kick. (Each kit has one open hat, and a second hit of it is the
/// same voice struck again, not a cut.)
#[test]
fn a_kit_has_one_hi_hat() {
    for kit in [DrumKit::KitTape, DrumKit::KitDust] {
        let open = run(kit, Family::Open)[0];
        for cut in run(kit, Family::Hat) {
            assert!(chokes(kit, open, cut), "{} note {cut} did not choke the open hat", kit.label());
        }
        for family in [Family::Kick, Family::Snare, Family::Clap, Family::Shaker, Family::Perc] {
            for spare in run(kit, family) {
                assert!(!chokes(kit, open, spare), "{} note {spare} choked the open hat", kit.label());
            }
        }
    }
}

/// Velocity 40 is a ghost note, well down, on the sampler-era curve.
#[test]
fn velocity_reaches_down_to_a_ghost_note() {
    for kit in KITS {
        let snare = role(kit, Role::Snare);
        let full = peak(&strike(kit.index(), snare, 127, 0.3, &[]));
        let ghost = peak(&strike(kit.index(), snare, 40, 0.3, &[]));
        let down = 20.0 * (ghost / full).log10();
        assert!((-20.0..-15.0).contains(&down), "{}: velocity 40 is {down:.1} dB", kit.label());
    }
}

/// Each sound answers its own family's fader and no other, and that fader is
/// live — at both ends of every run; a fader with no family behind it is
/// dead.
#[test]
fn every_family_answers_its_own_strip() {
    for kit in KITS {
        for family in FAMILIES {
            let keys = run(kit, family);
            let (Some(&first), Some(&last)) = (keys.first(), keys.last()) else { continue };
            for note in [first, last] {
                let own = level_param(instrument_of(note, kit));
                assert!(kit.is_live(own), "{} {} plays from a dead fader", kit.label(), family.name());
                assert_eq!(peak(&strike(kit.index(), note, 127, 0.2, &[(own, 0.0)])), 0.0, "{note}");
                let other = if own == P_BD_LEVEL { P_SD_LEVEL } else { P_BD_LEVEL };
                let alone = strike(kit.index(), note, 127, 0.2, &[]);
                assert_eq!(strike(kit.index(), note, 127, 0.2, &[(other, 0.0)]), alone, "{note}");
            }
        }
        for dead in [P_LT_LEVEL, P_MT_LEVEL, P_HT_LEVEL, P_CB_LEVEL, P_CY_LEVEL, P_RD_LEVEL] {
            assert!(!kit.is_live(dead), "{}: {dead} is live", kit.label());
        }
    }
    assert!(!DrumKit::KitDust.is_live(P_CP_LEVEL));
    assert!(!DrumKit::KitPaper.is_live(P_OH_LEVEL));
}

/// TUNE on the kick strip is a sampler's pitch slider: the kick comes out
/// higher and shorter together.
#[test]
fn tune_moves_pitch_and_length_together() {
    let kit = DrumKit::KitTape;
    let kick = note_of(kit, Family::Kick, "boom");
    let low = strike(kit.index(), kick, 127, 2.0, &[(P_BD_TUNE, 0.0)]);
    let high = strike(kit.index(), kick, 127, 2.0, &[(P_BD_TUNE, 1.0)]);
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
    let kit = DrumKit::KitTape;
    let open = note_of(kit, Family::Open, "worn-open");
    for (note, knob) in [(open, P_OH_DECAY), (note_of(kit, Family::Kick, "boom"), P_BD_DECAY)] {
        let whole = strike(kit.index(), note, 127, 2.0, &[]);
        assert_eq!(whole, strike(kit.index(), note, 127, 2.0, &[(knob, 1.0)]), "note {note}");
        let half = decay_time(&strike(kit.index(), note, 127, 2.0, &[(knob, 0.25)]), -40.0);
        let least = decay_time(&strike(kit.index(), note, 127, 2.0, &[(knob, 0.0)]), -40.0);
        let full = decay_time(&whole, -40.0);
        assert!(half < full * 0.75 && least < half * 0.6, "note {note}: {full:.3} → {half:.3} → {least:.3} s");
    }
    for kit in KITS {
        assert_eq!(param_share(kit, P_BD_DECAY, 0.25), Some(0.55));
        assert_eq!(param_share(kit, P_SD_TUNE, 0.25), None);
    }
    assert_eq!(param_share(DrumKit::KitPaper, P_OH_DECAY, 0.25), None);
}

/// The rack's ceiling holds with each kit at its loudest: every sound alone,
/// the backbeat — every kick under the snare, the clap and a hat — and one
/// of each family struck on one sample, at full velocity, plain and with
/// DRIVE and TUNE at the top, clear −1 dBFS with the output saturator
/// working less than 2 dB, as every other kit does.
#[test]
fn the_kits_stay_under_the_ceiling() {
    const TARGET: f32 = 0.891;
    let squeeze = |p: f32| 20.0 * (saturation_input(p) / p).log10();
    let driven = [(P_DRIVE, 1.0), (P_BD_TUNE, 1.0), (P_SD_TUNE, 1.0)];
    for kit in KITS {
        let mut worst = (0.0f32, String::new());
        let mut check = |notes: &[u8], what: String| {
            for (knobs, how) in [(&[][..], ""), (&driven[..], " driven")] {
                let p = peak(&together(kit.index(), notes, 0.5, knobs));
                assert!(p <= TARGET, "{} {what}{how}: peak {p:.3}", kit.label());
                assert!(squeeze(p) <= 2.0, "{} {what}{how}: saturator at {:.2} dB", kit.label(), squeeze(p));
                if p > worst.0 {
                    worst = (p, format!("{what}{how}"));
                }
            }
        };
        for note in own(kit) {
            check(&[note], format!("note {note}"));
        }
        let backbeat: Vec<u8> =
            [Role::Snare, Role::Clap, Role::ClosedHat].into_iter().filter_map(|r| kit.role_note(r)).collect();
        for kick in run(kit, Family::Kick) {
            let mut notes = vec![kick];
            notes.extend(&backbeat);
            check(&notes, format!("kick {kick} on the backbeat"));
        }
        let longest = FAMILIES.iter().map(|&f| table(kit).sounds(f).len()).max().unwrap();
        for k in 0..longest {
            let set: Vec<u8> = FAMILIES.iter().filter_map(|&f| run(kit, f).get(k).copied()).collect();
            check(&set, format!("family set {k}"));
        }
        assert!(worst.0 > 0.6, "{} never comes near full scale: {worst:?}", kit.label());
    }
}

/// Playing, choking and retriggering every sound never reaches the
/// allocator.
#[test]
fn the_kits_never_reach_the_allocator() {
    use crate::synth::tests::allocations_during;
    for kit in KITS {
        let mut rack = DrumRack::new();
        rack.init(SR, 512);
        rack.set_parameter(P_KIT, kit_knob(kit.index()));
        let hits: Vec<MidiEvent> = mapped(kit).map(|n| note_on(n, 100, u32::from(n) % 64)).collect();
        let mut out = vec![0.0f32; 512];
        let allocations = allocations_during(|| {
            rack.process(&[], &mut [&mut out], &hits);
            for _ in 0..100 {
                rack.process(&[], &mut [&mut out], &[]);
            }
            rack.process(&[], &mut [&mut out], &hits);
        });
        assert_eq!(allocations, 0, "the {} voice path allocated", kit.label());
    }
}

/// Neighbouring velocities are different takes — not one waveform scaled —
/// but only a little different.
#[test]
fn every_velocity_is_its_own_take() {
    for kit in KITS {
        for note in [role(kit, Role::Kick), role(kit, Role::Snare), role(kit, Role::ClosedHat)] {
            let a = strike(kit.index(), note, 100, 0.3, &[]);
            let b = strike(kit.index(), note, 101, 0.3, &[]);
            let dot: f64 = a.iter().zip(&b).map(|(&x, &y)| f64::from(x) * f64::from(y)).sum();
            let energy = |x: &[f32]| x.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
            let alike = dot / (energy(&a) * energy(&b)).sqrt();
            assert!(alike < 0.999, "{} {note}: velocities 100 and 101 are one waveform: {alike:.4}", kit.label());
            // Loudness, not peak: these drums are barely limited, so a take's
            // noise lands its highest sample a decibel or two either way,
            // which is a different spike and not a different level.
            let level = 10.0 * (energy(&b) / energy(&a)).log10();
            assert!(level.abs() < 1.0, "{} {note}: neighbouring takes differ by {level:.2} dB", kit.label());
        }
    }
}

/// The same hit is the same sound whatever was played before it — on the
/// same voice, after every other sound of the kit, through every comb, room,
/// line, register and bank — so an export is exactly what was heard.
#[test]
fn a_hit_does_not_remember_the_last_one() {
    for kit in KITS {
        for note in own(kit) {
            let fresh = strike(kit.index(), note, 110, 0.3, &[]);
            let mut rack = DrumRack::new();
            rack.init(SR, 256);
            rack.set_parameter(P_KIT, kit_knob(kit.index()));
            let mut block = vec![0.0f32; 256];
            // Everything else first, rung out to silence, then this note.
            let before: Vec<MidiEvent> = own(kit).map(|n| note_on(n, 127, 0)).collect();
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
            assert!(worst < 1e-6, "{} note {note} remembered an earlier hit: {worst:e}", kit.label());
        }
    }
}
