//! The take editor's model: edits, corrections, the key, the session, and
//! a clip singing its moved notes through the render road stretches take.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use phosphor_core::tempo_map::TempoMap;
use phosphor_dsp::sung::{melody, sing, CLEAN};
use phosphor_plugin::sample::SamplePcm;

use super::correct::{notes_at, target, Aim, Correction};
use super::*;
use crate::state::{AudioClip, AudioTake, Clip, TrackState};

/// A man's phrase of twelve notes in C major, as a take.
fn take() -> Arc<SamplePcm> {
    let sung = sing(&melody(48.0), CLEAN, 48_000.0, 7);
    Arc::new(SamplePcm { data: sung.x, channels: 1, sample_rate: 48_000.0 })
}

fn heard(pcm: &Arc<SamplePcm>) -> Arc<phosphor_dsp::retune::Analysis> {
    analyses::hear(pcm, &mut |_| true).unwrap()
}

fn notes_of(pcm: &Arc<SamplePcm>) -> TakeNotes {
    TakeNotes::found(0, &heard(pcm), pcm.frames())
}

#[test]
fn a_take_is_heard_once_and_kept_while_it_lives() {
    let pcm = take();
    let a = heard(&pcm);
    assert_eq!(a.notes.len(), 12);
    assert!(Arc::ptr_eq(&a, &analyses::known(&pcm).unwrap()), "heard twice");
    let other = Arc::new(SamplePcm { data: pcm.data.clone(), ..(*pcm).clone() });
    assert!(analyses::known(&other).is_none(), "another buffer with the same audio was taken for this one");
}

#[test]
fn notes_move_drift_keep_formants_and_reset() {
    let pcm = take();
    let mut n = notes_of(&pcm);
    assert!(!n.is_moved() && n.edits().is_empty());
    let before = n.digest();
    n.move_by(2..4, 100.0);
    n.move_by(2..3, 5.0);
    assert_eq!((n.notes[2].cents, n.notes[3].cents, n.notes[4].cents), (105.0, 100.0, 0.0));
    assert!(n.is_moved() && n.edits().len() == 2 && n.digest() != before);
    n.move_by(0..1, 99_999.0);
    assert_eq!(n.notes[0].cents, MOST_CENTS, "a note went further than two octaves");
    assert_eq!(n.step_drift(5..6), 0.5);
    assert_eq!(n.step_drift(5..6), 0.0);
    assert_eq!(n.step_drift(5..6), 1.0);
    assert!(!n.toggle_formant(6..7) && n.toggle_formant(6..7));
    n.reset(0..12);
    assert!(!n.is_moved());
    assert_eq!(n.digest(), before, "notes put back sing as before");
}

#[test]
fn a_paste_carries_the_treatment_and_with_the_move_the_move() {
    let pcm = take();
    let mut n = notes_of(&pcm);
    n.notes[1] = PitchNote { cents: 200.0, drift: 0.0, formant: false, ..n.notes[1] };
    let from = n.notes[1];
    n.paste(3..5, &from, false);
    assert_eq!((n.notes[3].cents, n.notes[3].drift, n.notes[3].formant), (0.0, 0.0, false));
    n.paste(5..6, &from, true);
    assert_eq!(n.notes[5].cents, 200.0);
}

#[test]
fn a_note_splits_where_its_pitch_jumps_and_joins_back() {
    let pcm = take();
    let a = heard(&pcm);
    let mut n = notes_of(&pcm);
    // Join the first two (C and D) and split them where the pitch jumps.
    let (c, d) = (n.notes[0], n.notes[1]);
    assert!(n.join(0..2, &a.contour));
    assert_eq!(n.notes.len(), 11);
    assert_eq!((n.notes[0].start, n.notes[0].end), (c.start, d.end));
    let cut = n.likeliest_cut(0, &a.contour).unwrap();
    assert!(cut.abs_diff(d.start) < 4_800, "cut at {cut}, the jump is near {}", d.start);
    assert!(n.split(0, cut, &a.contour));
    assert_eq!(n.notes.len(), 12);
    assert!((n.notes[0].centre - c.centre).abs() < 0.1 && (n.notes[1].centre - d.centre).abs() < 0.1, "{:?}", &n.notes[..2]);
    assert!(!n.split(0, n.notes[0].start + 10, &a.contour), "a split left a sliver");
}

#[test]
fn a_correction_lands_each_note_amount_of_the_way_to_its_chord() {
    let pcm = take();
    let n = notes_of(&pcm);
    // C major throughout: a D note sung 25 c flat goes to D.
    let mask = phosphor_core::chord_vocab::scale_mask(0, phosphor_core::chord_vocab::KEY_SCALES[0].1);
    let chords = phosphor_core::chord_map::ChordMap::EMPTY.with_key(Some(mask));
    let aim = Aim::for_song(&chords, Some(mask));
    assert_eq!(aim, Aim::Key, "a song with a key and no chords aims at its key");
    let card = Correction { aim, amount: 80, drift: 50 };
    for note in &n.notes {
        let to = target(note, notes_at(aim, &chords, Some(mask), 0));
        assert!(mask & (1 << to.rem_euclid(12)) != 0, "{to} is not in C major");
        let done = card.applied(note, to);
        let left = (done.pitch() - f64::from(to)) * 100.0;
        let sung = (note.centre - f64::from(to)) * 100.0;
        // To the hundredth of a cent a move is kept to.
        assert!((left - sung * 0.2).abs() <= 0.006, "80 % of the way left {left:.3} c of {sung:.3}");
        assert_eq!(done.drift, 0.5);
    }
}

