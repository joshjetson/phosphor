use super::*;
use phosphor_core::fade::{Fade, FadeShape};
use phosphor_core::transport::Transport;
use phosphor_plugin::sample::SamplePcm;
use std::sync::Arc;

const BAR: i64 = Transport::PPQ * 4;
/// A bar at 120 bpm, at 48 kHz.
const BAR_FRAMES: usize = 96_000;

fn map() -> TempoMap {
    TempoMap::constant(12_000)
}

/// A take of `bars` bars, every sample `level`, named after it.
fn take(bars: usize, level: f32) -> AudioTake {
    AudioTake {
        path: format!("audio-{level}.wav").into(),
        pcm: Some(Arc::new(SamplePcm { data: vec![level; BAR_FRAMES * bars], channels: 1, sample_rate: 48_000.0 })),
        skip: 0,
    }
}

/// One clip of four bars holding three takes, the newest playing.
fn three_takes() -> Vec<Clip> {
    let mut audio = AudioClip::of_take(take(4, 0.1));
    audio.stack(take(4, 0.2), 0, 0, &map());
    audio.stack(take(4, 0.3), 0, 0, &map());
    let mut clip = Clip::of_audio(0, BAR * 4, audio);
    clip.number = 1;
    vec![clip]
}

fn plays(clips: &[Clip]) -> Vec<(i64, i64, usize)> {
    let comp = Comp::of(clips, 0, &map()).unwrap();
    comp.stretches(clips).into_iter().map(|s| (s.from, s.to, s.take)).collect()
}

#[test]
fn a_swipe_cuts_the_clip_and_the_stretch_plays_its_take_crossfaded() {
    let mut clips = three_takes();
    let comp = Comp::of(&clips, 0, &map()).unwrap();
    let comp = swipe(&mut clips, comp, BAR, BAR * 2, 0, &map()).unwrap();
    assert_eq!(comp, Comp { head: 0, tail: 2 });
    assert_eq!(plays(&clips), [(0, BAR, 2), (BAR, BAR * 2, 0), (BAR * 2, BAR * 4, 2)]);
    // Every piece is one comp, found from any of them.
    for i in 0..3 {
        assert_eq!(Comp::of(&clips, i, &map()), Some(comp));
    }
    // Both seams are short equal-power crossfades, centred.
    for i in [1, 2] {
        let f = clips[i].audio.as_ref().unwrap().fades;
        assert!(f.crosses(), "seam {i} was not crossfaded");
        assert_eq!(f.fade_in, Fade { ticks: seam_ticks(&map(), clips[i].start_tick), shape: FadeShape::EqualPower });
    }
    // Ten milliseconds at 120 bpm is about nineteen ticks.
    assert!((18..=20).contains(&seam_ticks(&map(), BAR)));
    assert_eq!(clips.iter().map(|c| c.number).collect::<Vec<_>>(), [1, 2, 3]);
    // Each piece hears its take from where the uncut clip did.
    let source = |i: usize| clips[i].audio.as_ref().unwrap().engine().unwrap().source_start;
    assert_eq!((source(0), source(1), source(2)), (0, BAR_FRAMES as i64, 2 * BAR_FRAMES as i64));
}

#[test]
fn swiping_the_take_back_joins_the_pieces_with_no_seam_left() {
    let mut clips = three_takes();
    let comp = Comp::of(&clips, 0, &map()).unwrap();
    let comp = swipe(&mut clips, comp, BAR, BAR * 2, 0, &map()).unwrap();
    let comp = swipe(&mut clips, comp, BAR, BAR * 2, 2, &map()).unwrap();
    assert_eq!(comp, Comp { head: 0, tail: 0 });
    assert_eq!(clips.len(), 1, "a take was left crossfading with itself");
    assert_eq!((clips[0].start_tick, clips[0].length_ticks), (0, BAR * 4));
    assert!(!clips[0].audio.as_ref().unwrap().fades.any(), "a seam's fade outlived the seam");
}

