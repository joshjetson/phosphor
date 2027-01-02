//! The house's engineering rules: the same render in any blocks, rest
//! without changing a sample, silence in is silence out, a chord passed
//! through, a change of range crossed smoothly — and what it costs.

use std::time::Instant;

use super::*;
use crate::sung::{melody, sing, Voice, CLEAN};

/// **Render equals playback**: the same voice through blocks of any size
/// comes out the same to the bit, hops and all.
#[test]
fn any_blocks_render_the_same() {
    let x = sing(&melody(48.0), CLEAN, FS, 1).x;
    let settings = [(PARAM_RANGE, 1.0), (PARAM_SPEED, 10.0)];
    let (reference, hops) = run(&mut tune(&settings), &x, Follow { scale: C_MAJOR, chord: 0 }, 512);
    for block in [1usize, 64, 113, 1000] {
        let (y, h) = run(&mut tune(&settings), &x, Follow { scale: C_MAJOR, chord: 0 }, block);
        assert!(y.iter().zip(&reference).all(|(a, b)| a.to_bits() == b.to_bits()), "blocks of {block} changed the sound");
        assert_eq!(h, hops, "blocks of {block} changed the readings");
    }
}

/// **Silence in is silence out**, and a voice and then silence comes to
/// rest: resting from there is the same, sample for sample and hop for
/// hop, as running, and the next voice sounds as if it had run all along.
#[test]
fn silence_rests_without_changing_a_sample() {
    let _flush = phosphor_core::denormal::NoDenormals::new();
    let follow = Follow { scale: C_MAJOR, chord: 0 };
    let mut quiet = tune(&[]);
    let (y, _) = run(&mut quiet, &vec![0.0; 24_000], follow, 256);
    assert!(y.iter().all(|&v| v == 0.0), "silence in came out as sound");

    let voice = sing(&melody(64.0), CLEAN, FS, 5).x;
    let mut signal = voice.clone();
    signal.extend(std::iter::repeat_n(0.0, (2.0 * FS) as usize));
    signal.extend_from_slice(&voice[..(1.5 * FS) as usize]);
    let (mut awake, mut resting) = (tune(&[]), tune(&[]));
    let (mut rested, mut at) = (0usize, 0usize);
    for (n, chunk) in signal.chunks(300).enumerate() {
        let follow = if n % 40 < 20 { follow } else { Follow { scale: C_MAJOR, chord: 0b1001_0001 } };
        let (mut al, mut ar) = (chunk.to_vec(), chunk.to_vec());
        let (mut bl, mut br) = (chunk.to_vec(), chunk.to_vec());
        let (mut ha, mut hb) = (Vec::new(), Vec::new());
        awake.process(&mut al, &mut ar, follow, &mut |h| ha.push(h));
        if chunk.iter().all(|&v| v == 0.0) && resting.at_rest() {
            resting.rest(chunk.len(), follow, &mut |h| hb.push(h));
            bl.fill(0.0);
            br.fill(0.0);
            rested += chunk.len();
        } else {
            resting.process(&mut bl, &mut br, follow, &mut |h| hb.push(h));
        }
        assert!(al.iter().zip(&bl).all(|(a, b)| a.to_bits() == b.to_bits()), "resting changed the sound after frame {at}");
        assert_eq!(ha, hb, "resting changed the readings after frame {at}");
        assert_eq!(awake.now(), resting.now(), "resting changed what the face shows after frame {at}");
        at += chunk.len();
    }
    eprintln!("rested {:.2} s of the 2 s of silence", rested as f64 / FS);
    assert!(rested as f64 > 1.5 * FS, "it rested only {rested} frames");
}

/// Three sawtooth notes at once, a pad's chord.
fn chord(frames: usize) -> Vec<f32> {
    let notes = [48.0, 52.0, 55.0].map(hz);
    (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            let saw = |f: f64| (1..(0.5 * FS / f) as usize).map(|k| (std::f64::consts::TAU * f * k as f64 * t).sin() / k as f64).sum::<f64>();
            (0.1 * notes.iter().map(|&f| saw(f)).sum::<f64>()) as f32
        })
        .collect()
}