#[test]
fn the_take_suggests_its_own_key() {
    let pcm = take();
    let n = notes_of(&pcm);
    let found = key::of_notes(&n.notes).unwrap();
    assert_eq!(found, crate::chords::SongKey::C_MAJOR, "a phrase in C major sounds in {}", found.name());
    assert!(key::of_notes(&n.notes[..2]).is_none(), "two notes named a key");
}

#[test]
fn the_notes_go_into_the_song_and_come_back() {
    let pcm = take();
    let mut n = notes_of(&pcm);
    n.move_by(3..4, 250.0);
    n.notes[4].drift = 0.0;
    n.notes[5].formant = false;
    let mut clip = AudioClip::of_take(AudioTake { path: PathBuf::from("vox.wav"), pcm: Some(Arc::clone(&pcm)), skip: 0 });
    clip.set_take_notes(n.clone());
    let saved = crate::audio_track::session::SessionAudio::from_clip(&clip);
    let json = serde_json::to_string(&saved).unwrap();
    let back: crate::audio_track::session::SessionAudio = serde_json::from_str(&json).unwrap();
    let restored = back.to_clip(&mut |_| Some(Arc::clone(&pcm)));
    assert_eq!(restored.take_notes(), Some(&n));
    assert_eq!(restored, clip, "the clip came back different");
    // A clip with none writes nothing new.
    let plain = AudioClip::of_take(AudioTake { path: PathBuf::from("vox.wav"), pcm: Some(pcm), skip: 0 });
    let json = serde_json::to_string(&crate::audio_track::session::SessionAudio::from_clip(&plain)).unwrap();
    assert!(!json.contains("pitch"), "{json}");
}

#[test]
fn a_removed_take_takes_its_notes_and_the_rest_follow_it_down() {
    let pcm = take();
    let mut clip = AudioClip::of_take(AudioTake { path: PathBuf::from("a.wav"), pcm: Some(Arc::clone(&pcm)), skip: 0 });
    for t in 0..3 {
        let mut n = notes_of(&pcm);
        n.take = t;
        n.move_by(0..1, f64::from(t as u8) * 100.0 + 100.0);
        clip.set_take_notes(n);
    }
    clip.take_removed(1);
    let kept: Vec<(usize, f64)> = clip.pitch.iter().map(|n| (n.take, n.notes[0].cents)).collect();
    assert_eq!(kept, vec![(0, 100.0), (1, 300.0)]);
}

/// The whole road: a clip with a note moved asks for its take sung again,
/// plays it once it lands — the same samples an export's pass makes — and
/// with the note put back plays its take at once.
#[test]
fn a_clip_sings_its_moved_notes_live_and_offline_alike() {
    use crate::stretch::follow::{bring_current, follow_clips, pitch_is_pending, Asks};
    let pcm = take();
    let mut n = notes_of(&pcm);
    n.move_by(2..3, 300.0);
    let mut audio = AudioClip::of_take(AudioTake { path: PathBuf::from("vox.wav"), pcm: Some(Arc::clone(&pcm)), skip: 0 });
    audio.set_take_notes(n.clone());
    let mut clips = vec![Clip::of_audio(0, 3_840 * 4, audio)];
    let map = TempoMap::constant(12_000);
    let digest = crate::stretch::clip::digest(&map);
    let mut table: std::collections::HashMap<crate::stretch::RenderKey, crate::stretch::Made> = std::collections::HashMap::new();
    let mut asks = Asks::default();
    assert!(follow_clips(&mut clips, &map, digest, &table, &mut asks).is_empty(), "played something before the render");
    assert!(pitch_is_pending(clips[0].audio.as_ref().unwrap()));
    assert!(Arc::ptr_eq(&clips[0].audio.as_ref().unwrap().engine().unwrap().pcm, &pcm), "waiting, it did not play its take");
    assert_eq!(asks.jobs.len(), 1);
    let job = asks.jobs.remove(0);
    let made = job.render(&mut |_| true).unwrap();
    assert_ne!(made.pcm.data, pcm.data, "the note did not move");
    table.insert(job.key, made.clone());
    assert_eq!(follow_clips(&mut clips, &map, digest, &table, &mut Asks::default()), vec![0]);
    let live = clips[0].audio.as_ref().unwrap().engine().unwrap();
    assert!(Arc::ptr_eq(&live.pcm, &made.pcm));

    // An export's pass, on a copy of the song with no renders.
    let mut track = TrackState::new("vox", 0, false, phosphor_core::project::TrackKind::Audio, Vec::new());
    track.clips = clips.clone();
    crate::stretch::follow::forget(&mut track);
    let mut tracks = vec![track];
    assert!(bring_current(&mut tracks, &map, &AtomicBool::new(false), &AtomicBool::new(false)));
    let offline = tracks[0].clips[0].audio.as_ref().unwrap().engine().unwrap();
    assert_eq!(offline.pcm.data, live.pcm.data, "the export sang it differently");

    // Put back, it plays its take at once.
    clips[0].audio.as_mut().unwrap().take_notes_mut().unwrap().reset(0..12);
    assert!(Arc::ptr_eq(&clips[0].audio.as_ref().unwrap().engine().unwrap().pcm, &pcm));
}