#[test]
fn a_reswipe_moves_only_the_boundaries_inside_it() {
    let mut clips = three_takes();
    let mut comp = Comp::of(&clips, 0, &map()).unwrap();
    comp = swipe(&mut clips, comp, BAR, BAR * 3, 0, &map()).unwrap();
    // Half of bar three to the second take: bar two stays the first's.
    comp = swipe(&mut clips, comp, BAR * 2 + BAR / 2, BAR * 4, 1, &map()).unwrap();
    assert_eq!(plays(&clips), [(0, BAR, 2), (BAR, BAR * 2 + BAR / 2, 0), (BAR * 2 + BAR / 2, BAR * 4, 1)]);
    assert_eq!(comp.tail, 2);
    // A swipe of a take over itself changes nothing.
    let before = clips.clone();
    swipe(&mut clips, comp, BAR, BAR * 2, 0, &map()).unwrap();
    assert_eq!(clips, before);
    // Out of the comp, or past the takes there are: refused.
    assert!(swipe(&mut clips, comp, BAR * 5, BAR * 6, 0, &map()).is_none());
    assert!(swipe(&mut clips, comp, 0, BAR, 3, &map()).is_none());
}

/// A razor cut the player made away from a swipe is theirs: the swipe
/// joins only the seams it made.
#[test]
fn a_swipe_leaves_the_players_own_razor_cut_elsewhere() {
    let mut clips = three_takes();
    let (left, right) = clips[0].cut_at(BAR * 3, &map()).unwrap();
    clips = vec![left, right];
    let comp = Comp::of(&clips, 0, &map()).unwrap();
    assert_eq!(comp, Comp { head: 0, tail: 1 }, "the cut pieces are not one comp");
    let comp = swipe(&mut clips, comp, 0, BAR, 0, &map()).unwrap();
    assert_eq!(plays(&clips), [(0, BAR, 0), (BAR, BAR * 3, 2), (BAR * 3, BAR * 4, 2)], "the player's cut was joined");
    assert_eq!(comp.tail, 2);
    assert!(!clips[2].audio.as_ref().unwrap().fades.any(), "the player's cut was given a crossfade");
}

#[test]
fn a_crossfade_the_player_shaped_survives_the_next_swipe() {
    let mut clips = three_takes();
    let mut comp = Comp::of(&clips, 0, &map()).unwrap();
    comp = swipe(&mut clips, comp, BAR, BAR * 2, 0, &map()).unwrap();
    let theirs = Fade { ticks: Transport::PPQ / 2, shape: FadeShape::SCurve };
    clips[1].audio.as_mut().unwrap().fades.fade_in = theirs;
    swipe(&mut clips, comp, BAR * 3, BAR * 4, 1, &map()).unwrap();
    assert_eq!(clips[1].audio.as_ref().unwrap().fades.fade_in, theirs);
}

#[test]
fn a_clip_cut_from_another_stack_is_no_piece_of_the_comp() {
    let mut clips = three_takes();
    let mut other = AudioClip::of_take(take(1, 0.9));
    other.stack(take(1, 0.8), 0, 0, &map());
    clips.push(Clip::of_audio(BAR * 4, BAR, other));
    assert_eq!(Comp::of(&clips, 0, &map()), Some(Comp { head: 0, tail: 0 }));
    assert_eq!(Comp::of(&clips, 1, &map()), Some(Comp { head: 1, tail: 1 }));
    // A piece moved away from its sibling is a clip of its own.
    let mut clips = three_takes();
    let comp = Comp::of(&clips, 0, &map()).unwrap();
    swipe(&mut clips, comp, BAR, BAR * 2, 0, &map()).unwrap();
    clips[2].start_tick += BAR;
    assert_eq!(Comp::of(&clips, 1, &map()), Some(Comp { head: 0, tail: 1 }));
}

