use super::*;
use crate::state::{initial_tracks, FxInstance, FxType, InstrumentType};
use phosphor_core::clip::NoteSnapshot;

const RATE: u32 = 48_000;
const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-bounce-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A synth through a delay, faded down, panned and sending to the reverb,
/// playing a chord in bars 1 and 3 and a note in bar 4 — then the buses.
fn song() -> Vec<TrackState> {
    let mut synth = TrackState::new("synth", 2, false, TrackKind::Instrument, Vec::new());
    synth.mixer_id = Some(0);
    synth.instrument_type = Some(InstrumentType::Synth);
    synth.synth_params = crate::preset::defaults(InstrumentType::Synth);
    let chord = |bar: i64, notes: &[u8]| {
        Clip::of_notes(bar * BAR, BAR, notes.iter().map(|&n| NoteSnapshot::new(n, 100, 0, 1440)).collect())
    };
    synth.clips = vec![chord(0, &[60, 64, 67]), chord(2, &[62, 65]), chord(3, &[55])];
    synth.fx_chain = vec![FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay))];
    synth.volume = 0.6;
    synth.pan = -0.3;
    synth.sends[0] = 0.4;
    let mut tracks = vec![synth];
    tracks.extend(initial_tracks());
    tracks
}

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

/// Touching clips make one stretch; picked clips only those; a pattern
/// chain with no clips its chain.
#[test]
fn the_stretches_are_the_clips_that_sound() {
    let track = &song()[0];
    assert_eq!(ranges(track, None), vec![(0, BAR), (2 * BAR, 4 * BAR)]);
    assert_eq!(ranges(track, Some(&[2])), vec![(3 * BAR, 4 * BAR)]);
    let mut empty = track.clone();
    empty.clips.clear();
    assert!(ranges(&empty, None).is_empty());
    assert_eq!(refusal(&empty, None, (&map(), &ChordMap::EMPTY), "bounce").as_deref(), Some("'synth' has no clips to bounce"));
    assert_eq!(refusal(&empty, None, (&map(), &ChordMap::EMPTY), "chop").as_deref(), Some("'synth' has no clips to chop"));
    let master = initial_tracks().pop().unwrap();
    assert!(refusal(&master, None, (&map(), &ChordMap::EMPTY), "bounce").unwrap().starts_with("the master can't bounce"));
}

#[test]
fn a_bounced_track_is_named_after_its_source() {
    assert_eq!(bounced_name("Bass", &[]), "Bass-au");
    assert_eq!(bounced_name("synth lead", &[]), "synth-au");
    assert_eq!(bounced_name("Bass", &["Bass-au"]), "Bass-au2");
    assert_eq!(bounced_name("wave-au", &["wave-au"]), "wave-au2", "a bounce of a bounce doubled its dash");
    assert!(bounced_name("longname", &["longn-au", "long-au2"]).chars().count() <= TrackState::NAME_CHARS);
}

