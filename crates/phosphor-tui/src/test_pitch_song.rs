//! A whole song around the take editor: drums, a bass, chords on the chord
//! track and a synth line under a sung vocal, the vocal through a
//! compressor with a send to the reverb and its level drawn on a lane. The
//! vocal's take is put in tune through `-- PITCH --` with the keys — every
//! note 80 % of the way to the chords, two notes moved, a vibrato flattened
//! — undone and redone through, saved and opened; it comes back as it was,
//! exports exactly as it plays, and bounces to the notes as moved (an
//! audio track does not freeze: it is audio already).

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crossterm::event::KeyCode;
    use phosphor_app::envelope::{self, Param};
    use phosphor_app::lfo::Target;
    use phosphor_app::retune::TakeNotes;
    use phosphor_app::state::{AudioClip, AudioTake, Clip, ClipTab, ClipViewFocus, FxInstance, FxType, InstrumentType, Pane, TrackElement};
    use phosphor_core::EngineConfig;
    use phosphor_dsp::sung::{melody, sing, CLEAN};

    use crate::app::App;
    use crate::test_pitch_edit::tests::open;
    use crate::test_support::{finish_bounce, press, press_ctrl, press_shift, settle_stretch};
    use crate::test_vocoder_song::tests::{notes, opened, track, BAR, BARS, BEAT, KICK, RATE};

    /// The sung phrase written as a 44.1 kHz WAV.
    fn write_vocal(path: &Path) {
        let sung = sing(&melody(48.0), CLEAN, f64::from(RATE), 11);
        let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for v in sung.x {
            w.write_sample((f64::from(v) * 8_388_607.0) as i32).unwrap();
        }
        w.finalize().unwrap();
    }

    fn index(app: &App, name: &str) -> usize {
        app.nav.tracks.iter().position(|t| t.name == name).unwrap_or_else(|| panic!("no {name}"))
    }

    fn vocal_notes(app: &App) -> Option<TakeNotes> {
        app.nav.tracks[index(app, "vocal")].clips[0].audio.as_ref()?.take_notes().cloned()
    }

    /// The song before the vocal is edited, in `dir`; answers the app.
    fn song(dir: &Path) -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        let roots = [48u8, 57, 53, 55]; // C Am F G
        track(&mut app, InstrumentType::DrumRack, "drums", |_| {
            let mut n: Vec<(u8, i64, i64)> = (0..4).map(|b| (KICK, b * BEAT, BEAT / 4)).collect();
            n.extend([(38, BEAT, BEAT / 4), (38, 3 * BEAT, BEAT / 4)]);
            notes(&n)
        });
        track(&mut app, InstrumentType::Synth, "bass", |b| notes(&[(roots[b as usize] - 12, 0, BAR)]));
        track(&mut app, InstrumentType::Juno60, "chords", |b| {
            let r = roots[b as usize];
            let third = if b == 1 { 3 } else { 4 };
            notes(&[(r, 0, BAR), (r + third, 0, BAR), (r + 7, 0, BAR)])
        });
        track(&mut app, InstrumentType::Synth, "line", |b| notes(&[(roots[b as usize] + 24, BEAT * 2, BEAT)]));
        crate::test_chords::tests::chords(&mut app, &["C", "Am", "F", "G"]);

        let wav = dir.join("vocal.wav");
        write_vocal(&wav);
        app.create_audio_track();
        let vocal = app.nav.track_cursor;
        let take = AudioTake { path: "vocal.wav".into(), pcm: Some(phosphor_app::sampler::wav::load_wav(&wav).unwrap()), skip: 0 };
        let t = &mut app.nav.tracks[vocal];
        t.name = "vocal".into();
        t.clips = vec![Clip::of_audio(0, BARS * BAR, AudioClip::of_take(take))];
        t.fx_chain = vec![FxInstance::new(FxType::Compressor, phosphor_app::fx::default_params(FxType::Compressor))];
        t.sends[0] = 0.35;
        let lane = envelope::show_param(t, Param::Control(Target::Volume)).unwrap();
        let points = t.automation.get_mut(lane).unwrap();
        points.write(0, 0.6);
        points.write(BARS * BAR, 0.8);
        app
    }

    /// The vocal put in tune with the keys, as a player does it.
    fn tune_the_vocal(app: &mut App) {
        let vocal = index(app, "vocal");
        app.nav.track_cursor = vocal;
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(vocal, 0);
        app.nav.focused_pane = Pane::ClipView;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        open(app);
        // Every note 80 % of the way to the chords.
        press_shift(app, 'Q');
        assert_eq!(app.nav.pitch.correction.aim.word(), "chords");
        press(app, KeyCode::Char('j'));
        for _ in 0..4 {
            press(app, KeyCode::Char('h'));
        }
        press(app, KeyCode::Enter);
        // The second note up a semitone, the fourth down one.
        press(app, KeyCode::Char('l'));
        press(app, KeyCode::Char('k'));
        press(app, KeyCode::Char('l'));
        press(app, KeyCode::Char('l'));
        press(app, KeyCode::Char('j'));
        // The long sixth note's vibrato flattened.
        press(app, KeyCode::Char('l'));
        press(app, KeyCode::Char('l'));
        press(app, KeyCode::Char('~'));
        press(app, KeyCode::Char('~'));
        press(app, KeyCode::Esc);
    }

    /// What the edits left the vocal's notes at, checked: the correction,
    /// the two moves, the flat vibrato.
    fn check(notes: &TakeNotes) {
        let n = &notes.notes;
        assert_eq!(n.len(), 12);
        for (i, note) in n.iter().enumerate() {
            let moved = match i {
                1 => 100.0,
                3 => -100.0,
                _ => 0.0,
            };
            let to = note.centre.round();
            let left = note.pitch() - moved / 100.0 - to;
            assert!((left - 0.2 * (note.centre - to)).abs() < 0.001, "note {i}: {:?}", note);
        }
        assert_eq!(n[5].drift, 0.0, "the vibrato was not flattened");
    }

    fn saved_song(dir: &Path) -> PathBuf {
        let mut app = song(dir);
        tune_the_vocal(&mut app);
        let done = vocal_notes(&app).expect("no notes were edited");
        check(&done);
        // Undone all the way back — the card, two moves, two drift steps —
        // and redone to the end.
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('u'));
        }
        assert!(vocal_notes(&app).is_none_or(|n| !n.is_moved()), "undo did not take every edit back");
        for _ in 0..5 {
            press_ctrl(&mut app, 'r');
        }
        assert_eq!(vocal_notes(&app).as_ref(), Some(&done), "redo did not put every edit back");
        settle_stretch(&mut app);
        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));
        path
    }

    /// **It opens as it was saved** and **exports exactly as it plays**,
    /// the moved notes and all.
    #[test]
    fn the_tuned_vocal_song_opens_as_saved_and_exports_as_it_plays() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-pitch-song-export");
        let path = saved_song(&dir);
        let app = opened(&path);
        check(&vocal_notes(&app).expect("the notes did not come back"));
        let audio = app.nav.tracks[index(&app, "vocal")].clips[0].audio.as_ref().unwrap();
        assert!(audio.tuned.is_some() && audio.is_tuned(), "the reopened vocal does not sing its notes");
        crate::test_engine_build::tests::hold_export_to_playback(&path, |_| {});
    }

    /// What the owner listens to, when `PHOS_LISTEN` names a folder: the
    /// take as sung, as the song's edits sing it, every note moved a fifth
    /// and an octave each way with its formant kept and moved, the long
    /// note's vibrato flattened, and the whole song as it exports. Run by
    /// hand: `PHOS_LISTEN=dir cargo test -p phosphor-tui listening_files -- --ignored`.
    #[test]
    #[ignore = "writes sound files for listening when asked"]
    fn listening_files() {
        use phosphor_dsp::retune::{analyse, render, Edit};
        use phosphor_plugin::sample::SamplePcm;
        let Some(out) = std::env::var_os("PHOS_LISTEN").map(PathBuf::from) else { return };
        std::fs::create_dir_all(&out).unwrap();
        let write = |name: &str, data: &[f32], channels: u16| {
            let spec = hound::WavSpec { channels, sample_rate: RATE, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
            let mut w = hound::WavWriter::create(out.join(name), spec).unwrap();
            for &v in data {
                w.write_sample((f64::from(v.clamp(-1.0, 1.0)) * 8_388_607.0) as i32).unwrap();
            }
            w.finalize().unwrap();
        };
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-pitch-song-listen");
        let path = saved_song(&dir);
        let app = opened(&path);
        let audio = app.nav.tracks[index(&app, "vocal")].clips[0].audio.as_ref().unwrap();
        let take = audio.active_take().unwrap().pcm.clone().unwrap();
        write("01-take-as-sung.wav", &take.data, 1);
        write("02-take-80pc-to-chords-two-moved-one-flat.wav", &audio.tuned.as_ref().unwrap().pcm.data, 1);
        let heard = analyse(&take, &mut |_| true).unwrap();
        let every = |cents: f64, formant: bool, drift: f64| -> Vec<Edit> {
            heard.notes.iter().map(|n| Edit { start: n.start, end: n.end, centre: n.centre, cents, drift, formant }).collect()
        };
        let sing = |edits: Vec<Edit>| -> SamplePcm { render(&take, &heard, &edits, &mut |_| true).unwrap() };
        for (semis, word) in [(7.0, "up-a-fifth"), (-7.0, "down-a-fifth"), (12.0, "up-an-octave"), (-12.0, "down-an-octave")] {
            for (formant, kept) in [(true, "formant-kept"), (false, "formant-moved")] {
                write(&format!("03-every-note-{word}-{kept}.wav"), &sing(every(semis * 100.0, formant, 1.0)).data, 1);
            }
        }
        write("04-every-note-flat.wav", &sing(every(0.0, true, 0.0)).data, 1);
        let song = crate::test_vocoder_song::tests::render_song(&phosphor_app::render::Song::of(&app.nav));
        write("05-the-song-as-it-exports.wav", &song, 2);
        eprintln!("listening files in {}", out.display());
    }

    /// **The vocal bounces to its notes as moved**: the bounced audio, heard
    /// again, sings the moved note where it was moved to.
    #[test]
    fn the_tuned_vocal_bounces_to_its_moved_notes() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-pitch-song-bounce");
        let path = saved_song(&dir);
        let mut app = opened(&path);
        let vocal = index(&app, "vocal");
        let wanted = vocal_notes(&app).unwrap().notes[1];
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = vocal;
        app.nav.track_selected = false;
        let tracks = app.nav.tracks.len();
        press(&mut app, KeyCode::Char('b'));
        assert!(app.bounce_job.is_some(), "b did not bounce the vocal: {:?}", app.live_status());
        finish_bounce(&mut app);
        assert_eq!(app.nav.tracks.len(), tracks + 1, "no bounced track: {:?}", app.live_status());
        let bounced = &app.nav.tracks[vocal + 1];
        let pcm = bounced.clips[0].audio.as_ref().and_then(|a| a.active_take()?.pcm.clone()).expect("the bounce holds no audio");
        let heard = phosphor_dsp::retune::analyse(&pcm, &mut |_| true).unwrap();
        let note = heard.notes.iter().find(|n| n.start < wanted.end && n.end > wanted.start).expect("the moved note was not in the bounce");
        let off = (note.centre - wanted.pitch()) * 100.0;
        assert!(off.abs() < 10.0, "the bounce sang the moved note {off:+.1}c from where it was moved");
    }
}
