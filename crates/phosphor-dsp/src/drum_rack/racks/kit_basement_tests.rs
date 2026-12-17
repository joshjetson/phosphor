//! Basement Twelve, and the sampler-era machine stage it plays through.

use super::super::tests::{decay_time, level_param, note_on, peak, strike, strongest, SR};
use super::super::*;
use super::kit_basement::{pad, Pad, FIRST, LAYOUT};
use super::sampler_era::{companded, strike_level, Era, Machine, Output, SP_FIXED_HZ};

const KIT: usize = 18;

/// Every note the kit plays.
fn mapped() -> impl Iterator<Item = u8> {
    (0u8..128).filter(|&n| pad(n).is_some())
}

// Later kits are appended after it.
const _: () = assert!(KIT_COUNT > KIT);

#[test]
fn the_kit_is_appended_after_the_acoustic_kits() {
    assert_eq!(KIT_LABELS[KIT], "basement");
    assert_eq!(DrumKit::from_index(KIT), DrumKit::KitBasement);
    assert_eq!(DrumKit::KitBasement.index(), KIT);
    assert_eq!(DrumKit::from_index(17), DrumKit::KitStudio, "the kits before it kept their places");
    assert_eq!(DrumKit::from_param(kit_knob(KIT)), DrumKit::KitBasement);
}

/// The kit's own sounds run contiguously from middle C in family order,
/// and the names the renders are filed under say which family.
#[test]
fn the_pads_run_from_middle_c_in_families() {
    assert_eq!(FIRST, 60);
    const ORDER: [&str; 7] = ["kick", "snare", "rim", "clap", "hat", "cymbal", "perc"];
    let rank: Vec<usize> = LAYOUT
        .iter()
        .map(|p| {
            let family = p.name().split('-').next().unwrap();
            ORDER.iter().position(|o| *o == family).unwrap_or_else(|| panic!("{family}"))
        })
        .collect();
    assert!(rank.windows(2).all(|w| w[0] <= w[1]), "{rank:?}");
    for (i, &p) in LAYOUT.iter().enumerate() {
        assert_eq!(pad(FIRST + i as u8), Some(p));
    }
}

/// The General MIDI notes play the kit's own sound for that part, sample
/// for sample: an alias, not a second sound.
#[test]
fn every_general_midi_note_plays_its_family_sound() {
    const ALIASES: [(u8, Pad); 17] = [
        (35, Pad::KickRound),
        (36, Pad::KickDusty),
        (37, Pad::CrossStick),
        (38, Pad::SnareCrack),
        (39, Pad::SnareClap),
        (40, Pad::SnareFat),
        (42, Pad::HatClosed),
        (44, Pad::HatPedal),
        (46, Pad::HatOpen),
        (49, Pad::Crash),
        (51, Pad::Ride),
        (52, Pad::Crash), // chinese
        (53, Pad::Ride),  // ride bell
        (54, Pad::Tambourine),
        (55, Pad::Crash), // splash
        (57, Pad::Crash), // crash 2
        (59, Pad::Ride),  // ride 2
    ];
    for (gm, sound) in ALIASES {
        let own = FIRST + LAYOUT.iter().position(|&p| p == sound).unwrap() as u8;
        let a = strike(KIT, gm, 110, 0.4, &[]);
        assert!(peak(&a) > 0.005, "note {gm} is silent");
        assert_eq!(a, strike(KIT, own, 110, 0.4, &[]), "note {gm} is not {}", sound.name());
    }
    assert_eq!(mapped().count(), LAYOUT.len() + ALIASES.len());
}

/// Every other note is silent, and strikes nothing.
#[test]
fn notes_off_the_map_are_silent() {
    for note in 0u8..128 {
        let x = strike(KIT, note, 127, 0.1, &[]);
        if pad(note).is_some() {
            assert!(peak(&x) > 0.005, "note {note} should sound");
        } else {
            assert_eq!(peak(&x), 0.0, "note {note} should be silent");
        }
    }
    // A silent note does not take a voice from one that is ringing: all
    // sixteen voices busy, then every silent note.
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(KIT));
    let mut out = vec![0.0f32; 256];
    let busy: Vec<u8> = mapped().take(16).collect();
    let hits: Vec<MidiEvent> = busy.iter().map(|&n| note_on(n, 127, 0)).collect();
    rack.process(&[], &mut [&mut out], &hits);
    let silent: Vec<MidiEvent> =
        (0u8..128).filter(|&n| pad(n).is_none()).map(|n| note_on(n, 127, 0)).collect();
    rack.process(&[], &mut [&mut out], &silent);
    assert!(rack.voices.iter().all(|v| busy.contains(&v.note)), "a silent note took a voice");
}

