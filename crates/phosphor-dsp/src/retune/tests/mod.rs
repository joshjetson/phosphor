//! The take editor measured on the synthetic singers: how well it hears a
//! take's notes, how exactly it sings them again moved, and that it leaves
//! everything else alone.

use phosphor_plugin::sample::SamplePcm;

use super::*;
use crate::sung::{melody, sing, Note, Sung, Voice, CLEAN};

mod measure;

const FS: f64 = 48_000.0;

fn pcm(sung: &Sung) -> SamplePcm {
    SamplePcm { data: sung.x.clone(), channels: 1, sample_rate: FS as f32 }
}

fn heard(sung: &Sung) -> Analysis {
    analyse(&pcm(sung), &mut |_| true).expect("the analysis stopped")
}

/// The voices: a man from C3 and a woman from E4, clean, breathy and
/// rough, and a bass from E2 clean.
fn voices() -> Vec<(&'static str, f64, Voice)> {
    let breathy = Voice { breath: 0.3, ..CLEAN };
    let rough = Voice { rough: 0.15, jitter: 0.01, ..CLEAN };
    vec![
        ("bass E2 clean", 40.0, Voice { formants: 0.85, ..CLEAN }),
        ("male C3 clean", 48.0, CLEAN),
        ("male C3 breathy", 48.0, breathy),
        ("male C3 rough", 48.0, rough),
        ("female E4 clean", 64.0, Voice { formants: 1.2, ..CLEAN }),
        ("female E4 breathy", 64.0, Voice { formants: 1.2, ..breathy }),
    ]
}

/// **The contour:** on every hop sung, the pitch within a semitone of the
/// pitch meant on 99 % of them, the median within a few cents.
#[test]
fn the_contour_follows_every_voice() {
    for (i, (name, base, voice)) in voices().into_iter().enumerate() {
        let sung = sing(&melody(base), voice, FS, 21 + i as u64);
        let clock = std::time::Instant::now();
        let a = heard(&sung);
        let work = 100.0 * clock.elapsed().as_secs_f64() / (sung.x.len() as f64 / FS);
        let s = measure::contour(&a.contour, &sung);
        eprintln!(
            "{name:18} contour: gross {:.2} %  octave {:.2} %  median {:.1} c  recall {:.1} %  work {work:.1} % of the take",
            s.gross, s.octave, s.median, s.recall
        );
        assert!(!a.chords, "{name} was heard as chords");
        assert!(s.gross <= 1.0, "{name}: {:.2} % of hops more than a semitone off", s.gross);
        // A rough voice's periods wander 1 % (17 c) one to the next: the
        // contour hears what was sung, period by period.
        let most = if name.ends_with("rough") { 10.0 } else { 5.0 };
        assert!(s.median <= most, "{name}: median {:.1} c", s.median);
        assert!(s.recall >= 95.0, "{name}: heard {:.1} % of the voiced hops", s.recall);
    }
}

/// **The notes:** every one of the twelve found, none extra, each note's
/// centre within 5 c of the pitch it was sung round; its start and end
/// within a few tens of milliseconds (a glide's note starts halfway
/// through the glide, where its pitch settles).
#[test]
fn the_notes_are_the_notes_sung() {
    for (i, (name, base, voice)) in voices().into_iter().enumerate() {
        let notes = melody(base);
        let sung = sing(&notes, voice, FS, 21 + i as u64);
        let a = heard(&sung);
        let s = measure::notes(&a.notes, &notes, &sung);
        eprintln!(
            "{name:18} notes: found {}/{} extra {}  centre |c| mean {:.1} max {:.1}  onset ms mean {:.1} max {:.1}  end ms mean {:.1} max {:.1}",
            s.matched, notes.len(), s.extra, s.centre_mean, s.centre_max, s.onset_mean, s.onset_max, s.end_mean, s.end_max
        );
        assert_eq!((s.matched, s.extra), (notes.len(), 0), "{name}: {:?}", a.notes);
        // The rough voice's 17 c from period to period, again.
        let most = if name.ends_with("rough") { 10.0 } else { 5.0 };
        assert!(s.centre_max <= most, "{name}: a centre {:.1} c off", s.centre_max);
        assert!(s.onset_max <= 70.0 && s.end_max <= 70.0, "{name}: an edge {:.0}/{:.0} ms off", s.onset_max, s.end_max);
    }
}

