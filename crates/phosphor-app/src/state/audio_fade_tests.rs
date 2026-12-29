use std::path::PathBuf;
use std::sync::Arc;

use phosphor_core::fade::{Fade, FadeShape};
use phosphor_core::project::TrackKind;
use phosphor_core::transport::Transport;
use phosphor_plugin::sample::SamplePcm;

use super::*;
use crate::state::{AudioClip, AudioTake};

const BEAT: i64 = Transport::PPQ;
/// A beat at 120 bpm, in frames at 48 kHz.
const BEAT_FRAMES: i64 = 24_000;

fn steady() -> TempoMap {
    TempoMap::constant(12_000)
}

fn pcm(beats: i64) -> Arc<SamplePcm> {
    Arc::new(SamplePcm { data: vec![0.5; (beats * BEAT_FRAMES) as usize], channels: 1, sample_rate: 48_000.0 })
}

/// A clip of `pcm` from beat `at` for `beats`, heard from `skip` frames in.
fn clip(pcm: &Arc<SamplePcm>, at: i64, beats: i64, skip: i64) -> Clip {
    let take = AudioTake { path: PathBuf::from("t.wav"), pcm: Some(Arc::clone(pcm)), skip };
    Clip::of_audio(at * BEAT, beats * BEAT, AudioClip::of_take(take))
}

fn crossed(mut c: Clip, ticks: i64) -> Clip {
    let a = c.audio.as_mut().unwrap();
    a.fades.cross = true;
    a.fades.fade_in = Fade { ticks, shape: FadeShape::EqualPower };
    c
}

#[test]
fn a_fade_out_a_neighbour_crosses_into_is_that_crossfade() {
    let take = pcm(8);
    let clips = vec![clip(&take, 0, 2, 0), crossed(clip(&take, 2, 2, 3 * BEAT_FRAMES), BEAT)];
    assert_eq!(slot(&clips, 0, FadeEnd::Out), FadeSlot { clip: 1, end: FadeEnd::In, cross: true });
    assert_eq!(slot(&clips, 1, FadeEnd::In), FadeSlot { clip: 1, end: FadeEnd::In, cross: true });
    assert_eq!(slot(&clips, 1, FadeEnd::Out), FadeSlot { clip: 1, end: FadeEnd::Out, cross: false });
    assert_eq!(fade_of(&clips, slot(&clips, 0, FadeEnd::Out)).ticks, BEAT);
    // As long as the audio hidden either side reaches: two beats of the
    // right one before the seam (the left clip starts there), two of the
    // left one after it (the right clip ends there).
    assert_eq!(longest(&clips, slot(&clips, 1, FadeEnd::In), &steady()), 4 * BEAT);
}

/// However much audio hides past the edges, a crossfade stops at the
/// longest.
#[test]
fn a_crossfade_is_never_longer_than_the_longest() {
    let take = pcm(64);
    let clips = vec![clip(&take, 0, 20, 0), crossed(clip(&take, 20, 20, 30 * BEAT_FRAMES), BEAT)];
    assert_eq!(longest(&clips, slot(&clips, 1, FadeEnd::In), &steady()), MAX_CROSS_TICKS);
}

/// A fade's length reads in bars and beats, a beat's part a fraction.
#[test]
fn a_fade_reads_in_bars_and_beats() {
    let map = steady();
    let fade = |ticks| Fade { ticks, shape: FadeShape::Linear };
    assert_eq!(words(FadeEnd::In, false, fade(7 * BEAT / 4), 0, &map), "fade in 1\u{be} beats \u{b7} 875 ms \u{b7} linear");
    assert_eq!(words(FadeEnd::In, false, fade(BEAT / 2), 0, &map), "fade in \u{bd} beat \u{b7} 250 ms \u{b7} linear");
    assert_eq!(words(FadeEnd::In, false, fade(9 * BEAT + BEAT / 2), 0, &map), "fade in 2 bars 1\u{bd} beats \u{b7} 4.8 s \u{b7} linear");
    assert!(!words(FadeEnd::In, false, fade(57 * BEAT / 8), 0, &map).contains("thirty"));
}

#[test]
fn a_plain_fade_has_the_room_the_other_end_leaves() {
    let take = pcm(8);
    let mut c = clip(&take, 0, 4, 0);
    c.audio.as_mut().unwrap().fades.fade_out = Fade { ticks: BEAT, ..Fade::default() };
    let clips = vec![c];
    assert_eq!(longest(&clips, slot(&clips, 0, FadeEnd::In), &steady()), 3 * BEAT);
    assert_eq!(longest(&clips, slot(&clips, 0, FadeEnd::Out), &steady()), 4 * BEAT);
}

/// Both clips hide two beats past the seam: a beat's crossfade sits
/// centred. The right one hiding nothing: it slides after the seam.
#[test]
fn a_crossfade_is_centred_with_room_and_slides_without() {
    let take = pcm(12);
    let clips = vec![clip(&take, 0, 2, 0), crossed(clip(&take, 2, 2, 4 * BEAT_FRAMES), BEAT)];
    assert_eq!(crossing_ticks(&clips, 1, &steady()), Some((BEAT / 2, BEAT / 2)));
    let clips = vec![clip(&take, 0, 2, 0), crossed(clip(&take, 2, 2, 0), BEAT)];
    assert_eq!(crossing_ticks(&clips, 1, &steady()), Some((0, BEAT)));
    // The screen draws it where the engine plays it.
    let (rise, _) = drawn(&clips, 1, &steady());
    assert_eq!(rise.map(|r| (r.from, r.to)), Some((2 * BEAT, 3 * BEAT)));
    let (_, fall) = drawn(&clips, 0, &steady());
    assert_eq!(fall.map(|r| (r.from, r.to, r.shape)), Some((2 * BEAT, 3 * BEAT, FadeShape::EqualPower)));
}