/// The bands the spectral distance is measured in: a third of an octave
/// from 40 Hz to 16 kHz. Platinum Era's tests measure in the same bands.
pub(super) fn bands(x: &[f32]) -> Vec<f64> {
    let mut out = Vec::new();
    let mut hz = 40.0;
    while hz < 16_000.0 {
        let mut f = Svf::new();
        let e: f64 = x.iter().map(|&s| f.bandpass(f64::from(s), hz, 4.3, SR).powi(2)).sum();
        out.push(10.0 * (e + 1e-12).log10());
        hz *= 2f64.powf(1.0 / 3.0);
    }
    // Relative to the loudest band, so this is shape and not level.
    let top = out.iter().copied().fold(f64::MIN, f64::max);
    out.iter().map(|b| (b - top).max(-60.0)).collect()
}

/// No two of the twenty are one sound at two pitches or two levels: each
/// pair differs in spectral shape by several dB across the bands, or in how
/// long it rings.
#[test]
fn every_sound_is_its_own() {
    let rendered: Vec<(Pad, Vec<f64>, f64)> = LAYOUT
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let x = strike(KIT, FIRST + i as u8, 127, 1.0, &[]);
            (p, bands(&x), decay_time(&x, -20.0))
        })
        .collect();
    for (i, (a, ba, da)) in rendered.iter().enumerate() {
        for (b, bb, db) in &rendered[i + 1..] {
            let shape = (ba.iter().zip(bb).map(|(x, y)| (x - y).powi(2)).sum::<f64>()
                / ba.len() as f64)
                .sqrt();
            let ring = (da / db).max(db / da);
            assert!(
                shape > 4.0 || ring > 1.6,
                "{} and {} are too alike: {shape:.1} dB apart, rings {da:.3}/{db:.3} s",
                a.name(),
                b.name()
            );
        }
    }
}

/// The long sounds are heard to the end of their own decay, not cut off
/// by the rack: the open hat, the ride, the crash and the crack snare's room
/// each take as long as they were designed to reach −60 dB, and fade the
/// last 20 dB of the way rather than stopping.
#[test]
fn the_long_sounds_ring_out() {
    for (sound, at_least) in
        [(Pad::HatOpen, 0.8), (Pad::Ride, 2.5), (Pad::Crash, 1.3), (Pad::SnareCrack, 0.45)]
    {
        let note = FIRST + LAYOUT.iter().position(|&p| p == sound).unwrap() as u8;
        let x = strike(KIT, note, 127, 4.0, &[]);
        let (forty, sixty) = (decay_time(&x, -40.0), decay_time(&x, -60.0));
        assert!(sixty > at_least, "{} reached −60 dB after {sixty:.3} s", sound.name());
        assert!(sixty - forty > 0.1, "{} stopped rather than faded: {forty:.3} → {sixty:.3} s", sound.name());
    }
}

/// The closed and the pedal hat take the hi-hat from an open or half-open
/// one, on the kit's own notes and on General MIDI's.
#[test]
fn a_closed_hat_chokes_the_open_ones() {
    for (open, closed) in [(73u8, 70u8), (46, 42), (72, 71), (46, 44)] {
        let mut rack = DrumRack::new();
        rack.init(SR, 256);
        rack.set_parameter(P_KIT, kit_knob(KIT));
        let mut tail = 0.0f32;
        let mut out = vec![0.0f32; 256];
        for block in 0..40 {
            let events: &[MidiEvent] = match block {
                0 => &[note_on(open, 127, 0)],
                8 => &[note_on(closed, 127, 0)],
                _ => &[],
            };
            out.fill(0.0);
            rack.process(&[], &mut [&mut out], events);
            // 90 ms after the closed hat, past its own ring.
            if block >= 24 {
                tail = tail.max(peak(&out));
            }
        }
        let alone = strike(KIT, open, 127, 0.24, &[]);
        let uncut = peak(&alone[(0.140 * SR) as usize..]);
        assert!(tail < uncut * 0.1, "{open} rang on at {tail:.5} after {closed}; alone {uncut:.5}");
    }
}

/// Velocity 40 is a ghost note: well down, not the 6 dB the machines' trigger
/// bus gives.
#[test]
fn velocity_reaches_down_to_a_ghost_note() {
    let full = peak(&strike(KIT, 64, 127, 0.5, &[]));
    let ghost = peak(&strike(KIT, 64, 40, 0.5, &[]));
    let down = 20.0 * (ghost / full).log10();
    assert!((-20.0..-15.0).contains(&down), "velocity 40 is {down:.1} dB");
    assert!((strike_level(1.0, 1.0) - 1.0).abs() < 1e-12);
    // With ACCENT at the bottom every hit is the same, as on the machines.
    assert_eq!(strike_level(0.0, 0.2), 1.0);
}