/// Takes of held chords — a triad, the triad over its root an octave down,
/// a power chord, a seventh — are said to be chords and have no notes. (A
/// voice is never: see the contour's test.)
#[test]
fn chords_are_told_from_a_voice() {
    for chord in [&[60.0, 64.0, 67.0][..], &[48.0, 60.0, 64.0, 67.0], &[48.0, 55.0], &[57.0, 60.0, 64.0, 67.0]] {
        let hz: Vec<f64> = chord.iter().map(|&m| crate::sung::midi_hz(m)).collect();
        let x: Vec<f32> = (0..(FS * 2.0) as usize)
            .map(|n| {
                let t = n as f64 / FS;
                let saw = |f: f64| (1..=12).map(|k| (std::f64::consts::TAU * f * k as f64 * t).sin() / k as f64).sum::<f64>();
                (hz.iter().map(|&f| saw(f)).sum::<f64>() * 0.1) as f32
            })
            .collect();
        let a = analyse(&SamplePcm { data: x, channels: 1, sample_rate: FS as f32 }, &mut |_| true).unwrap();
        assert!(a.chords && a.notes.is_empty(), "the chord {chord:?} was heard as a voice of {} notes", a.notes.len());
    }
}

/// Stopping the analysis part-way answers nothing.
#[test]
fn an_analysis_stops_when_asked() {
    let sung = sing(&melody(48.0), CLEAN, FS, 3);
    let mut calls = 0;
    assert!(analyse(&pcm(&sung), &mut |_| {
        calls += 1;
        calls < 3
    })
    .is_none());
}

/// Every detected note of `a` moved by `cents`, drift and formant as given.
fn all_moved(a: &Analysis, cents: f64, formant: bool) -> Vec<Edit> {
    a.notes.iter().map(|n| Edit { start: n.start, end: n.end, centre: n.centre, cents, drift: 1.0, formant }).collect()
}

/// **No edit, no change:** a take rendered with no edits — or with every
/// note at its own pitch — is the take, to the bit.
#[test]
fn a_take_with_nothing_moved_renders_to_itself() {
    let sung = sing(&melody(48.0)[..4], CLEAN, FS, 5);
    let a = heard(&sung);
    let take = pcm(&sung);
    assert_eq!(render(&take, &a, &[], &mut |_| true).unwrap().data, take.data);
    assert_eq!(render(&take, &a, &all_moved(&a, 0.0, true), &mut |_| true).unwrap().data, take.data);
}

/// One note moved: every frame further than a margin from it is the take's
/// own, and the note's new pitch is what was asked.
#[test]
fn one_note_moved_touches_only_that_note() {
    let sung = sing(&melody(48.0)[..6], CLEAN, FS, 5);
    let a = heard(&sung);
    let take = pcm(&sung);
    let third = a.notes[2];
    let edit = Edit { cents: 300.0, ..all_moved(&a, 0.0, true)[2] };
    let out = render(&take, &a, &[edit], &mut |_| true).unwrap();
    let reach = ((render::MARGIN_S + render::EDGE_S) * FS) as u64 + spectral::FRAME as u64 + 512;
    for (f, (&y, &x)) in out.data.iter().zip(&take.data).enumerate() {
        let f = f as u64;
        if f + reach < third.start || f > third.end + reach {
            assert_eq!(y, x, "frame {f} moved, far from the note at {}..{}", third.start, third.end);
        }
    }
    let again = heard(&Sung { x: out.data.clone(), f0: sung.f0.clone() });
    let moved = again.notes.iter().find(|n| n.start < third.end && n.end > third.start).expect("the moved note was lost");
    let off = (moved.centre - third.centre - 3.0) * 100.0;
    eprintln!("one note +3 st: {off:+.1} c");
    assert!(off.abs() <= 5.0, "the note landed {off:+.1} c from where it was sent");
}

/// Flattening a note's drift takes its vibrato out: what is left of it,
/// measured as the pitch's spread round the centre over the note's body.
#[test]
fn flattening_a_note_takes_its_vibrato_out() {
    let notes = melody(48.0);
    let sung = sing(&notes[..7], CLEAN, FS, 9);
    let a = heard(&sung);
    // The long sixth note, sung with a 70 c vibrato.
    let sixth = *a.notes.iter().max_by_key(|n| n.end - n.start).unwrap();
    let edit = Edit { start: sixth.start, end: sixth.end, centre: sixth.centre, cents: 0.0, drift: 0.0, formant: true };
    let out = render(&pcm(&sung), &a, &[edit], &mut |_| true).unwrap();
    let again = analyse(&out, &mut |_| true).unwrap();
    let before = measure::spread(&a.contour, sixth);
    let after = measure::spread(&again.contour, sixth);
    eprintln!("vibrato: spread {before:.1} c before, {after:.1} c flattened ({:.0} % left)", 100.0 * after / before);
    // What is left is the voice's own jitter, 0.4 % (7 c) period to
    // period, which no flattening of the pitch curve touches.
    assert!(after <= 10.0, "flattened, the spread went from {before:.1} c to {after:.1} c");
}