/// Cut inside its fade-in, the clip's one curve is drawn across both
/// pieces, each its own part: the left up to the cut, the right from it —
/// as the engine plays them.
#[test]
fn a_cut_fade_is_one_curve_drawn_in_two_parts() {
    let take = pcm(8);
    let mut whole = clip(&take, 0, 4, 0);
    whole.audio.as_mut().unwrap().fades.fade_in = Fade { ticks: 2 * BEAT, shape: FadeShape::Linear };
    let (left, right) = whole.cut_at(BEAT, &steady()).unwrap();
    let clips = vec![left, right];
    assert_eq!(run_ends(&clips, 1, &steady()), (0, 1), "the razor's pieces are not one run");
    let parts: Vec<_> = (0..2).map(|i| drawn(&clips, i, &steady()).0.map(|r| (r.from, r.to, r.lo, r.hi))).collect();
    assert_eq!(parts, vec![Some((0, 2 * BEAT, 0, BEAT)), Some((0, 2 * BEAT, BEAT, 2 * BEAT))]);
}

/// The engine's run table: the razor's three pieces of one take share a
/// run, ends and ticks; a clip of another take beside them is alone.
#[test]
fn the_run_table_names_each_pieces_run_and_leaves_a_clip_alone() {
    let take = pcm(8);
    let whole = clip(&take, 0, 6, 0);
    let (a, rest) = whole.cut_at(2 * BEAT, &steady()).unwrap();
    let (b, c) = rest.cut_at(4 * BEAT, &steady()).unwrap();
    let other = clip(&pcm(4), 6, 2, 0);
    let table = runs(&[a, b, c, other], &steady());
    let run = phosphor_core::clip::ClipRun { head: 0, tail: 2, start: 0, end: 6 * BEAT };
    assert_eq!(table, vec![Some(run), Some(run), Some(run), None]);
}

/// A crossfade beside a clip shorter than it reaches no further than that
/// clip: the screen's split stops where the engine's does.
#[test]
fn a_crossfade_stops_at_a_short_neighbours_edge() {
    let take = pcm(12);
    let clips = vec![clip(&pcm(2), 0, 1, 0), crossed(clip(&take, 1, 4, 4 * BEAT_FRAMES), 4 * BEAT)];
    let (before, after) = crossing_ticks(&clips, 1, &steady()).unwrap();
    assert!(before <= BEAT, "it reaches {before} ticks back past a one-beat clip");
    assert!(before + after <= 4 * BEAT + 1);
}

#[test]
fn a_crossfade_says_why_it_cannot_be() {
    let take = pcm(4);
    let map = steady();
    // Nothing before it.
    let clips = vec![clip(&take, 2, 2, 0)];
    assert_eq!(cross_refusal(&clips, 0, &map), Some("no clip ends where this one starts"));
    // The razor's two pieces of one take, untouched: already seamless.
    let clips = vec![clip(&take, 0, 2, 0), clip(&take, 2, 2, 2 * BEAT_FRAMES)];
    assert_eq!(cross_refusal(&clips, 1, &map), Some("these pieces already join seamlessly"));
    // Two whole files laid end to end: nothing hidden to cross with.
    let (a, b) = (pcm(2), pcm(2));
    let clips = vec![clip(&a, 0, 2, 0), clip(&b, 2, 2, 0)];
    assert_eq!(cross_refusal(&clips, 1, &map), Some("no audio past the edges \u{b7} trim a clip first"));
    // A file trimmed at its start crosses.
    let clips = vec![clip(&a, 0, 2, 0), clip(&pcm(4), 2, 2, BEAT_FRAMES)];
    assert_eq!(cross_refusal(&clips, 1, &map), None);
}

/// Pulled apart, a crossfade is the clip's own fade-in again, its length
/// kept, so a clip laid there later does not cross unasked.
#[test]
fn a_broken_join_settles_to_a_plain_fade_in() {
    let take = pcm(8);
    let mut track = TrackState::new("vox", 0, false, TrackKind::Audio, vec![clip(&take, 0, 2, 0), crossed(clip(&take, 2, 2, 3 * BEAT_FRAMES), BEAT)]);
    assert!(settle(&mut track).is_empty(), "an unbroken crossfade was settled");
    track.clips[1].start_tick += BEAT;
    assert_eq!(settle(&mut track), vec![1]);
    let fades = track.clips[1].audio.as_ref().unwrap().fades;
    assert!(!fades.cross);
    assert_eq!(fades.fade_in.ticks, BEAT);
}

#[test]
fn the_words_fit_the_smallest_screen() {
    let map = steady();
    let fade = Fade { ticks: 15 * BEAT / 8 + 7, shape: FadeShape::EqualPower };
    for (end, cross) in [(FadeEnd::In, false), (FadeEnd::Out, false), (FadeEnd::In, true)] {
        let w = words(end, cross, fade, 4 * BEAT, &map);
        assert!(w.chars().count() <= 60, "{w}");
    }
    assert_eq!(words(FadeEnd::In, false, Fade { ticks: BEAT, shape: FadeShape::Linear }, 0, &map), "fade in 1 beat \u{b7} 500 ms \u{b7} linear");
    assert_eq!(words(FadeEnd::Out, false, Fade::default(), 0, &map), "fade out off");
}
