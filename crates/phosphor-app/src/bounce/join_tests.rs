//! Recordings joined (`g` on the lanes): one new recording of what the
//! clips play, which the song then plays exactly as it played them.

use super::*;
use crate::state::{initial_tracks, FxInstance, FxType};
use phosphor_core::fade::{ClipFades, Fade, FadeShape};

const RATE: u32 = 48_000;
const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

fn map() -> Arc<TempoMap> {
    Arc::new(TempoMap::constant(12_000))
}

fn render_all(tracks: Vec<TrackState>, end: i64) -> Vec<f32> {
    let song = Song { tracks, tempo: map(), chords: Arc::default() };
    let mut out = Vec::new();
    render::render(&song, Span { start: 0, end, tail: false }, RATE, 1, &Progress::default(), |block| {
        out.extend_from_slice(block);
        Ok(())
    })
    .expect("the render finishes");
    out
}

/// A tone, `seconds` long, mono.
fn tone(hz: f32, seconds: f32) -> Arc<SamplePcm> {
    let n = (seconds * RATE as f32) as usize;
    let data = (0..n).map(|i| 0.5 * (i as f32 * hz * std::f32::consts::TAU / RATE as f32).sin()).collect();
    Arc::new(SamplePcm { data, channels: 1, sample_rate: RATE as f32 })
}

/// An audio track through a utility, faded down and panned (an effect with
/// no memory: a delay would echo the outer edges' 5 ms difference on into
/// the bars after, as a send would): two recordings
/// a bar of silence apart, the first at half gain fading out over a beat
/// and starting half a second into its take, the second fading in.
fn song() -> Vec<TrackState> {
    let take = |pcm: Arc<SamplePcm>, skip: i64| AudioTake { path: "take.wav".into(), pcm: Some(pcm), skip };
    let mut first = AudioClip::of_take(take(tone(220.0, 4.0), RATE as i64 / 2));
    first.gain = 0.5;
    first.fades = ClipFades { fade_out: Fade { ticks: BAR / 4, shape: FadeShape::Linear }, ..ClipFades::NONE };
    let mut second = AudioClip::of_take(take(tone(330.0, 4.0), 0));
    second.fades = ClipFades { fade_in: Fade { ticks: BAR / 8, shape: FadeShape::EqualPower }, ..ClipFades::NONE };
    let mut vox = TrackState::new("vox", 1, false, TrackKind::Audio, vec![Clip::of_audio(0, BAR, first), Clip::of_audio(2 * BAR, BAR, second)]);
    vox.mixer_id = Some(0);
    vox.fx_chain = vec![FxInstance::new(FxType::Utility, crate::fx::default_params(FxType::Utility))];
    vox.volume = 0.7;
    vox.pan = 0.25;
    let mut tracks = vec![vox];
    tracks.extend(initial_tracks());
    tracks
}

/// The join's promise: the new recording, in one clip from the first
/// clip's start to the second's end, plays what the two played — gain,
/// fades and the silence between printed in, the utility and the strip still
/// playing on it live — to within 1e-5 of full scale, but for the 5 ms
/// anti-click fade at the clip's two outer edges, which the join's clip
/// has of its own over the one printed there.
#[test]
fn joined_recordings_play_what_the_clips_played() {
    let dir = std::env::temp_dir().join(format!("phosphor-join-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let session = dir.join("song.phos");
    let tracks = song();
    let job = Job::new_for(&tracks, 0, Some(&[0, 1]), (&map(), &Arc::default()), RATE, &session, Purpose::Join).unwrap();
    let clips = job.run(&Progress::default()).unwrap();
    assert_eq!(clips.len(), 1, "a join is one clip");
    assert_eq!((clips[0].start_tick, clips[0].length_ticks), (0, 3 * BAR), "the clip runs from the first start to the last end");
    let audio = clips[0].audio.as_ref().unwrap();
    assert_eq!((audio.gain, audio.fades, audio.takes.len()), (1.0, ClipFades::NONE, 1), "gain and fades are in the sound now");
    assert!(dir.join(&audio.active_take().unwrap().path).is_file(), "the recording was not written");

    let mut joined = tracks.clone();
    joined[0].clips = clips;
    let end = 5 * BAR;
    let (before, after) = (render_all(tracks, end), render_all(joined, end));
    assert_eq!(before.len(), after.len());
    let edge = (RATE as usize * 5).div_ceil(1000) + 1;
    let last = 3 * RATE as usize * 2; // three bars at 120, in frames
    let worst = before
        .iter()
        .zip(&after)
        .enumerate()
        .filter(|(i, _)| !(i / 2 < edge || (last - edge..last + edge).contains(&(i / 2))))
        .map(|(i, (a, b))| ((a - b).abs(), i / 2))
        .fold((0.0f32, 0), |m, x| if x.0 > m.0 { x } else { m });
    assert!(before.iter().any(|s| s.abs() > 0.05), "the song is silent");
    assert!(worst.0 < 1e-5, "the join does not play what the clips played: off by {} at frame {}", worst.0, worst.1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A join of recordings refuses, in its own words, what a bounce refuses.
#[test]
fn a_join_says_join_when_it_refuses() {
    let mut tracks = song();
    tracks[0].clips[1].audio.as_mut().unwrap().takes[0].pcm = None;
    let job = Job::new_for(&tracks, 0, Some(&[0, 1]), (&map(), &Arc::default()), RATE, std::path::Path::new("x.phos"), Purpose::Join);
    assert_eq!(job.err().as_deref(), Some("'vox' is missing a sound \u{00b7} fix it, then join"));
}
