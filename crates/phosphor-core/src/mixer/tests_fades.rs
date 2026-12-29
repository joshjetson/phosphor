//! The player's fades and crossfades on audio clips, through the whole
//! mixer: the curve heard is the curve stated, a crossfade keeps the law
//! its shape promises on the material it is for, and a crossfade reaches
//! into the audio the clips hide, sliding when one side has none.

use super::tests_audio::{mono, Rig, BEAT, BEAT_FRAMES, RATE};
use super::*;
use crate::clip::ClipAudio;
use crate::fade::{ClipFades, Fade, FadeShape};
use phosphor_plugin::sample::SamplePcm;

impl Rig {
    /// A clip of `pcm` from `start` for `length` ticks, heard from
    /// `source_start`, with `fades`.
    fn faded(&mut self, index: usize, start: i64, length: i64, pcm: &Arc<SamplePcm>, source_start: i64, fades: ClipFades) {
        self.tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: start, length_ticks: length }).unwrap();
        let mut audio = ClipAudio::plain(Arc::clone(pcm), source_start, 1.0);
        audio.fades = fades;
        self.tx.send(MixerCommand::SetClipAudio { track_id: 0, clip_index: index, audio: Some(audio) }).unwrap();
        self.mixer.apply_pending();
    }
}

fn fade_in(ticks: i64, shape: FadeShape) -> ClipFades {
    ClipFades { fade_in: Fade { ticks, shape }, ..ClipFades::NONE }
}

fn cross(ticks: i64, shape: FadeShape) -> ClipFades {
    ClipFades { cross: true, ..fade_in(ticks, shape) }
}

/// White noise from a seed, at about a third of full scale: two seeds are
/// two uncorrelated sounds.
fn noise(frames: usize, seed: u64) -> Arc<SamplePcm> {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    let data = (0..frames)
        .map(|_| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((state >> 33) as f32 / (1u64 << 31) as f32 - 0.5) * 0.6
        })
        .collect();
    mono(data, RATE as f32)
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / samples.len().max(1) as f64).sqrt()
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// A fade-in is heard as its shape says, frame for frame, past the few
/// milliseconds where the anti-click floor is quieter still.
#[test]
fn a_fade_in_and_a_fade_out_follow_their_curves() {
    for shape in FadeShape::ALL {
        let mut rig = Rig::new();
        let fades = ClipFades {
            fade_in: Fade { ticks: BEAT, shape },
            fade_out: Fade { ticks: BEAT, shape },
            cross: false,
        };
        rig.faded(0, 0, BEAT * 4, &mono(vec![0.5; BEAT_FRAMES * 5], RATE as f32), 0, fades);
        rig.transport.play();
        let out = rig.run(BEAT_FRAMES * 4 + 100, 333);
        let floor = 240; // 5 ms
        for i in (floor..BEAT_FRAMES).step_by(97) {
            let want = 0.5 * shape.rise(i as f32 / BEAT_FRAMES as f32);
            assert!((out[i] - want).abs() < 1e-4, "{} in at {i}: {} not {want}", shape.name(), out[i]);
            let j = BEAT_FRAMES * 3 + i;
            let want = 0.5 * shape.fall(i as f32 / BEAT_FRAMES as f32);
            assert!((out[j] - want).abs() < 1e-4 || i > BEAT_FRAMES - floor, "{} out at {j}: {} not {want}", shape.name(), out[j]);
        }
        assert_eq!(out[0], 0.0, "{} starts loud", shape.name());
        assert!((out[BEAT_FRAMES * 2] - 0.5).abs() < 1e-6, "the middle is not whole");
        assert!(out[BEAT_FRAMES * 4 - 1].abs() < 1e-3, "{} ends loud", shape.name());
    }
}

