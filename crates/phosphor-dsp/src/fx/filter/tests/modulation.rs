//! What moves the cutoff: the LFO on the song's beat, the stereo phase,
//! and the follower hearing the track or the key.

use super::*;

/// A synced LFO is seated on the song: a quarter-note cycle is back at the
/// top of its cycle on every beat, however the blocks fall, and the corner
/// is where the shape says.
#[test]
fn a_synced_lfo_lands_on_the_beat() {
    let quarter = crate::wavetable::lfo::DIVISIONS.iter().position(|d| d.0 == "1/4").unwrap() as f32;
    let mut f = filter(&[(PARAM_CUTOFF, 1_000.0), (PARAM_LFO_AMOUNT, 2.0), (PARAM_SYNC, 1.0), (PARAM_DIVISION, quarter)]);
    // 120 BPM: a beat is 24 000 frames. Start a third of the way into
    // bar two, in odd blocks.
    let start = 100_000;
    let n = 24_000 * 4 - (start % 24_000);
    let input = vec![0.0f32; n];
    render_at(&mut f, &input, 333, |at| playing(120.0, start + at), None);
    let phase = f.reading().lfo_phase;
    assert!(phase < 1.0e-6 || phase > 1.0 - 1.0e-6, "the cycle is at {phase} on the beat");
}

/// **The LFO is the song's across a loop and a jump.** A two-bar loop
/// (beats 4 to 8 at 120 BPM) played three times round: every pass after
/// the first sounds as the second does, and as a render started cold at
/// the loop's start does once its filters have filled. A jump into the
/// middle of the song lands the LFO where playing through got it. Synced
/// and free, smooth and stepped, since a free 0.7 Hz cycle does not fit
/// the loop and must be put back on the song at the wrap.
#[test]
fn the_lfo_keeps_the_song_across_loops_and_jumps() {
    let quarter = crate::wavetable::lfo::DIVISIONS.iter().position(|d| d.0 == "1/4").unwrap() as f32;
    let (start, length) = (4 * 24_000, 4 * 24_000);
    let tone = sine(330.0, 0.3, length);
    for wave in 0..WAVES.len() as u8 {
        for synced in [true, false] {
            let settings = [
                (PARAM_CUTOFF, 800.0),
                (PARAM_LFO_AMOUNT, 3.0),
                (PARAM_WAVE, f32::from(wave)),
                (PARAM_SYNC, if synced { 1.0 } else { 0.0 }),
                (PARAM_DIVISION, quarter),
                (PARAM_RATE, 0.7),
            ];
            let mut looped = filter(&settings);
            let passes: Vec<Vec<f32>> = (0..3).map(|_| render_at(&mut looped, &tone, 500, |at| playing(120.0, start + at), None)).collect();
            let cold = render_at(&mut filter(&settings), &tone, 500, |at| playing(120.0, start + at), None);
            // Once the LFO's slew and the filter's ring have settled from
            // the wrap: 50 ms.
            let settled = 2_400;
            let apart = |a: &[f32], b: &[f32]| a[settled..].iter().zip(&b[settled..]).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
            assert!(apart(&passes[1], &passes[2]) < 1.0e-6, "wave {wave}, synced {synced}: pass three is not pass two");
            assert!(apart(&passes[2], &cold) < 1.0e-4, "wave {wave}, synced {synced}: a pass is not the cold render, {}", apart(&passes[2], &cold));

            let mut through = filter(&settings);
            render_at(&mut through, &vec![0.0; 7 * 24_000], 500, |at| playing(120.0, at), None);
            let mut jumped = filter(&settings);
            render_at(&mut jumped, &vec![0.0; 500], 500, |at| playing(120.0, at), None);
            render_at(&mut jumped, &vec![0.0; 24_000], 500, |at| playing(120.0, 6 * 24_000 + at), None);
            let (a, b) = (through.reading().lfo_phase, jumped.reading().lfo_phase);
            assert!((a - b).abs() < 1.0e-9, "wave {wave}, synced {synced}: jumped to {b}, played through to {a}");
        }
    }
}

/// The right channel lags the left by the phase knob: at 180° a sine LFO
/// opens one side as it closes the other.
#[test]
fn the_phase_knob_spreads_the_channels() {
    let mut f = filter(&[(PARAM_CUTOFF, 1_000.0), (PARAM_LFO_AMOUNT, 3.0), (PARAM_RATE, 2.0), (PARAM_PHASE, 180.0)]);
    let tone = sine(2_000.0, 0.3, FS as usize);
    let (mut l, mut r) = (tone.clone(), tone.clone());
    // A quarter cycle of a 2 Hz LFO in: the left at its top, the right at
    // its bottom.
    let quarter = (FS / 8.0) as usize;
    f.process(&mut l[..quarter], &mut r[..quarter], &TransportInfo::default(), None);
    let mut l2 = tone[..2_400].to_vec();
    let mut r2 = l2.clone();
    f.process(&mut l2, &mut r2, &TransportInfo::default(), None);
    let (left, right) = (crate::testkit::rms(&l2[1_200..]), crate::testkit::rms(&r2[1_200..]));
    println!("phase 180: left {:.1} dB, right {:.1} dB", db(left), db(right));
    assert!(left > right * 4.0, "the left {left} is not open while the right {right} is shut");
}

/// The follower opens the filter on what it hears: the track itself with
/// no key, and the key — not the track — with one.
#[test]
fn the_follower_hears_the_key_when_there_is_one() {
    let settings = [(PARAM_CUTOFF, 100.0), (PARAM_ENV_AMOUNT, 6.0), (PARAM_ATTACK, 1.0), (PARAM_RELEASE, 100.0)];
    let quiet = vec![0.0f32; 4_800];
    let loud = vec![0.9f32; 4_800];
    let corner = |key: Option<&[f32]>, input: &[f32]| {
        let mut f = filter(&settings);
        render_at(&mut f, input, 256, |_| TransportInfo::default(), key);
        f.reading().cutoff_hz
    };
    let shut = corner(None, &quiet);
    let opened_by_itself = corner(None, &loud);
    let opened_by_key = corner(Some(&loud), &quiet);
    let key_quiet = corner(Some(&quiet), &loud);
    println!("shut {shut:.0} Hz, by itself {opened_by_itself:.0} Hz, by the key {opened_by_key:.0} Hz, key quiet {key_quiet:.0} Hz");
    assert!((shut - 100.0).abs() < 1.0);
    assert!(opened_by_itself > 5_000.0 && opened_by_key > 5_000.0);
    assert!((key_quiet - 100.0).abs() < 1.0, "with a key the track's own level moved it");
}