/// The bounce promise: the new audio track, standing where the source
/// stood with the source's strip, plays what the source played — its
/// delay printed in, its fader and pan still working on the audio — to
/// within 1e-4 of full scale, but for the 5 ms fade every audio clip's
/// edges get. (A send would carry that fade into the reverb's tail, so
/// this song sends nothing; the send's level is the strip's, held to the
/// test below.)
#[test]
fn a_bounced_track_plays_what_its_source_played() {
    let dir = scratch("same");
    let session = dir.join("song.phos");
    let mut tracks = song();
    tracks[0].sends[0] = 0.0;
    let job = Job::new(&tracks, 0, None, (&map(), &Arc::default()), RATE, &session).unwrap();
    let clips = job.run(&Progress::default()).unwrap();
    assert_eq!(clips.len(), 2, "bars 3 and 4 touch and make one clip");
    assert_eq!((clips[0].start_tick, clips[1].start_tick), (0, 2 * BAR));
    assert!(clips[1].start_tick + clips[1].length_ticks > 4 * BAR, "the delay's ring was cut at the music's end");
    assert!(clips[0].length_ticks <= 2 * BAR, "a clip ran over the next one");
    let take = clips[0].audio.as_ref().unwrap().active_take().unwrap();
    assert!(take.path.starts_with("song.samples"), "{:?}", take.path);
    assert!(dir.join(&take.path).is_file(), "the bounce was not written");

    let mut bounced = tracks.clone();
    let mut audio = new_track(&tracks[0], "synth-au", clips.clone());
    audio.mixer_id = Some(1);
    bounced[0] = audio;
    let end = 6 * BAR;
    let (live, printed) = (render_all(tracks, end), render_all(bounced, end));
    assert_eq!(live.len(), printed.len());
    // A clip's edge fade, 5 ms, at each clip's ends.
    let fade = (RATE as usize * 5).div_ceil(1000) + 1;
    let frame = |tick: i64| (tick as f64 / (2.0 * phosphor_core::transport::Transport::PPQ as f64) * f64::from(RATE)) as usize;
    let edges: Vec<(usize, usize)> = clips
        .iter()
        .flat_map(|c| {
            let (s, e) = (frame(c.start_tick), frame(c.start_tick + c.length_ticks));
            [(s, s + fade), (e.saturating_sub(fade), e + 1)]
        })
        .collect();
    let worst = live
        .iter()
        .zip(&printed)
        .enumerate()
        .filter(|(i, _)| !edges.iter().any(|&(from, to)| (from..to).contains(&(i / 2))))
        .map(|(i, (a, b))| ((a - b).abs(), i))
        .fold((0.0f32, 0), |m, x| if x.0 > m.0 { x } else { m });
    assert!(live.iter().any(|s| s.abs() > 0.05), "the song is silent");
    assert!(worst.0 < 1e-4, "the bounce does not play what the track played: off by {} at frame {}", worst.0, worst.1 / 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// **What you hear is what you bounce, free-running clocks and all.** A
/// CS-80 — its LFO and its drift run from the moment the song starts —
/// whose only clip starts at bar 3: the bounce prints the phase the song
/// plays there, so the song with the bounce in place of the synth renders
/// as the song did, within 1e-4 but for the audio clip's 5 ms edge fades.
#[test]
fn a_cs80_bounce_nulls_against_the_song() {
    let dir = scratch("cs80");
    let session = dir.join("song.phos");
    let mut cs80 = TrackState::new("cs80", 2, false, TrackKind::Instrument, Vec::new());
    cs80.mixer_id = Some(0);
    cs80.instrument_type = Some(InstrumentType::Cs80);
    cs80.synth_params = crate::preset::defaults(InstrumentType::Cs80);
    let notes = [57u8, 64, 69].iter().map(|&n| NoteSnapshot::new(n, 100, 0, 3 * BAR / 2)).collect();
    cs80.clips = vec![Clip::of_notes(2 * BAR, 2 * BAR, notes)];
    let mut tracks = vec![cs80];
    tracks.extend(initial_tracks());
    let job = Job::new(&tracks, 0, None, (&map(), &Arc::default()), RATE, &session).unwrap();
    let clips = job.run(&Progress::default()).unwrap();
    let mut bounced = tracks.clone();
    let mut audio = new_track(&tracks[0], "cs80-au", clips.clone());
    audio.mixer_id = Some(1);
    bounced[0] = audio;
    let end = 6 * BAR;
    let (live, printed) = (render_all(tracks, end), render_all(bounced, end));
    let fade = (RATE as usize * 5).div_ceil(1000) + 1;
    let frame = |tick: i64| (tick as f64 / (2.0 * phosphor_core::transport::Transport::PPQ as f64) * f64::from(RATE)) as usize;
    let edges: Vec<(usize, usize)> = clips
        .iter()
        .flat_map(|c| {
            let (s, e) = (frame(c.start_tick), frame(c.start_tick + c.length_ticks));
            [(s, s + fade), (e.saturating_sub(fade), e + 1)]
        })
        .collect();
    let worst = live
        .iter()
        .zip(&printed)
        .enumerate()
        .filter(|(i, _)| !edges.iter().any(|&(from, to)| (from..to).contains(&(i / 2))))
        .map(|(_, (a, b))| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(live.iter().any(|s| s.abs() > 0.05), "the song is silent");
    assert!(worst < 1e-4, "the CS-80's bounce does not null against the song: off by {worst}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The new track takes the strip and nothing of the sound: no inserts, no
/// instrument, the lanes and LFOs on its fader and sends but none on the
/// synth's controls.
#[test]
fn the_new_track_takes_the_strip_and_not_the_sound() {
    use crate::lfo::{Lfo, Target};
    let mut source = song().remove(0);
    source.group = Some(9);
    source.lfos.add(Lfo::new(Target::Pan, 1));
    source.lfos.add(Lfo::new(Target::Instrument(3), 2));
    let track = new_track(&source, "synth-au", Vec::new());
    assert_eq!(track.kind, TrackKind::Audio);
    assert!(track.fx_chain.is_empty() && track.instrument_type.is_none());
    assert_eq!((track.volume, track.pan, track.sends, track.group), (0.6, -0.3, source.sends, Some(9)));
    assert_eq!(track.color_index, 2);
    assert_eq!(track.lfos.len(), 1);
    assert!(track.lfos.iter().all(|(_, lfo)| lfo.target.is_strip()));
    assert!(!track.armed && !track.monitor);
}

/// A cancelled bounce writes nothing.
#[test]
fn a_cancelled_bounce_writes_nothing() {
    let dir = scratch("cancel");
    let session = dir.join("song.phos");
    let job = Job::new(&song(), 0, None, (&map(), &Arc::default()), RATE, &session).unwrap();
    let progress = Progress::default();
    progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(job.run(&progress).err().as_deref(), Some("bounce cancelled \u{00b7} nothing changed"));
    assert!(!sidecar::sidecar_dir(&session).exists(), "a cancelled bounce left a folder");
    let _ = std::fs::remove_dir_all(&dir);
}