/// One recording cut in two and crossfaded on the cut: both sides play the
/// same sound at the same moment, so an equal-gain crossfade is the
/// recording itself, and equal power rises 3 dB at the middle — the law the
/// crossfade module states.
#[test]
fn the_same_take_crossing_itself_is_flat_on_equal_gain_and_bumps_on_equal_power() {
    let take = noise(BEAT_FRAMES * 6, 1);
    for (shape, want_middle_db) in [(FadeShape::Linear, 0.0), (FadeShape::SCurve, 0.0), (FadeShape::EqualPower, 3.01)] {
        let mut rig = Rig::new();
        rig.clip(0, 0, BEAT * 2, &take, 0);
        rig.faded(1, BEAT * 2, BEAT * 2, &take, (BEAT_FRAMES * 2) as i64, cross(BEAT, shape));
        rig.transport.play();
        let out = rig.run(BEAT_FRAMES * 4, 333);
        let seam = BEAT_FRAMES * 2;
        let middle = &out[seam - 480..seam + 480];
        let gain = rms(middle) / rms(&take.data[seam - 480..seam + 480]);
        assert!((db(gain) - want_middle_db).abs() < 0.1, "{}: {:.2} dB at the middle", shape.name(), db(gain));
        if want_middle_db == 0.0 {
            let span = BEAT_FRAMES..BEAT_FRAMES * 3;
            for (i, (heard, played)) in out[span.clone()].iter().zip(&take.data[span]).enumerate() {
                assert!((heard - played).abs() < 1e-5, "{} is not the take {i} frames in", shape.name());
            }
        }
    }
}

/// Two different sounds: equal power keeps the level all the way through,
/// equal gain dips 3 dB at the middle.
#[test]
fn different_sounds_hold_their_level_on_equal_power_and_dip_on_equal_gain() {
    let (a, b) = (noise(BEAT_FRAMES * 6, 7), noise(BEAT_FRAMES * 6, 99));
    for (shape, want_middle_db) in [(FadeShape::EqualPower, 0.0), (FadeShape::Linear, -3.01)] {
        let mut rig = Rig::new();
        rig.clip(0, 0, BEAT * 2, &a, 0);
        rig.faded(1, BEAT * 2, BEAT * 2, &b, (BEAT_FRAMES * 2) as i64, cross(BEAT, shape));
        rig.transport.play();
        let out = rig.run(BEAT_FRAMES * 4, 333);
        let steady = rms(&a.data[..BEAT_FRAMES]);
        // Window by window across the crossfade: a tenth of it each.
        let seam = BEAT_FRAMES * 2;
        let window = BEAT_FRAMES / 10;
        let mut worst = 0.0f64;
        for w in 0..10 {
            let at = seam - BEAT_FRAMES / 2 + w * window;
            let level = db(rms(&out[at..at + window]) / steady);
            worst = if level.abs() > worst.abs() { level } else { worst };
        }
        let middle = db(rms(&out[seam - 480..seam + 480]) / steady);
        assert!((middle - want_middle_db).abs() < 0.35, "{}: {middle:.2} dB at the middle", shape.name());
        if want_middle_db == 0.0 {
            assert!(worst.abs() < 0.35, "equal power strayed {worst:.2} dB");
        }
    }
}

/// The right clip has nothing hidden before its start — an import laid on
/// the timeline as it is — so the whole crossfade slides after the seam,
/// the left clip playing on into what it hides past its end.
#[test]
fn a_crossfade_slides_to_the_side_with_hidden_audio() {
    let (a, b) = (noise(BEAT_FRAMES * 6, 3), noise(BEAT_FRAMES * 6, 4));
    let mut rig = Rig::new();
    rig.clip(0, 0, BEAT * 2, &a, 0);
    rig.faded(1, BEAT * 2, BEAT * 2, &b, 0, cross(BEAT, FadeShape::EqualPower));
    rig.transport.play();
    let out = rig.run(BEAT_FRAMES * 4, 333);
    let seam = BEAT_FRAMES * 2;
    // Before the seam: the left clip alone, whole, its anti-click fade not
    // there because it plays on.
    for (heard, played) in out[seam - 2_000..seam].iter().zip(&a.data[seam - 2_000..seam]) {
        assert!((heard - played).abs() < 1e-5, "the left clip was touched before the seam");
    }
    // After it: both, by the curve, over a whole beat.
    for i in (seam + 300..seam + BEAT_FRAMES).step_by(53) {
        let x = (i - seam) as f32 / BEAT_FRAMES as f32;
        let want = a.data[i] * FadeShape::EqualPower.fall(x) + b.data[i - seam] * FadeShape::EqualPower.rise(x);
        assert!((out[i] - want).abs() < 1e-4, "at {i}: {} not {want}", out[i]);
    }
    let after = seam + BEAT_FRAMES;
    for (heard, played) in out[after..after + 2_000].iter().zip(&b.data[BEAT_FRAMES..BEAT_FRAMES + 2_000]) {
        assert!((heard - played).abs() < 1e-5, "the left clip is still heard after the crossfade");
    }
}