/// Each sound answers its own fader and no other.
#[test]
fn every_pad_answers_its_own_strip() {
    let machine = DrumKit::KitBasement;
    for note in FIRST..FIRST + LAYOUT.len() as u8 {
        let own = level_param(instrument_of(note, machine));
        assert!(machine.is_live(own), "note {note} plays from a dead fader");
        let loud = strike(KIT, note, 127, 0.3, &[]);
        assert_eq!(peak(&strike(KIT, note, 127, 0.3, &[(own, 0.0)])), 0.0, "note {note}");
        let other = if own == P_BD_LEVEL { P_SD_LEVEL } else { P_BD_LEVEL };
        assert_eq!(strike(KIT, note, 127, 0.3, &[(other, 0.0)]), loud, "note {note}");
    }
}

/// TUNE is the sampler's pitch slider: it moves the playback ratio, so the
/// kick comes out higher *and* shorter.
#[test]
fn tune_moves_pitch_and_length_together() {
    let low = strike(KIT, 63, 127, 2.0, &[(P_BD_TUNE, 0.0)]);
    let high = strike(KIT, 63, 127, 2.0, &[(P_BD_TUNE, 1.0)]);
    let pitch = |x: &[f32]| strongest(&x[(0.08 * SR) as usize..(0.08 * SR) as usize + 16384], 30.0, 120.0, 0.25);
    let ratio = pitch(&high) / pitch(&low);
    // ±2.4 semitones is a ratio of 1.32 end to end.
    assert!((ratio - 1.32).abs() < 0.04, "pitch moved by {ratio:.3}");
    assert!(decay_time(&high, -20.0) < decay_time(&low, -20.0) / 1.2);
}

/// Playing and choking every sound of the kit never reaches the allocator.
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
        for _ in 0..200 {
            rack.process(&[], &mut [&mut out], &[]);
        }
        rack.process(&[], &mut [&mut out], &hits);
    });
    assert_eq!(allocations, 0, "the sampler-era voice path allocated");
}

// ── The machine stage ──

/// Dropping samples at a ratio of 0.75 reads three words for every four DAC
/// ticks, in order, never skipping one and never reading ahead.
#[test]
fn drop_sample_playback_reads_at_the_ratio() {
    let mut era = Era::new();
    era.start();
    let words: Vec<u32> = (0..400).map(|_| era.due(0.75)).collect();
    assert_eq!(words.iter().sum::<u32>(), 300);
    assert!(words.iter().all(|&w| w <= 1));
    assert_eq!(&words[..6], &[1, 0, 1, 1, 1, 0]);
    // Above 1 the skipped words are still read, for the recording's filters.
    let mut era = Era::new();
    era.start();
    let words: u32 = (0..400).map(|_| era.due(1.5)).sum();
    assert_eq!(words, 599);
}

/// The MPC60's compander keeps the error a roughly constant fraction of the
/// signal, where twelve linear bits leave it at one size under everything.
#[test]
fn companding_follows_the_signal_down() {
    let error = |amplitude: f64, through: &dyn Fn(f64) -> f64| {
        let mut worst: f64 = 0.0;
        for i in 0..1000 {
            let x = amplitude * (i as f64 * 0.0137).sin();
            worst = worst.max((through(x) - x).abs());
        }
        worst / amplitude
    };
    let linear = |x| DrumVoice::quantize(x, 12);
    let mu = |x| companded(x, 12);
    // At −60 dB the linear words are a coarse fraction of the signal and the
    // companded ones are not.
    assert!(error(0.001, &linear) > 0.2);
    assert!(error(0.001, &mu) < 0.05);
    // Near full scale the compander's steps are the coarser of the two.
    assert!(error(0.9, &mu) > error(0.9, &linear));
}

/// The three kinds of output, fed the same held words: outs 7-8 pass the
/// hold's edges, outs 3-6 round them off, and outs 1-2 close as the hit
/// goes on.
#[test]
fn the_outputs_shape_what_leaves_the_machine() {
    const HOST: f64 = 48_000.0;
    // An 8 kHz square, as words held by the DAC, from `from` seconds in.
    let level = |out: Output, from: f64| {
        let machine = Machine::sp(1.0, out);
        let mut era = Era::new();
        era.start();
        let mut sum = 0.0;
        for n in 0..4800 {
            if n % 3 == 0 {
                era.latch(if (n / 3) % 2 == 0 { 0.5 } else { -0.5 }, machine);
            }
            let y = era.output(machine, from + n as f64 / HOST, HOST);
            if n >= 2400 {
                sum += y * y;
            }
        }
        (sum / 2400.0).sqrt()
    };
    let swept = Output::Swept { from: 9_000.0, to: 2_500.0, tau: 0.06 };
    let raw = level(Output::Raw, 0.0);
    assert!((raw - 0.5).abs() < 1e-9, "outs 7-8 changed the words: {raw}");
    assert!(level(Output::Fixed(SP_FIXED_HZ), 0.0) < raw * 0.85);
    assert!(level(swept, 0.5) < level(swept, 0.0) * 0.7, "outs 1-2 did not close");
}
