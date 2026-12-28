//! The offline renderer: deterministic, as fast as the machine allows on any
//! number of threads, stoppable at once, and honest about its tail — and
//! the export's files, which are that render and nothing else.
//!
//! That a render is the song the live engine plays is held where the live
//! engine's commands come from — the terminal front end's session load, in
//! `phosphor-tui`'s `test_engine_build`.

use std::sync::atomic::Ordering;

use phosphor_app::export::{ExportSettings, Failed, Format, Job};
use phosphor_app::render::{self, Progress, Song, Span, Stopped, TAIL_CAP_SECONDS};
use phosphor_app::state::{initial_tracks, Clip, FxInstance, FxType, InstrumentType, TrackState};
use phosphor_core::clip::NoteSnapshot;
use phosphor_core::project::TrackKind;

const RATE: u32 = 48_000;

/// One bar of 4/4, which is all these songs are in.
const TICKS_PER_BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

fn chord_clip(start: i64) -> Clip {
    let notes = [60u8, 64, 67]
        .iter()
        .map(|&note| NoteSnapshot::new(note, 100, 0, 1920))
        .collect();
    Clip::of_notes(start, TICKS_PER_BAR, notes)
}

/// A synth playing a chord a bar, through the buses and the master.
fn song(bars: i64) -> Song {
    let mut synth = TrackState::new("synth", 0, false, TrackKind::Instrument, Vec::new());
    synth.mixer_id = Some(0);
    synth.instrument_type = Some(InstrumentType::Synth);
    synth.synth_params = phosphor_app::preset::defaults(InstrumentType::Synth);
    synth.clips = (0..bars).map(|bar| chord_clip(bar * TICKS_PER_BAR)).collect();
    let mut tracks = vec![synth];
    tracks.extend(initial_tracks());
    Song {
        tracks,
        tempo: std::sync::Arc::new(phosphor_core::tempo_map::TempoMap::constant(12_000)),
        chords: std::sync::Arc::default(),
    }
}

fn render_all(song: &Song, span: Span, threads: usize) -> (Vec<f32>, render::Rendered) {
    let mut out = Vec::new();
    let done = render::render(song, span, RATE, threads, &Progress::default(), |block| {
        out.extend_from_slice(block);
        Ok(())
    })
    .expect("the render finishes");
    (out, done)
}

fn bits(samples: &[f32]) -> Vec<u32> {
    samples.iter().map(|s| s.to_bits()).collect()
}

#[test]
fn a_render_is_the_same_song_every_time_on_any_number_of_threads() {
    let song = song(2);
    let span = Span { start: 0, end: 2 * TICKS_PER_BAR, tail: true };
    let (one, _) = render_all(&song, span, 1);
    let loud = one.iter().filter(|s| s.abs() > 0.01).count();
    assert!(loud > one.len() / 10, "the render is mostly silence");
    for threads in [1, 2, 4] {
        let (again, _) = render_all(&song, span, threads);
        assert!(bits(&again) == bits(&one), "{threads} threads rendered a different song");
    }
}

/// Notes left to chance render the same way every time, on any number of
/// threads — and the dice are really thrown: the song sounds different
/// from the same notes played for certain.
#[test]
fn a_render_with_chance_is_the_same_song_every_time() {
    let mut song = song(8);
    let sure = song.clone();
    for clip in &mut song.tracks[0].clips {
        for note in &mut clip.notes {
            note.chance = 50;
        }
    }
    let span = Span { start: 0, end: 8 * TICKS_PER_BAR, tail: true };
    let (one, _) = render_all(&song, span, 1);
    for threads in [1, 4] {
        let (again, _) = render_all(&song, span, threads);
        assert!(bits(&again) == bits(&one), "{threads} threads threw different dice");
    }
    let (certain, _) = render_all(&sure, span, 1);
    assert!(bits(&certain) != bits(&one), "chance changed nothing");
}