/// Neither side hides anything: no crossfade can be made, and the clip's
/// fade-in plays as a plain fade-in while the left clip ends on its
/// anti-click fade.
#[test]
fn a_crossfade_with_no_hidden_audio_is_a_plain_fade_in() {
    let (a, b) = (noise(BEAT_FRAMES * 2, 5), noise(BEAT_FRAMES * 2, 6));
    let mut rig = Rig::new();
    rig.clip(0, 0, BEAT * 2, &a, 0);
    rig.faded(1, BEAT * 2, BEAT * 2, &b, 0, cross(BEAT, FadeShape::Linear));
    rig.transport.play();
    let out = rig.run(BEAT_FRAMES * 4, 333);
    let seam = BEAT_FRAMES * 2;
    assert!(out[seam - 1].abs() < 0.01, "the left clip did not fade at its end");
    for i in (seam + 300..seam + BEAT_FRAMES).step_by(41) {
        let want = b.data[i - seam] * ((i - seam) as f32 / BEAT_FRAMES as f32);
        assert!((out[i] - want).abs() < 1e-4, "at {i}: {} not {want}", out[i]);
    }
}

/// What a crossfade sounds like does not depend on where the blocks fall,
/// and it is the same in a render as it is played — one engine, one
/// arithmetic, so the export of a song is what was heard.
#[test]
fn a_crossfade_is_the_same_at_any_block_size_and_allocates_nothing() {
    let (a, b) = (noise(BEAT_FRAMES * 6, 11), noise(BEAT_FRAMES * 6, 12));
    let render = |block: usize| {
        let mut rig = Rig::new();
        rig.clip(0, 0, BEAT * 2, &a, 0);
        rig.faded(1, BEAT * 2, BEAT * 2, &b, (BEAT_FRAMES / 3) as i64, cross(BEAT * 3 / 2, FadeShape::SCurve));
        rig.transport.play();
        let mut out = Vec::new();
        let allocations = crate::alloc_count::allocations_during(|| out = rig.run(BEAT_FRAMES * 4, block));
        (out, allocations)
    };
    let (big, _) = render(512);
    for block in [64, 333, 1024] {
        let (out, _) = render(block);
        for (i, (x, y)) in big.iter().zip(&out).enumerate() {
            assert!((x - y).abs() < 1e-6, "block {block} differs at {i}");
        }
    }
    // The only allocation the run makes is its own output.
    let mut rig = Rig::new();
    rig.clip(0, 0, BEAT * 2, &a, 0);
    rig.faded(1, BEAT * 2, BEAT * 2, &b, (BEAT_FRAMES / 3) as i64, cross(BEAT, FadeShape::EqualPower));
    rig.transport.play();
    let mut out = vec![0.0f32; 1024];
    let n = crate::alloc_count::allocations_during(|| {
        for _ in 0..100 {
            rig.mixer.process(&mut out, &[], &rig.transport);
            rig.transport.advance_on(512, RATE, rig.mixer.tempo_map());
        }
    });
    assert_eq!(n, 0, "fading allocated on the audio thread");
}

/// One audio clip on the rig's track: where it starts and for how long, in
/// ticks, what it plays from, and its fades.
#[derive(Clone)]
struct Piece {
    start: i64,
    length: i64,
    pcm: Arc<SamplePcm>,
    source_start: i64,
    fades: ClipFades,
}

impl Piece {
    /// Cut in two at song tick `at`, as the razor cuts a recording: the
    /// left keeps the start and its fade-in, the right plays on from where
    /// the left stops and keeps the fade-out. 120 bpm at 48 kHz: 25 frames
    /// a tick, so the right half's first frame is exact.
    fn cut(&self, at: i64) -> (Piece, Piece) {
        let mut left = Piece { length: at - self.start, ..self.clone() };
        left.fades.fade_out = Fade::default();
        let mut right = Piece { start: at, length: self.start + self.length - at, source_start: self.source_start + (at - self.start) * 25, ..self.clone() };
        right.fades.fade_in = Fade::default();
        right.fades.cross = false;
        (left, right)
    }
}