/// **Moved notes, each engine:** every note moved ±1, ±3, ±7 and ±12
/// semitones, formants kept by the grains and by the vocoder, and moved by
/// the grains. Judged by the pitch the moved take is heard at (cents off
/// what was asked, the median over its notes), by how far its spectral
/// envelope is from the same voice *sung* at the new pitch (dB, the plan's
/// measure), and by the time each takes. The numbers decide [`Engine`].
#[test]
fn notes_moved_land_in_tune_with_their_formants_kept() {
    let mut wrong = Vec::new();
    let mut spent = [0.0f64; 3];
    for (name, base, formants) in [("male C3", 48.0, 1.0), ("female E4", 64.0, 1.2)] {
        let notes: Vec<Note> = melody(base)[..6].to_vec();
        let voice = Voice { formants, ..CLEAN };
        let sung = sing(&notes, voice, FS, 13);
        let a = heard(&sung);
        for semis in [-12.0, -7.0, -3.0, -1.0, 1.0, 3.0, 7.0, 12.0] {
            let wanted: Vec<Note> = notes.iter().map(|n| Note { midi: n.midi + semis, ..*n }).collect();
            let ideal = sing(&wanted, voice, FS, 13);
            let mut line = format!("{name:9} {semis:+5.0} st:");
            for (i, (label, engine, formant)) in
                [("grains kept", Engine::Grains, true), ("vocoder kept", Engine::Spectral, true), ("grains moved", Engine::Grains, false)].into_iter().enumerate()
            {
                let clock = std::time::Instant::now();
                let out = measure::render_with(&pcm(&sung), &a, &all_moved(&a, semis * 100.0, formant), engine);
                spent[i] += clock.elapsed().as_secs_f64() / (sung.x.len() as f64 / FS);
                let off = measure::landed(&out, &a, semis);
                let env = measure::envelope_distance(&out.data, &ideal.x, &sung.f0);
                line += &format!("  {label} {off:5.1} c {env:5.2} dB");
                // In tune, every engine, every distance.
                if off > 5.0 {
                    wrong.push(format!("{name} {semis:+} st {label}: {off:.1} c off"));
                }
                // The voice's engine keeps its formants.
                if formant && engine == Engine::for_take(false) && env > 2.5 {
                    wrong.push(format!("{name} {semis:+} st {label}: envelope {env:.2} dB from the voice sung there"));
                }
            }
            eprintln!("{line}");
        }
    }
    let share = |s: f64| 100.0 * s / 16.0;
    eprintln!("work, % of the take's length: grains {:.2}  vocoder {:.2}  grains moving formants {:.2}", share(spent[0]), share(spent[1]), share(spent[2]));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// **No clicks:** round every edited note's edges, the output's sharpest
/// corner is no sharper than the take's own sharpest.
#[test]
fn edits_leave_no_clicks_at_their_edges() {
    let sung = sing(&melody(48.0)[..8], CLEAN, FS, 17);
    let a = heard(&sung);
    let edits: Vec<Edit> = all_moved(&a, 0.0, true)
        .into_iter()
        .enumerate()
        .map(|(i, e)| Edit { cents: [300.0, -200.0, 700.0, -1200.0, 100.0, 0.0, 500.0, -300.0][i % 8], drift: if i % 3 == 0 { 0.0 } else { 1.0 }, ..e })
        .collect();
    let out = render(&pcm(&sung), &a, &edits, &mut |_| true).unwrap();
    let corner = |x: &[f32]| x.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max);
    let (take, made) = (corner(&sung.x), corner(&out.data));
    eprintln!("sharpest corner: take {take:.4}, edited {made:.4}");
    assert!(made <= take * 1.25, "an edit's edge is sharper ({made:.4}) than anything sung ({take:.4})");
    assert!(out.data.iter().all(|v| v.is_finite() && v.abs() < 1.0));
}

/// The same take and edits give the same render, every time.
#[test]
fn a_render_is_a_function_of_its_take_and_edits() {
    let sung = sing(&melody(64.0)[..5], Voice { formants: 1.2, ..CLEAN }, FS, 19);
    let a = heard(&sung);
    let edits = all_moved(&a, 900.0, true);
    let one = render(&pcm(&sung), &a, &edits, &mut |_| true).unwrap();
    let two = render(&pcm(&sung), &a, &edits, &mut |_| true).unwrap();
    assert_eq!(one.data, two.data);
}