/// The song plays exactly its span, then rings until the mix is silent —
/// well short of the cap for a synth's release — and says the tail was not
/// cut.
#[test]
fn the_tail_rings_out_to_silence_and_no_further() {
    let song = song(1);
    let span = Span { start: 0, end: TICKS_PER_BAR, tail: true };
    let song_frames = render::span_frames(span, RATE, &song.tempo);
    assert_eq!(song_frames, RATE as u64 * 2, "a bar at 120 is two seconds");
    let (out, done) = render_all(&song, span, 1);
    assert!(!done.tail_cut);
    assert_eq!(out.len() as u64, done.frames * 2);
    let tail = done.frames - song_frames;
    assert!(tail >= RATE as u64 / 2, "the tail is shorter than its half second of silence");
    assert!(tail < RATE as u64 * 5, "the tail ran {tail} frames");
    let last_half_second = &out[out.len() - RATE as usize..];
    assert!(phosphor_dsp::meter::peak(last_half_second) < phosphor_dsp::meter::level_of(-80.0));

    // Without a tail, the render is the span and not a frame more.
    let (cut, done) = render_all(&song, Span { tail: false, ..span }, 1);
    assert_eq!(done.frames, song_frames);
    assert_eq!(cut.len() as u64, song_frames * 2);
}

/// A tail that never falls silent — a twenty-second reverb, all wet, on the
/// master — is cut at the cap, and the render says so.
#[test]
fn a_tail_that_never_ends_is_cut_at_the_cap() {
    let mut song = song(1);
    let master = song.tracks.iter_mut().find(|t| t.kind == TrackKind::Master).unwrap();
    let mut params = phosphor_app::fx::default_params(FxType::Reverb);
    params[2] = 20.0;
    params[11] = 100.0;
    master.fx_chain = vec![FxInstance::new(FxType::Reverb, params)];
    let span = Span { start: 0, end: TICKS_PER_BAR, tail: true };
    let (_, done) = render_all(&song, span, 1);
    assert!(done.tail_cut, "a twenty-second reverb fell silent inside the cap");
    let cap = (TAIL_CAP_SECONDS * f64::from(RATE)) as u64;
    assert_eq!(done.frames, render::span_frames(span, RATE, &song.tempo) + cap);
}

/// Cancel stops the render at the next block: nothing more reaches the
/// sink, and the answer is that it was cancelled.
#[test]
fn cancel_stops_the_render_at_the_next_block() {
    let song = song(64);
    let span = Span { start: 0, end: 64 * TICKS_PER_BAR, tail: true };
    let progress = Progress::default();
    let mut blocks = 0usize;
    let result = render::render(&song, span, RATE, 1, &progress, |_| {
        blocks += 1;
        if blocks == 10 {
            progress.cancel.store(true, Ordering::Relaxed);
        }
        Ok(())
    });
    assert!(matches!(result, Err(Stopped::Cancelled)));
    assert_eq!(blocks, 10, "blocks kept arriving after the cancel");
    assert_eq!(progress.frames.load(Ordering::Relaxed), 10 * render::BLOCK as u64);
}

/// A brace that starts in the middle of a held chord still has the chord
/// in it: the notes are chased onto the brace's first tick.
#[test]
fn notes_held_into_a_brace_are_chased() {
    let mut song = song(1);
    // One long chord, from the top of the bar for the whole bar.
    for note in &mut song.tracks[0].clips[0].notes {
        note.duration_ticks = TICKS_PER_BAR;
    }
    let span = Span { start: TICKS_PER_BAR / 2, end: TICKS_PER_BAR, tail: false };
    let (out, _) = render_all(&song, span, 1);
    let first_tenth = &out[..RATE as usize / 10 * 2];
    assert!(phosphor_dsp::meter::peak(first_tenth) > 0.01, "the held chord was not chased");

    let fitted = render::prepare(&song.tracks, span);
    let note = &fitted[0].clips[0].notes[0];
    assert_eq!((note.start_tick, note.duration_ticks), (TICKS_PER_BAR / 2, TICKS_PER_BAR / 2 - 1));
}