/// `pieces`, in order, played from the top for `frames`.
fn render(pieces: &[Piece], frames: usize) -> Vec<f32> {
    let mut rig = Rig::new();
    for (i, p) in pieces.iter().enumerate() {
        rig.faded(i, p.start, p.length, &p.pcm, p.source_start, p.fades);
    }
    rig.transport.play();
    rig.run(frames, 333)
}

/// The razor never changes the sound, fades and all: a cut inside a
/// fade-in, inside either side of a crossfade's reach, or inside a
/// fade-out leaves the two pieces playing exactly what the clip played —
/// the left piece keeps its fade whole, cut short at its new end, and the
/// right one carries on the curve from where the cut fell.
#[test]
fn a_cut_inside_a_fade_or_a_crossfade_changes_nothing() {
    let (a_take, b_take) = (noise(BEAT_FRAMES * 12, 41), noise(BEAT_FRAMES * 12, 42));
    let a = Piece {
        start: 0,
        length: 4 * BEAT,
        pcm: Arc::clone(&a_take),
        source_start: 0,
        fades: ClipFades { fade_in: Fade { ticks: 2 * BEAT, shape: FadeShape::Linear }, ..ClipFades::NONE },
    };
    let b = Piece {
        start: 4 * BEAT,
        length: 6 * BEAT,
        pcm: Arc::clone(&b_take),
        source_start: (4 * BEAT_FRAMES) as i64,
        fades: ClipFades {
            fade_in: Fade { ticks: 2 * BEAT, shape: FadeShape::EqualPower },
            fade_out: Fade { ticks: 3 * BEAT, shape: FadeShape::SCurve },
            cross: true,
        },
    };
    let frames = BEAT_FRAMES * 11;
    let whole = render(&[a.clone(), b.clone()], frames);
    // Inside the fade-in; inside the crossfade before its seam and after
    // it; inside the fade-out.
    for (which, at) in [(0, BEAT), (0, 4 * BEAT - BEAT / 4), (1, 4 * BEAT + BEAT / 2), (1, 9 * BEAT)] {
        let mut pieces = vec![a.clone(), b.clone()];
        let (left, right) = pieces[which].cut(at);
        pieces.splice(which..=which, [left, right]);
        let cut = render(&pieces, frames);
        for (i, (x, y)) in whole.iter().zip(&cut).enumerate() {
            assert!(x.to_bits() == y.to_bits(), "cut at {at}: {x} became {y} at frame {i}");
        }
    }
}

/// A crossfade longer than the clip beside it is heard no further than
/// that clip's run goes: with an eighth of a beat on one side and four
/// beats asked for, nothing sounds before the short clip starts or after it
/// ends — the crossfade slides onto the long side instead.
#[test]
fn a_crossfade_never_sounds_outside_both_clips() {
    let (long, short) = (noise(BEAT_FRAMES * 12, 51), noise(BEAT_FRAMES * 12, 52));
    let eighth = BEAT / 8;
    let four = ClipFades { fade_in: Fade { ticks: 4 * BEAT, shape: FadeShape::EqualPower }, cross: true, ..ClipFades::NONE };
    // A short clip, then a long one crossing into it: nothing before the
    // short one starts.
    let pieces = [
        Piece { start: 4 * BEAT - eighth, length: eighth, pcm: Arc::clone(&short), source_start: 0, fades: ClipFades::NONE },
        Piece { start: 4 * BEAT, length: 4 * BEAT, pcm: Arc::clone(&long), source_start: (4 * BEAT_FRAMES) as i64, fades: four },
    ];
    let out = render(&pieces, BEAT_FRAMES * 9);
    let starts = (4 * BEAT - eighth) as usize * 25;
    assert!(out[..starts].iter().all(|&s| s == 0.0), "the long clip sounds before the short one starts");
    assert!(out[starts..starts + 3_000].iter().any(|&s| s != 0.0));
    // A long clip, then a short one crossing into it: nothing after the
    // short one ends.
    let pieces = [
        Piece { start: 0, length: 4 * BEAT, pcm: Arc::clone(&long), source_start: 0, fades: ClipFades::NONE },
        Piece { start: 4 * BEAT, length: eighth, pcm: Arc::clone(&short), source_start: (4 * BEAT_FRAMES) as i64, fades: four },
    ];
    let out = render(&pieces, BEAT_FRAMES * 9);
    let ends = (4 * BEAT + eighth) as usize * 25;
    assert!(out[ends..].iter().all(|&s| s == 0.0), "the long clip rings past the short one's end");
    assert!(out[ends - 3_000..ends].iter().any(|&s| s != 0.0));
}

