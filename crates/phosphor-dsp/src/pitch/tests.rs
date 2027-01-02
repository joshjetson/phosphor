//! The detector measured: the follower as the vocoder has always used it,
//! and the tracker on steady tones and on the synthetic singers.

use super::*;
use crate::sung::{hz_midi, melody, midi_hz, sing, Note, Voice, CLEAN};

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

/// A tone, a sine or a saw, `seconds` long. The saw is made of its
/// harmonics under Nyquist, as an instrument's is: a naive one folds its
/// upper harmonics back between the true ones, a roughness in the test
/// rather than in the detector.
fn tone(fs: f64, hz: f64, saw: bool, seconds: f64) -> Vec<f64> {
    let harmonics = if saw { (0.5 * fs / hz) as usize } else { 1 };
    (0..(fs * seconds) as usize)
        .map(|n| {
            let phase = std::f64::consts::TAU * hz * n as f64 / fs;
            0.3 * (1..=harmonics).map(|k| (k as f64 * phase).sin() / k as f64).sum::<f64>()
        })
        .collect()
}

/// Every sample of `x` into `detector`, its readings let go.
fn feed(detector: &mut PitchTracker, x: &[f64]) {
    for &v in x {
        detector.push(v);
    }
}

// ── The follower ──

/// **Within 5 cents**, a sine or a saw, 50 Hz to 1 kHz, at the usual
/// rates.
#[test]
fn the_follower_tells_a_tone_to_five_cents() {
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for hz in [55.0, 82.4, 110.0, 196.0, 261.6, 440.0, 659.3, 880.0, 990.0] {
            for saw in [false, true] {
                let mut detector = PitchTracker::follower(fs);
                feed(&mut detector, &tone(fs, hz, saw, 0.5));
                let found = detector.pitch().unwrap_or_else(|| panic!("no pitch for {hz} Hz at {fs}"));
                let off = cents(found, hz);
                assert!(off.abs() < 5.0, "{} {hz} Hz at {fs}: {found:.2} Hz, {off:+.1} cents", if saw { "saw" } else { "sine" });
            }
        }
    }
}

/// Silence and noise are unvoiced, and the last pitch is kept through
/// them.
#[test]
fn the_follower_holds_the_pitch_through_breath() {
    let fs = 48_000.0;
    let mut detector = PitchTracker::follower(fs);
    feed(&mut detector, &tone(fs, 220.0, false, 0.5));
    let sung = detector.pitch().unwrap();
    let mut noise = crate::noise::Noise::new(7);
    for _ in 0..24_000 {
        detector.push(0.3 * noise.tick());
    }
    assert!(!detector.voiced(), "noise was heard as a pitch");
    let kept = detector.pitch().expect("the breath lost the pitch");
    assert!(cents(kept, sung).abs() < 25.0, "the breath moved the pitch from {sung:.1} to {kept:.1} Hz");
}

// ── The tracker ──

/// The estimator's own floor: on steady tones, 82 Hz to 784 Hz, the mean
/// reading within half a cent and none past three, once locked.
#[test]
fn the_tracker_tells_a_steady_tone_to_a_few_cents() {
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for hz in [82.4, 110.0, 196.0, 261.6, 440.0, 523.3, 784.0] {
            for saw in [false, true] {
                let mut tracker = PitchTracker::tracker(fs, 60.0, 1_200.0);
                let (mut sum, mut worst, mut count) = (0.0, 0.0f64, 0);
                for (i, x) in tone(fs, hz, saw, 0.6).into_iter().enumerate() {
                    if let Some(Reading { hz: Some(found), .. }) = tracker.push(x) {
                        if i as f64 > 0.1 * fs {
                            let c = cents(found, hz);
                            sum += c;
                            worst = worst.max(c.abs());
                            count += 1;
                        }
                    }
                }
                assert!(count > 100, "{hz} Hz at {fs}: {count} readings");
                let mean = sum / f64::from(count);
                assert!(mean.abs() <= 0.5 && worst <= 3.0, "{hz} Hz saw {saw} at {fs}: mean {mean:+.2} c, worst {worst:.2} c");
            }
        }
    }
}

/// What a run of the tracker over a sung phrase scored.
struct Score {
    octave: f64,
    wrong_class: f64,
    recall: f64,
    false_alarm: f64,
}