/// **More than one note is passed through**, and said: a chord is heard as
/// a chord within half a second and left uncorrected; a voice, clean or
/// breathy, never is.
#[test]
fn a_chord_is_heard_as_one_and_passed_through() {
    for range in [Range::HighVoice, Range::LowVoice, Range::Instrument] {
        let x = chord((1.5 * FS) as usize);
        let mut t = tune(&[HARD[0], (PARAM_RANGE, Range::ALL.iter().position(|&r| r == range).unwrap() as f32)]);
        let (_, hops) = run(&mut t, &x, Follow { scale: C_MAJOR, chord: 0 }, 256);
        assert!(t.now().polyphonic, "{range:?}: a chord was not heard as one");
        let corrected = hops[hops.len() / 2..].iter().filter(|h| h.heard.is_some()).count();
        assert_eq!(corrected, 0, "{range:?}: {corrected} hops of the chord were corrected");
    }
    for (kind, voice) in [("clean", CLEAN), ("breathy", Voice { breath: 0.3, ..CLEAN })] {
        for (base, range) in [(48.0, 1.0), (64.0, 0.0)] {
            let mut t = tune(&[(PARAM_RANGE, range)]);
            let sung = sing(&melody(base), Voice { formants: if base > 60.0 { 1.2 } else { 1.0 }, ..voice }, FS, 2);
            let (mut l, mut r) = (sung.x.clone(), sung.x.clone());
            let mut ever = false;
            for (lc, rc) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                t.process(lc, rc, Follow { scale: C_MAJOR, chord: 0 }, &mut |_| {});
                ever |= t.now().polyphonic;
            }
            assert!(!ever, "a {kind} voice from {base} was taken for a chord");
        }
    }
}

/// **A change of range crosses over**: moving from a high voice to a low
/// one mid-note jumps to the new delay through a 20 ms crossfade, with no
/// step bigger than the voice's own.
#[test]
fn a_change_of_range_crosses_smoothly() {
    let x = sing(&[Note { vibrato: 40.0, ..plain(0.1, 1.4, 57.0) }], CLEAN, FS, 4).x;
    let mut t = tune(&[]);
    let (mut l, mut r) = (x.clone(), x.clone());
    let half = x.len() / 2;
    t.process(&mut l[..half], &mut r[..half], Follow::default(), &mut |_| {});
    t.set_param_natural(PARAM_RANGE, 1.0);
    t.process(&mut l[half..], &mut r[half..], Follow::default(), &mut |_| {});
    let step = |y: &[f32]| y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let (own, across) = (step(&x[half - 4800..half + 4800]), step(&l[half - 4800..half + 4800]));
    eprintln!("a change of range: the largest step {across:.4}, the voice's own {own:.4}");
    assert!(across <= own * 1.3, "the change of range stepped {across:.4} against {own:.4}");
    assert_eq!(t.latency(), range_latency(Range::LowVoice, FS));
}

/// **What one Tune costs**, at 48 kHz in blocks of 128, over a sung phrase
/// corrected hard. Run on its own in a release build, since a debug
/// build's timing says nothing:
///
///     cargo test -p phosphor-dsp --release --lib fx::tune::tests::engineering::cost -- --ignored --nocapture
#[test]
#[ignore = "timing: run alone in a release build"]
fn cost() {
    for (who, base, range) in [("high voice", 64.0, 0.0f32), ("low voice", 48.0, 1.0), ("bass", 40.0, 3.0)] {
        let x = sing(&melody(base), CLEAN, FS, 3).x;
        let seconds = x.len() as f64 / FS;
        let best = (0..3)
            .map(|_| {
                let mut t = tune(&[HARD[0], (PARAM_RANGE, range)]);
                let start = Instant::now();
                let _ = run(&mut t, &x, Follow { scale: C_MAJOR, chord: 0 }, 128);
                start.elapsed().as_secs_f64()
            })
            .fold(f64::MAX, f64::min);
        eprintln!("{who}: {:.3} % of one core", 100.0 * best / seconds);
    }
}