/// Five hundred razor pieces of one take — a comp — told their run, play
/// exactly what the uncut take plays, and the run's ends are read rather
/// than walked: a block asks the join test as often with 500 pieces as
/// with 50.
#[test]
fn a_long_run_of_pieces_plays_the_take_and_costs_the_same_as_a_short_one() {
    use super::audio_clips::JOINS_ASKED;
    use crate::clip::ClipRun;
    let take = noise(BEAT_FRAMES * 80, 61);
    let fades = ClipFades {
        fade_in: Fade { ticks: 2 * BEAT, shape: FadeShape::Linear },
        fade_out: Fade { ticks: 2 * BEAT, shape: FadeShape::SCurve },
        cross: false,
    };
    let whole = Piece { start: 0, length: 64 * BEAT, pcm: Arc::clone(&take), source_start: 0, fades };
    // Pieces of `piece` ticks, the run told to every one of them; a block
    // count of frames from `from`, and how many join tests they asked.
    let comp = |count: i64, from: usize| {
        let piece = 64 * BEAT / count;
        let mut pieces = Vec::new();
        let mut rest = whole.clone();
        for k in 1..count {
            let (left, right) = rest.cut(k * piece);
            pieces.push(left);
            rest = right;
        }
        pieces.push(rest);
        let mut rig = Rig::new();
        for (i, p) in pieces.iter().enumerate() {
            rig.faded(i, p.start, p.length, &p.pcm, p.source_start, p.fades);
        }
        let run = ClipRun { head: 0, tail: pieces.len() - 1, start: 0, end: 64 * BEAT };
        for clip_index in 0..pieces.len() {
            rig.tx.send(MixerCommand::SetClipRun { track_id: 0, clip_index, run: Some(run) }).unwrap();
        }
        rig.mixer.apply_pending();
        rig.transport.set_position(from as i64 / 25);
        rig.transport.play();
        let before = JOINS_ASKED.with(std::cell::Cell::get);
        let out = rig.run(BEAT_FRAMES * 2, 512);
        (out, JOINS_ASKED.with(std::cell::Cell::get) - before)
    };
    // From the top, through the fade-in, and at the end, through the
    // fade-out: as the uncut take.
    for from in [0, BEAT_FRAMES * 62] {
        let mut rig = Rig::new();
        rig.faded(0, whole.start, whole.length, &whole.pcm, whole.source_start, whole.fades);
        rig.transport.set_position(from as i64 / 25);
        rig.transport.play();
        let uncut = rig.run(BEAT_FRAMES * 2, 512);
        let (cut, _) = comp(500, from);
        for (i, (x, y)) in uncut.iter().zip(&cut).enumerate() {
            assert!(x.to_bits() == y.to_bits(), "from {from}: {x} became {y} at frame {i}");
        }
    }
    let (_, fifty) = comp(50, BEAT_FRAMES * 30);
    let (_, five_hundred) = comp(500, BEAT_FRAMES * 30);    // A block reaches a piece or two either way; the join test is asked
    // for those alone, never down the run.
    assert!(five_hundred <= fifty * 2 + 8, "500 pieces asked {five_hundred} join tests, 50 asked {fifty}");
}

/// Playing from the middle of a crossfade, or looping on its seam, never
/// clicks: the transport's own fades still apply on top of the curve.
#[test]
fn a_loop_seam_inside_a_crossfade_fades_rather_than_clicks() {
    let take = noise(BEAT_FRAMES * 6, 21);
    let mut rig = Rig::new();
    rig.clip(0, 0, BEAT * 2, &take, 0);
    rig.faded(1, BEAT * 2, BEAT * 2, &take, (BEAT_FRAMES * 2) as i64, cross(BEAT, FadeShape::Linear));
    // The loop starts on the seam: the right clip's reach before it is not
    // in the loop, and the wrap into it must be faded.
    rig.transport.set_loop_range(BEAT * 2, BEAT * 3);
    rig.transport.toggle_loop();
    rig.transport.set_position(BEAT * 2);
    rig.transport.play();
    let out = rig.run(BEAT_FRAMES * 3, 333);
    let jump = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let take_jump = take.data.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(jump <= take_jump + 1e-4, "a step of {jump} where the take never steps more than {take_jump}");
}