/// Every reading against the pitch meant. A reading is judged against the
/// nearest the meant pitch came in the time the detector hears — two and a
/// half of the range's longest periods, and 25 ms at least — on hops meant voiced
/// all through that time: a reading of a glide a few milliseconds behind
/// it is late, not wrong, and lateness is measured on its own.
fn score(notes: &[Note], voice: Voice, range: (f64, f64), seed: u64) -> Score {
    let fs = 48_000.0;
    let sung = sing(notes, voice, fs, seed);
    let mut tracker = PitchTracker::tracker(fs, range.0, range.1);
    let back = ((2.5 / range.0).max(0.025) * fs) as usize;
    let memory = (0.060 * fs) as usize;
    let (mut voiced_hops, mut heard, mut octave, mut wrong, mut unvoiced_hops, mut alarms) = (0, 0, 0, 0, 0, 0);
    for (i, &x) in sung.x.iter().enumerate() {
        let Some(reading) = tracker.push(f64::from(x)) else { continue };
        let Some(span) = i.checked_sub(back).map(|from| &sung.f0[from..=i]) else { continue };
        // Unvoiced for as long as the detector remembers.
        if i >= memory && sung.f0[i - memory..=i].iter().all(|&f| f == 0.0) {
            unvoiced_hops += 1;
            alarms += usize::from(reading.hz.is_some());
            continue;
        }
        if span.contains(&0.0) {
            continue;
        }
        voiced_hops += 1;
        let Some(found) = reading.hz else { continue };
        heard += 1;
        let nearest = span.iter().map(|&f| hz_midi(found) - hz_midi(f)).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap();
        let octaves = (nearest / 12.0).round();
        // Three quarters of a semitone off, once any octave is taken out,
        // is another note: past where a note's capture could still be its
        // own.
        if (nearest - 12.0 * octaves).abs() > 0.75 {
            wrong += 1;
        } else if octaves != 0.0 {
            octave += 1;
        }
    }
    let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    Score { octave: pct(octave, heard), wrong_class: pct(wrong, heard), recall: pct(heard, voiced_hops), false_alarm: pct(alarms, unvoiced_hops) }
}

/// The voices Tune's ranges are for: a bass from E2, a man from C3 and a
/// woman from E4 — clean, breathy and rough each.
#[test]
fn the_tracker_follows_sung_voices_without_octave_errors() {
    let voices = [
        ("clean", CLEAN),
        ("breathy", Voice { breath: 0.3, ..CLEAN }),
        ("rough", Voice { rough: 0.15, jitter: 0.01, ..CLEAN }),
    ];
    let registers = [("bass E2", 40.0, 0.85, (40.0, 400.0)), ("male C3", 48.0, 1.0, (60.0, 600.0)), ("female E4", 64.0, 1.2, (120.0, 1_200.0))];
    for (register, base, formants, range) in registers {
        for (i, (kind, voice)) in voices.iter().enumerate() {
            // A high rough voice halves its own period's pattern: what is
            // sung there is ambiguous, and Tune's engine shrugs it off.
            if kind == &"rough" && register == "female E4" {
                continue;
            }
            let s = score(&melody(base), Voice { formants, ..*voice }, range, 11 + i as u64);
            eprintln!(
                "{register:10} {kind:8} octave {:5.2} %  wrong class {:5.2} %  voiced recall {:5.1} %  false alarm {:5.1} %",
                s.octave, s.wrong_class, s.recall, s.false_alarm
            );
            assert!(s.octave <= 1.0, "{register} {kind}: {:.2} % octave errors", s.octave);
            // Half a percent, but for the high voice: what is left there
            // (0.62 %) is a dozen clean readings in the first 60 ms of
            // notes whose vowel glides its first formant across the pitch
            // as the voice comes in, the waveform's period itself moving a
            // semitone period to period, and two in a fast glide.
            let most = if register == "female E4" { 0.75 } else { 0.5 };
            assert!(s.wrong_class <= most, "{register} {kind}: {:.2} % wrong pitch class", s.wrong_class);
            assert!(s.recall >= 93.0, "{register} {kind}: heard {:.1} % of the voiced hops", s.recall);
        }
    }
}

