//! Aim against real renders: the gain it finds, put on the master's
//! limiter, exports at the loudness it promised.

use std::sync::Arc;

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::project::TrackKind;
use phosphor_core::tempo_map::TempoMap;
use phosphor_dsp::fx::limiter::PARAM_GAIN;
use phosphor_dsp::meter::{LoudnessMeter, TruePeak};

use super::limiter_aim::{Aim, AIM_LUFS};
use crate::render::{render, Progress, Song, Span};
use crate::state::{initial_tracks, Clip, FxInstance, FxType, InstrumentType, TrackState};

const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;
const RATE: u32 = 48_000;

/// A song of `bars` bars: `notes` struck on every beat at `velocity`, into
/// a master limiter.
fn song(notes: &[u8], velocity: u8, bars: i64) -> Song {
    let mut track = TrackState::new("part", 0, false, TrackKind::Instrument, Vec::new());
    track.mixer_id = Some(0);
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    let beat = BAR / 4;
    let hits = (0..bars * 4).flat_map(|b| notes.iter().map(move |&n| NoteSnapshot::new(n, velocity, b * beat, beat / 2))).collect();
    track.clips = vec![Clip::of_notes(0, bars * BAR, hits)];
    let mut tracks = vec![track];
    tracks.extend(initial_tracks());
    let master = tracks.iter_mut().find(|t| t.is_master()).expect("a master");
    master.fx_chain = vec![FxInstance::new(FxType::Limiter, super::default_params(FxType::Limiter))];
    Song { tracks, tempo: Arc::new(TempoMap::constant(12_000)), chords: Arc::default() }
}

/// The song as the export renders it: integrated LUFS and true peak.
fn exported(song: &Song) -> (f64, f32) {
    let end = crate::timeline::arranged_end(&song.tracks, &song.tempo).expect("a song");
    let mut loudness = LoudnessMeter::new(RATE);
    let mut peak = TruePeak::new();
    render(song, Span { start: 0, end, tail: true }, RATE, 1, &Progress::default(), |block| {
        loudness.feed(block);
        peak.feed(block);
        Ok(())
    })
    .expect("the render finishes");
    (loudness.integrated().expect("loud enough"), 20.0 * peak.peak().log10())
}

/// **The aim lands.** Three songs — chords, a bass and chords pushed
/// harder, a single line — each aimed at −14 LUFS: put on the master's
/// limiter, the gain found exports within a tenth of a LU of the aim, under
/// the limiter's line, and the scratch file is gone after. A line too
/// quiet for the knob's whole travel is told so, and nothing is pretended.
#[test]
fn an_aim_exports_at_the_loudness_it_found() {
    let quiet = Aim::new(song(&[60], 30, 4), RATE).expect("an aim").run(&Progress::default()).expect("the aim finishes");
    assert!(!quiet.reached && quiet.most_reduction_db == 0.0, "{quiet:?}");
    for (notes, velocity) in [(&[48u8, 55, 64][..], 100u8), (&[36, 48, 55, 64, 67][..], 127), (&[40, 52][..], 120)] {
        let mut song = song(notes, velocity, 8);
        let aim = Aim::new(Song { tracks: song.tracks.clone(), tempo: Arc::clone(&song.tempo), chords: Arc::clone(&song.chords) }, RATE).expect("an aim");
        let found = aim.run(&Progress::default()).expect("the aim finishes");
        assert!(!crate::audio_file::part::part_path(aim.scratch_path()).exists(), "the scratch file was left behind");
        assert!(found.reached, "{notes:?}: {found:?}");
        let master = song.tracks.iter_mut().find(|t| t.is_master()).expect("a master");
        master.fx_chain[0].params[PARAM_GAIN] = found.gain_db;
        let (lufs, tp) = exported(&song);
        println!("{notes:?} at {velocity}: {} · exported {lufs:.2} LUFS, {tp:.2} dBTP", found.sentence());
        assert!((lufs - AIM_LUFS).abs() <= 0.1, "{notes:?}: exported {lufs:.2} LUFS");
        assert!(tp <= -1.0, "{notes:?}: exported {tp:.3} dBTP");
        assert!((lufs - found.lufs).abs() < 0.02, "the aim measured {:.3} and the export {lufs:.3}", found.lufs);
    }
}

/// **Esc stops it and leaves nothing.** An aim cancelled before it starts
/// answers that it was cancelled and leaves no scratch file.
#[test]
fn a_cancelled_aim_leaves_nothing() {
    let aim = Aim::new(song(&[48, 55], 100, 4), RATE).expect("an aim");
    let progress = Progress::default();
    progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(matches!(aim.run(&progress), Err(crate::render::Stopped::Cancelled)));
    assert!(!crate::audio_file::part::part_path(aim.scratch_path()).exists());
}