/// The dice follow the song's order of tracks, not the order the engine
/// made them in. A live engine built in another order, an export and a
/// MIDI file of the same song — one track muted, two soloed — play the
/// same first pass; and a live engine told the engine's order instead
/// plays something else.
#[test]
fn chance_follows_the_songs_order_live_in_a_render_and_in_a_midi_file() {
    use phosphor_app::engine_build;
    use phosphor_core::mixer::{Mixer, MixerCommand};

    let mut song = song(2);
    for clip in &mut song.tracks[0].clips {
        for note in &mut clip.notes {
            note.chance = 50;
        }
    }
    let mut three = Vec::new();
    for (id, (muted, soloed)) in [(false, true), (true, false), (false, true)].into_iter().enumerate() {
        let mut track = song.tracks[0].clone();
        track.mixer_id = Some(id);
        track.name = format!("synth {id}");
        track.muted = muted;
        track.soloed = soloed;
        // Each a different voicing, so two tracks trading dice is heard.
        for note in track.clips.iter_mut().flat_map(|c| c.notes.iter_mut()) {
            note.note += 2 * id as u8;
        }
        three.push(track);
    }
    song.tracks.splice(0..1, three);
    for (seat, track) in song.tracks.iter_mut().enumerate() {
        track.handle = Some(engine_build::fresh_handle(track, track.mixer_id.unwrap_or(usize::MAX)));
        track.take_seat(seat);
    }
    let span = Span { start: 0, end: 2 * TICKS_PER_BAR, tail: false };
    let frames = render::span_frames(span, RATE, &song.tempo) as usize * 2;

    // Live: the engine makes the tracks last first.
    let live = |song: &Song| {
        let mut built = song.tracks.clone();
        built[..3].reverse();
        let mut engine = render::Engine::with_mixer(RATE, render::BLOCK, song.tempo.base_bpm(), |rx, vu, takes| {
            Mixer::new(rx, vu, takes, RATE, render::BLOCK)
        });
        engine.send(MixerCommand::SetTempoMap(std::sync::Arc::clone(&song.tempo)));
        engine.send(MixerCommand::SetChordMap(std::sync::Arc::clone(&song.chords)));
        for command in engine_build::song(&built, &song.tempo, &song.chords, RATE) {
            engine.send(command);
        }
        engine.apply_pending();
        engine.transport.play();
        let mut out = Vec::new();
        while out.len() < frames {
            out.extend_from_slice(engine.block(render::BLOCK, &[]));
        }
        out.truncate(frames);
        out
    };
    let played = live(&song);
    let (mut exported, _) = render_all(&song, span, 1);
    exported.truncate(frames);
    assert!(bits(&played) == bits(&exported), "the export threw other dice than playback");
    assert!(played.iter().any(|s| s.abs() > 0.01), "playback was silence");

    // Seats in the engine's order are other dice: the order is what matters.
    let engine_order = song.clone();
    for (seat, track) in engine_order.tracks[..3].iter().rev().enumerate() {
        track.take_seat(seat);
    }
    assert!(bits(&live(&engine_order)) != bits(&played), "the seat made no difference");
    for (seat, track) in song.tracks.iter().enumerate() {
        track.take_seat(seat);
    }

    // The MIDI file: the two soloed tracks, each its own first pass.
    let (bytes, _) = phosphor_app::midi_file::export::song_to_midi(&song.tracks, &song.tempo, &song.chords, span, "t");
    let parts = phosphor_app::midi_file::read::read(&bytes).unwrap().parts;
    assert_eq!(parts.len(), 2, "the muted track was written, or a soloed one was not");
    for (part, seat) in parts.iter().zip([0u32, 2]) {
        let mut expected = Vec::new();
        for clip in &song.tracks[seat as usize].clips {
            let mut notes = clip.notes.clone();
            phosphor_core::chance::first_pass(&mut notes, seat, clip.start_tick);
            expected.extend(notes.iter().map(|n| (clip.start_tick + n.start_tick, n.note)));
        }
        expected.sort_unstable();
        let mut got: Vec<(i64, u8)> = part.notes.iter().map(|n| (n.start_tick, n.note)).collect();
        got.sort_unstable();
        assert_eq!(got, expected, "seat {seat}'s file is not its first pass");
    }
}

/// A note held into the brace and left to chance is thrown where it was
/// struck, not where the brace moves it: sure or silent, as playback's
/// first pass struck it.
#[test]
fn a_chased_note_throws_its_dice_where_it_was_struck() {
    use phosphor_core::chance::{plays, Dice};
    let mut song = song(1);
    let notes = &mut song.tracks[0].clips[0].notes;
    *notes = (0..32u8)
        .map(|k| NoteSnapshot { chance: 50, ..NoteSnapshot::new(40 + k, 100, 0, TICKS_PER_BAR) })
        .collect();
    let span = Span { start: TICKS_PER_BAR / 2, end: TICKS_PER_BAR, tail: false };
    let fitted = render::prepare(&song.tracks, span);
    for note in &fitted[0].clips[0].notes {
        assert_eq!(note.chance, 100, "a chased note was left to be thrown again at the brace");
        assert_eq!(note.start_tick, TICKS_PER_BAR / 2);
        assert_eq!(!note.muted, plays(50, Dice::first_pass(0), 0, note.note), "note {} thrown at the wrong tick", note.note);
    }
    assert!(fitted[0].clips[0].notes.iter().any(|n| n.muted) && fitted[0].clips[0].notes.iter().any(|n| !n.muted));
}