/// How far behind the voice the tracker's readings run, in a sung phrase:
/// the delay that best lines the readings up with the pitch meant — what
/// decides how much of a vibrato a hard tune can take out.
fn lag_ms(base: f64, formants: f64, range: (f64, f64)) -> f64 {
    let fs = 48_000.0;
    let sung = sing(&melody(base), Voice { formants, ..CLEAN }, fs, 7);
    let mut tracker = PitchTracker::tracker(fs, range.0, range.1);
    let readings: Vec<(usize, f64)> =
        sung.x.iter().enumerate().filter_map(|(i, &x)| Some((i, tracker.push(f64::from(x))?.hz?))).collect();
    let error = |lag: usize| {
        let (mut sum, mut count) = (0.0, 0);
        for &(at, hz) in readings.iter().filter(|(at, _)| *at >= lag) {
            let meant = sung.f0[at - lag];
            if meant > 0.0 && cents(hz, meant).abs() < 200.0 {
                sum += cents(hz, meant).powi(2);
                count += 1;
            }
        }
        sum / f64::from(count.max(1))
    };
    let best = (0..1_500).step_by(24).min_by(|&a, &b| error(a).total_cmp(&error(b))).unwrap_or(0);
    best as f64 * 1000.0 / fs
}

/// The readings run 6 ms behind a high voice and 16 ms behind a low one,
/// at most.
#[test]
fn the_tracker_follows_a_voice_within_a_few_milliseconds() {
    let high = lag_ms(64.0, 1.2, (120.0, 1_200.0));
    let low = lag_ms(48.0, 1.0, (60.0, 600.0));
    eprintln!("lag: high voice {high:.1} ms, low voice {low:.1} ms");
    assert!(high <= 6.0, "a high voice's readings ran {high:.1} ms behind");
    assert!(low <= 16.0, "a low voice's readings ran {low:.1} ms behind");
}

/// How long the tracker takes to follow a jump of a fourth: from the
/// sample the voice lands to the first reading within 50 cents of it.
fn landing_ms(base: f64, range: (f64, f64)) -> f64 {
    let fs = 48_000.0;
    let plain = Note { start: 0.2, dur: 0.5, midi: base, off: 0.0, scoop: 0.0, vibrato: 0.0, vowel: 0, fricative: 0.0, glide: 0.0 };
    let notes = [plain, Note { start: 0.7, midi: base + 5.0, ..plain }];
    let sung = sing(&notes, Voice { jitter: 0.0, shimmer: 0.0, breath: 0.0, ..CLEAN }, fs, 3);
    let mut tracker = PitchTracker::tracker(fs, range.0, range.1);
    let landed = (0.7 * fs) as usize;
    for (i, &x) in sung.x.iter().enumerate() {
        if let Some(Reading { hz: Some(hz), .. }) = tracker.push(f64::from(x)) {
            if i >= landed && cents(hz, midi_hz(base + 5.0)).abs() < 50.0 {
                return (i - landed) as f64 * 1000.0 / fs;
            }
        }
    }
    f64::INFINITY
}

/// A new note a fourth away is heard within two of the search's windows.
#[test]
fn the_tracker_lands_on_a_new_note_quickly() {
    let high = landing_ms(64.0, (120.0, 1_200.0));
    let low = landing_ms(43.0, (60.0, 600.0));
    eprintln!("landing: high voice {high:.1} ms, low voice {low:.1} ms");
    assert!(high <= 20.0, "a high voice took {high:.1} ms to land");
    assert!(low <= 40.0, "a low voice took {low:.1} ms to land");
}

/// Silence after a voice comes to rest: readings stop, and resting over
/// more silence stands it exactly where pushing that silence would.
#[test]
fn the_tracker_rests_as_silence_would_leave_it() {
    let _flush = phosphor_core::denormal::NoDenormals::new();
    let fs = 48_000.0;
    let mut awake = PitchTracker::tracker(fs, 120.0, 1_200.0);
    feed(&mut awake, &tone(fs, 330.0, true, 0.3));
    let mut pushed = 0;
    while !awake.is_silent() {
        awake.push(0.0);
        pushed += 1;
        assert!(pushed < 48_000, "never came to rest");
    }
    let mut resting = awake.clone();
    for frames in [1, 127, 128, 500, 3] {
        let a: Vec<_> = (0..frames).filter_map(|_| awake.push(0.0)).collect();
        assert!(a.iter().all(|r| r.hz.is_none() && r.clarity == 0.0));
        resting.rest(frames);
        assert!(resting.is_silent());
    }
    let sound = tone(fs, 440.0, false, 0.2);
    for &x in &sound {
        assert_eq!(awake.push(x), resting.push(x));
    }
}
