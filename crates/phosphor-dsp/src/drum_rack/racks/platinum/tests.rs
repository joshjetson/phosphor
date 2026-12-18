//! Platinum Era: the layout, the hi-hat, the panel, the loudness and the
//! real-time contract.

use super::super::super::tests::{decay_time, energy_split, level_param, note_on, peak, strike, strongest, SR};
use super::super::super::*;
use super::super::kit_basement_tests::bands;
use super::{pad, role_note, Family, FIRST, LAST};
use crate::drum_rack::DrumRole as Role;
use crate::level::saturation_input;

const KIT: usize = 19;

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
    let k = family.sounds().iter().position(|s| s.name == name).unwrap_or_else(|| panic!("no {name}"));
    family.first() + k as u8
}

/// The note a role plays.
fn role(role: Role) -> u8 {
    role_note(role).unwrap_or_else(|| panic!("{role:?} has no note"))
}

/// The `k`th sound of every family that has one.
fn kth(k: usize) -> Vec<u8> {
    Family::ALL.iter().filter(|f| k < f.sounds().len()).map(|f| f.first() + k as u8).collect()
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

/// The eighty-eight keys of a piano, A0 to C8, every one a sound, each
/// family in one unbroken run in the order the panel names them, the runs
/// sized to the reference library.
#[test]
fn the_families_run_up_the_keyboard() {
    assert_eq!((FIRST, LAST), (21, 108));
    let sizes: Vec<usize> = Family::ALL.iter().map(|f| f.sounds().len()).collect();
    assert_eq!(sizes, [15, 25, 21, 14, 13]);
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

/// Each role plays a sound of its own family, and the pedal hat is the
/// first, tightest, of the closed hats.
#[test]
fn every_role_has_a_sound_of_its_family() {
    let wanted = [
        (Role::Kick, Family::Kick),
        (Role::AltKick, Family::Kick),
        (Role::Snare, Family::Snare),
        (Role::AltSnare, Family::Snare),
        (Role::Clap, Family::Clap),
        (Role::ClosedHat, Family::Hat),
        (Role::PedalHat, Family::Hat),
        (Role::OpenHat, Family::Open),
    ];
    for (r, family) in wanted {
        assert_eq!(pad(role(r)).map(|(f, _)| f), Some(family), "{r:?}");
    }
    assert_ne!(role(Role::Kick), role(Role::AltKick));
    assert_ne!(role(Role::Snare), role(Role::AltSnare));
    assert_ne!(role(Role::ClosedHat), role(Role::PedalHat));
    assert_eq!(role(Role::PedalHat), Family::Hat.first());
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
    // Kicks: nothing that chokes anything.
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

/// No two of the eighty-eight are one sound at two pitches or two levels:
/// every pair differs in spectral shape by several dB across the bands, or
/// in how long it rings — to −20 dB, or to −40, which is where a gated sound
/// and one left to ring part company — or in how hard it was compressed.
#[test]
fn every_sound_is_its_own() {
    let rendered: Vec<(u8, Vec<f64>, [f64; 2], f64)> = own()
        .map(|note| {
            let x = strike(KIT, note, 127, 1.5, &[]);
            (note, bands(&x), [decay_time(&x, -20.0), decay_time(&x, -40.0)], crest(&x))
        })
        .collect();
    let mut alike = Vec::new();
    for (i, (a, ba, da, ca)) in rendered.iter().enumerate() {
        for (b, bb, db, cb) in &rendered[i + 1..] {
            let shape = (ba.iter().zip(bb).map(|(x, y)| (x - y).powi(2)).sum::<f64>() / ba.len() as f64).sqrt();
            let ring = (0..2).map(|k| (da[k] / db[k]).max(db[k] / da[k])).fold(0.0, f64::max);
            let squeeze = (ca - cb).abs();
            if !(shape > 2.5 || ring > 1.4 || squeeze > 3.0) {
                alike.push(format!(
                    "notes {a} and {b}: {shape:.1} dB apart, rings {da:.3?}/{db:.3?} s, crests {ca:.1}/{cb:.1} dB"
                ));
            }
        }
    }
    assert!(alike.is_empty(), "too alike:\n{}", alike.join("\n"));
}

/// The sixty sounds the owner approved, as they measured when he did: for
/// each, the rms of a full-velocity hit and the shares of its energy below
/// 300 Hz and above 3 kHz. Sums over a whole render, so they hold on every
/// platform's maths library — see `energy_split` — while any change to a
/// recipe, its drive, its family's stage or its take moves them by far more
/// than the allowance. Growing the kit moved their notes and nothing else.
#[rustfmt::skip]
const APPROVED: [(Family, &str, [f64; 3]); 60] = [
    (Family::Kick, "punch", [3.948814368e-2, 8.797519964e-1, 1.827080529e-3]),
    (Family::Kick, "knock", [4.311090909e-2, 8.396345387e-1, 2.478652277e-3]),
    (Family::Kick, "sub-thump", [6.776833391e-2, 9.227480091e-1, 9.626251598e-4]),
    (Family::Kick, "layered", [2.676833119e-2, 7.652409684e-1, 1.176234710e-2]),
    (Family::Kick, "felt-ping", [5.871759388e-2, 8.926129133e-1, 1.509521295e-3]),
    (Family::Kick, "clicky", [3.508089133e-2, 8.567030072e-1, 1.106297680e-2]),
    (Family::Kick, "slammed", [5.918950651e-2, 9.579782540e-1, 2.167289326e-3]),
    (Family::Kick, "dirty", [2.725376553e-2, 8.650842116e-1, 8.924655217e-3]),
    (Family::Kick, "air-push", [5.927498334e-2, 9.178277391e-1, 1.019120659e-3]),
    (Family::Kick, "overdriven", [5.272001192e-2, 7.730627529e-1, 8.671576256e-3]),
    (Family::Kick, "long-boom", [3.695941574e-2, 8.653510275e-1, 1.778912754e-3]),
    (Family::Kick, "live-room", [6.062820245e-2, 9.475083709e-1, 1.746953912e-3]),
    (Family::Snare, "tight-crack", [4.684294901e-3, 7.525056817e-2, 3.399578431e-1]),
    (Family::Snare, "thud", [7.622875897e-3, 3.234941742e-1, 2.287124355e-1]),
    (Family::Snare, "fat-comb", [1.449335868e-2, 2.393968435e-1, 2.690693995e-1]),
    (Family::Snare, "dark-ring", [9.086228739e-3, 1.090062255e-1, 1.974675548e-1]),
    (Family::Snare, "snappy", [1.279860317e-2, 1.054666889e-1, 4.768383677e-1]),
    (Family::Snare, "live-wires", [5.405374996e-3, 1.719279551e-2, 4.413892991e-1]),
    (Family::Snare, "stacked", [1.048681865e-2, 9.234357266e-2, 3.671024770e-1]),
    (Family::Snare, "squeezed", [1.049911562e-2, 2.619673900e-1, 1.772528207e-1]),
    (Family::Snare, "sizzle", [1.587261538e-2, 1.600310774e-1, 4.218594046e-1]),
    (Family::Snare, "plate", [1.584857172e-2, 2.233866575e-1, 1.683336733e-1]),
    (Family::Snare, "deep-tom", [2.400327259e-2, 3.774497506e-1, 1.040607452e-1]),
    (Family::Snare, "far-room", [1.120882005e-2, 1.136504518e-1, 3.842049867e-1]),
    (Family::Clap, "tight-dark", [1.180040097e-2, 7.698376236e-2, 1.835537198e-1]),
    (Family::Clap, "four-hands", [1.099553052e-2, 3.221026317e-2, 3.197045100e-1]),
    (Family::Clap, "palm-body", [8.698715310e-3, 1.614812855e-1, 1.913728599e-1]),
    (Family::Clap, "bright-snap", [6.686185939e-3, 4.599617815e-2, 4.629192319e-1]),
    (Family::Clap, "squashed", [1.600833202e-2, 2.452227179e-2, 4.011988928e-1]),
    (Family::Clap, "classic", [8.509914544e-3, 2.658965338e-2, 3.523154330e-1]),
    (Family::Clap, "warm-room", [9.300646396e-3, 3.137570608e-2, 3.144557264e-1]),
    (Family::Clap, "flutter", [1.014538861e-2, 6.282532400e-2, 2.007477219e-1]),
    (Family::Clap, "layered", [1.079055308e-2, 1.986151267e-2, 3.789953907e-1]),
    (Family::Clap, "flam-plate", [9.317512741e-3, 2.019522947e-2, 3.910136250e-1]),
    (Family::Clap, "dark-plate", [1.407496315e-2, 5.897293255e-2, 2.080449394e-1]),
    (Family::Clap, "hall", [1.146806818e-2, 3.586181624e-2, 2.949727905e-1]),
    (Family::Hat, "tight", [4.039151621e-3, 4.127835848e-3, 5.811388394e-1]),
    (Family::Hat, "stick-tick", [2.027100494e-3, 6.070738644e-3, 5.851753928e-1]),
    (Family::Hat, "air", [3.900672784e-3, 9.872361521e-4, 6.565078365e-1]),
    (Family::Hat, "dark-fm", [3.617655436e-3, 9.199502075e-3, 5.037169816e-1]),
    (Family::Hat, "two-plates", [2.437069749e-3, 3.102155252e-3, 6.037749513e-1]),
    (Family::Hat, "trashy-comb", [3.506612616e-3, 1.746792132e-2, 5.365356180e-1]),
    (Family::Hat, "bright-fm", [4.171398483e-3, 1.480293629e-3, 6.366950484e-1]),
    (Family::Hat, "lo-fi", [5.539586453e-3, 2.920024665e-1, 1.739305393e-1]),
    (Family::Hat, "chatter", [4.100856045e-3, 3.559727557e-3, 5.854190657e-1]),
    (Family::Hat, "ringing-plate", [5.281216348e-3, 1.330504746e-3, 6.407044415e-1]),
    (Family::Hat, "beads", [5.676808829e-3, 4.078533061e-3, 5.735605842e-1]),
    (Family::Hat, "closing", [4.843920370e-3, 1.009048963e-2, 5.005715183e-1]),
    (Family::Open, "trashy-ring", [6.754916721e-3, 7.961159563e-2, 1.881820982e-1]),
    (Family::Open, "gated-bands", [7.004450176e-3, 3.292706793e-3, 5.951012861e-1]),
    (Family::Open, "high-modes", [5.994650190e-3, 8.751824524e-4, 6.603179131e-1]),
    (Family::Open, "pulse-metal", [9.199759665e-3, 5.786366915e-3, 5.150687276e-1]),
    (Family::Open, "gated-plates", [7.904222033e-3, 3.321369359e-3, 5.927586605e-1]),
    (Family::Open, "swell", [6.112962121e-3, 1.911201312e-3, 6.224878021e-1]),
    (Family::Open, "air-tail", [7.449321648e-3, 1.490567164e-3, 6.393636290e-1]),
    (Family::Open, "loose-plates", [4.800053222e-3, 2.469820792e-3, 6.052159000e-1]),
    (Family::Open, "trash-fm", [1.231402300e-2, 2.336103730e-1, 3.091265620e-1]),
    (Family::Open, "band-layers", [1.597019469e-2, 2.344076983e-3, 6.154077601e-1]),
    (Family::Open, "dual-comb", [8.406251726e-3, 3.643913391e-3, 5.645781731e-1]),
    (Family::Open, "wash", [8.093668324e-3, 1.522366313e-3, 6.348984372e-1]),
];

/// The sixty approved sounds play exactly what they played: within one part
/// in a hundred thousand, where the smallest real change to a recipe moves
/// these by a part in a thousand or more.
#[test]
fn the_sixty_approved_sounds_are_unchanged() {
    for (family, name, want) in APPROVED {
        let x = strike(KIT, note_of(family, name), 127, 3.0, &[]);
        let [e, low, high] = energy_split(&x);
        let got = [(e / x.len() as f64).sqrt(), low / e, high / e];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() <= w.abs() * 1e-5, "{} {name} moved: {got:?}, approved {want:?}", family.name());
        }
    }
}

/// The long sounds are heard to the end of their own decay rather than cut
/// off by the rack: each takes as long as it was built to reach −60 dB, and
/// fades the last 20 dB of the way rather than stopping.
#[test]
fn the_long_sounds_ring_out() {
    for (family, name, at_least) in [
        (Family::Open, "band-layers", 1.2),
        (Family::Open, "dual-comb", 1.4),
        (Family::Open, "wash", 1.4),
        (Family::Open, "cascade", 0.6),
        (Family::Kick, "live-room", 0.5),
        (Family::Clap, "hall", 0.4),
    ] {
        let note = note_of(family, name);
        let x = strike(KIT, note, 127, 4.0, &[]);
        let (forty, sixty) = (decay_time(&x, -40.0), decay_time(&x, -60.0));
        assert!(sixty > at_least, "{name} reached −60 dB after {sixty:.3} s");
        assert!(sixty - forty > 0.02, "{name} stopped rather than faded: {forty:.3} → {sixty:.3} s");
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

/// Any hat takes the hi-hat from a ringing open one — both ends of the
/// closed run and the role notes in it, and another open hat from either
/// end of theirs — and a clap takes nothing.
#[test]
fn the_kit_has_one_hi_hat() {
    let open = note_of(Family::Open, "dual-comb");
    let last_closed = Family::Open.first() - 1;
    for cut in [
        Family::Hat.first(),
        last_closed,
        role(Role::ClosedHat),
        role(Role::PedalHat),
        role(Role::OpenHat),
        Family::Open.first(),
        LAST,
    ] {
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
    // The run's edges: the last clap and the first kick choke nothing.
    for spare in [Family::Hat.first() - 1, FIRST] {
        let mut rack = DrumRack::new();
        rack.init(SR, 256);
        rack.set_parameter(P_KIT, kit_knob(KIT));
        let mut out = vec![0.0f32; 256];
        rack.process(&[], &mut [&mut out], &[note_on(open, 127, 0), note_on(spare, 127, 1)]);
        assert!(rack.voices.iter().any(|v| v.note == open && v.active && v.choked_at.is_infinite()), "note {spare} choked");
    }
    // And it is heard to stop: the pedal hat is over in 60 ms, and 100 ms
    // after it the open hat is gone too.
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    let mut out = vec![0.0f32; 256];
    let mut tail = 0.0f32;
    for block in 0..60 {
        let events: &[MidiEvent] = match block {
            0 => &[note_on(open, 127, 0)],
            20 => &[note_on(role(Role::PedalHat), 127, 0)],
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
/// live — at both ends of every run.
#[test]
fn every_family_answers_its_own_strip() {
    let machine = DrumKit::KitPlatinum;
    for family in Family::ALL {
        for note in [family.first(), family.first() + family.sounds().len() as u8 - 1] {
            let own = level_param(instrument_of(note, machine));
            assert!(machine.is_live(own), "{} plays from a dead fader", family.name());
            assert_eq!(peak(&strike(KIT, note, 127, 0.2, &[(own, 0.0)])), 0.0, "{note}");
            let other = if own == P_BD_LEVEL { P_SD_LEVEL } else { P_BD_LEVEL };
            assert_eq!(strike(KIT, note, 127, 0.2, &[(other, 0.0)]), strike(KIT, note, 127, 0.2, &[]), "{note}");
        }
    }
}

/// TUNE on the kick and snare strips is a sampler's pitch slider: the sound
/// comes out higher and shorter together.
#[test]
fn tune_moves_pitch_and_length_together() {
    let kick = note_of(Family::Kick, "long-boom");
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
    let open = note_of(Family::Open, "dual-comb");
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
    let longest = Family::ALL.iter().map(|f| f.sounds().len()).max().unwrap();
    for k in 0..longest {
        let notes = kth(k);
        check(&together(&notes, 0.3, &[]), format!("family set {k}"));
        check(&together(&notes, 0.3, &[(P_DRIVE, 1.0), (P_BD_TUNE, 1.0), (P_SD_TUNE, 1.0)]), format!("family set {k} driven"));
    }
    // The heaviest stack a producer makes: every kick under the backbeat's
    // snare and clap and a hat.
    let backbeat = [role(Role::Snare), role(Role::Clap), role(Role::ClosedHat)];
    for kick in Family::Kick.first()..Family::Snare.first() {
        let mut notes = vec![kick];
        notes.extend(backbeat);
        check(&together(&notes, 0.3, &[]), format!("kick {kick} on the backbeat"));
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
    let snare = role(Role::Snare);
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
/// same voice, after other sounds, through every comb, room, line, register
/// and set of wires — so an export is exactly what was heard.
#[test]
fn a_hit_does_not_remember_the_last_one() {
    let notes = [
        note_of(Family::Kick, "live-room"),
        note_of(Family::Kick, "octave-sub"),
        note_of(Family::Snare, "fat-comb"),
        note_of(Family::Snare, "live-wires"),
        note_of(Family::Snare, "plate"),
        note_of(Family::Snare, "spring"),
        note_of(Family::Snare, "coupled"),
        note_of(Family::Clap, "flutter"),
        note_of(Family::Clap, "crowd"),
        note_of(Family::Clap, "diffused"),
        note_of(Family::Hat, "trashy-comb"),
        note_of(Family::Hat, "digital"),
        note_of(Family::Open, "loose-plates"),
        note_of(Family::Open, "cascade"),
        note_of(Family::Open, "dual-comb"),
        note_of(Family::Open, "wash"),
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