/// A render never shares the live tracks' handles: mute, solo and the fader
/// travel as values, and a meter on the render's side is its own.
#[test]
fn a_render_plays_on_handles_of_its_own() {
    let song = song(1);
    let fitted = render::prepare(&song.tracks, Span { start: 0, end: TICKS_PER_BAR, tail: false });
    for (before, after) in song.tracks.iter().zip(&fitted) {
        let (Some(a), Some(b)) = (before.handle.as_ref(), after.handle.as_ref()) else { continue };
        assert!(!std::sync::Arc::ptr_eq(a, b), "{} kept its live handle", before.name);
    }
    assert_eq!(fitted[0].handle.as_ref().map(|h| h.id), Some(0), "the track's id did not carry over");

    let mut muted = song.clone();
    muted.tracks[0].muted = true;
    let (out, _) = render_all(&muted, Span { start: 0, end: TICKS_PER_BAR, tail: false }, 1);
    assert_eq!(phosphor_dsp::meter::peak(&out), 0.0, "a muted track was in the render");
}

// ── The file ──

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-export-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn job(settings: &ExportSettings, named: &std::path::Path) -> Job {
    Job::new(song(2), settings, RATE, (0, TICKS_PER_BAR), named).expect("a song to export")
}

/// A float WAV is the render, sample for sample; a 24-bit one is the render
/// rounded to 24 bits; the report reads the render's own peak and
/// loudness; and no `.part` is left behind.
#[test]
fn an_exported_wav_is_the_render() {
    let dir = scratch("wav");
    let named = dir.join("song.wav");
    let (rendered, _) = render_all(&song(2), Span { start: 0, end: 2 * TICKS_PER_BAR, tail: true }, 1);

    let float = ExportSettings { format: Format::WavFloat, ..ExportSettings::default() };
    let report = job(&float, &named).run(&Progress::default()).expect("the export finishes");
    assert_eq!(report.paths, vec![named.clone()]);
    let read: Vec<f32> = hound::WavReader::open(&named).unwrap().samples::<f32>().map(Result::unwrap).collect();
    assert!(bits(&read) == bits(&rendered), "the float file is not the render");
    let peak = phosphor_dsp::meter::peak(&rendered);
    assert!((report.peak_db.unwrap() - 20.0 * peak.log10()).abs() < 1e-4);
    assert!(report.lufs.is_some_and(|l| (-40.0..0.0).contains(&l)));

    job(&ExportSettings::default(), &named).run(&Progress::default()).unwrap();
    let reader = hound::WavReader::open(&named).unwrap();
    assert_eq!((reader.spec().bits_per_sample, reader.spec().sample_rate), (24, RATE));
    let ints: Vec<i32> = reader.into_samples::<i32>().map(Result::unwrap).collect();
    assert_eq!(ints.len(), rendered.len());
    for (i, s) in ints.iter().zip(&rendered) {
        assert!((f64::from(*i) / 8_388_607.0 - f64::from(*s)).abs() <= 1.0 / 8_388_607.0);
    }
    assert!(!dir.join("song.wav.part").exists());
}

/// A cancelled export writes nothing and leaves the file that was there.
#[test]
fn a_cancelled_export_leaves_the_old_file_alone() {
    let dir = scratch("cancel");
    let named = dir.join("song.wav");
    std::fs::write(&named, b"last week's mix").unwrap();
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);
    let result = job(&ExportSettings::default(), &named).run(&progress);
    assert!(matches!(result, Err(Failed::Cancelled)));
    assert_eq!(std::fs::read(&named).unwrap(), b"last week's mix");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "something was left in the folder");
}

/// The pair is one render into two files.
#[test]
fn wav_and_mp3_come_from_one_render() {
    let dir = scratch("pair");
    let settings = ExportSettings { format: Format::WavAndMp3, mp3_kbps: 192, ..ExportSettings::default() };
    let report = job(&settings, &dir.join("song.wav")).run(&Progress::default()).unwrap();
    assert_eq!(report.paths, vec![dir.join("song.wav"), dir.join("song.mp3")]);
    let mp3 = std::fs::read(dir.join("song.mp3")).unwrap();
    assert!(mp3.starts_with(b"ID3"));
    assert!(mp3.len() > 192 * 125 * 4, "the mp3 is shorter than four seconds at 192");
}