#[test]
fn deleting_a_take_lets_its_stretches_fall_to_the_newest_left() {
    let mut clips = three_takes();
    let mut comp = Comp::of(&clips, 0, &map()).unwrap();
    comp = swipe(&mut clips, comp, BAR, BAR * 2, 0, &map()).unwrap();
    comp = swipe(&mut clips, comp, BAR * 2, BAR * 3, 1, &map()).unwrap();
    // Take 3 (index 2) goes: its stretches play take 2 now, and the stack
    // is two on every piece.
    let comp = delete_take(&mut clips, comp, 2, &map()).unwrap();
    assert_eq!(plays(&clips), [(0, BAR, 1), (BAR, BAR * 2, 0), (BAR * 2, BAR * 4, 1)]);
    assert!(clips.iter().all(|c| c.audio.as_ref().unwrap().takes.len() == 2));
    // The last take is never taken.
    let comp = delete_take(&mut clips, comp, 0, &map()).unwrap();
    assert_eq!(clips.len(), 1);
    assert!(delete_take(&mut clips, comp, 0, &map()).is_none());
}

#[test]
fn a_take_stacked_on_a_comp_joins_every_piece_alike() {
    let mut clips = three_takes();
    let comp = Comp::of(&clips, 0, &map()).unwrap();
    let comp = swipe(&mut clips, comp, BAR, BAR * 2, 0, &map()).unwrap();
    // A take a bar long, recorded from bar two.
    let at = stack(&mut clips, comp, take(1, 0.4), BAR, &map());
    assert_eq!(at, 3);
    assert_eq!(Comp::of(&clips, 0, &map()), Some(comp), "the stacked take split the comp");
    let comp = swipe(&mut clips, comp, BAR, BAR * 2, 3, &map()).unwrap();
    // It is heard from its own first frame at bar two.
    let piece = &clips[1];
    assert_eq!(piece.start_tick, BAR);
    assert_eq!(piece.audio.as_ref().unwrap().engine().unwrap().source_start, 0);
    assert_eq!(comp.tail, 2);
}

#[test]
fn growing_a_comp_keeps_each_take_where_it_was_heard() {
    let mut clips = three_takes();
    let comp = Comp::of(&clips, 0, &map()).unwrap();
    // A take from a bar before the clip, to a bar after it.
    let mut long = take(6, 0.5);
    long.skip = 0;
    grow(&mut clips, comp, -BAR, BAR * 5, &map());
    let at = stack(&mut clips, comp, long, -BAR, &map());
    let comp = swipe(&mut clips, comp, -BAR, BAR * 5, at, &map()).unwrap();
    assert_eq!((clips[0].start_tick, clips[0].length_ticks), (-BAR, BAR * 6));
    let audio = clips[0].audio.as_ref().unwrap();
    assert_eq!(audio.engine().unwrap().source_start, 0, "the new take is not heard from its first frame");
    let old = AudioClip { active: 2, ..audio.clone() };
    assert_eq!(old.engine().unwrap().source_start, -(BAR_FRAMES as i64), "the old take moved");
    assert_eq!(comp, Comp { head: 0, tail: 0 });
}

#[test]
fn folding_two_clips_keeps_what_each_stretch_played() {
    // Two clips a bar apart, each its own take; quieter the second.
    let mut first = Clip::of_audio(0, BAR, AudioClip::of_take(take(1, 0.1)));
    first.number = 1;
    let mut second_audio = AudioClip::of_take(take(1, 0.2));
    second_audio.gain = 0.5;
    let mut second = Clip::of_audio(BAR * 2, BAR, second_audio);
    second.number = 2;
    let mut clips = vec![first, second];
    let comps = [Comp { head: 0, tail: 0 }, Comp { head: 1, tail: 1 }];
    let comp = fold(&mut clips, &comps, &map()).unwrap();
    assert_eq!(comp.start(&clips), 0);
    assert_eq!(comp.end(&clips), BAR * 3);
    assert_eq!(comp.takes(&clips).len(), 2);
    let s = comp.stretches(&clips);
    // The first bar and the gap play the first take; the third bar the
    // second, from its own first frame and as quietly as it was.
    assert_eq!(s.iter().map(|s| (s.from, s.to, s.take)).collect::<Vec<_>>(), [(0, BAR * 2, 0), (BAR * 2, BAR * 3, 1)]);
    let last = clips[comp.tail].audio.as_ref().unwrap();
    assert_eq!(last.engine().unwrap().source_start, 0);
    assert_eq!(last.gain, 0.5);
    assert_eq!(clips.iter().map(|c| c.number).collect::<Vec<_>>(), [1, 2]);
}
