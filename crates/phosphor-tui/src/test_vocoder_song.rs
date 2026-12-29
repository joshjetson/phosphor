//! A whole song around a vocoder: drums, a bass, chords, and a lead synth
//! sung by a recording on a muted voice track, with a compressor after the
//! vocoder on the same track ducking it to the kick — two keys on one
//! strip, each its own. Saved and opened, it exports exactly as it plays,
//! and its lead freezes exactly as it played live.

#[cfg(test)]
pub(crate) mod tests {
    use phosphor_app::render::{self, Progress, Song, Span};
    use phosphor_app::state::{AudioClip, AudioTake, Clip, FxInstance, FxType, InstrumentType};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::EngineConfig;
    use phosphor_plugin::pad_tap::PadRange;

    use crate::app::App;

    pub(crate) const RATE: u32 = 44_100;
    pub(crate) const BEAT: i64 = phosphor_core::transport::Transport::PPQ;
    pub(crate) const BAR: i64 = 4 * BEAT;
    pub(crate) const BARS: i64 = 4;
    /// The kick's note on the Drum Rack.
    pub(crate) const KICK: u8 = 36;

    /// A voice-like recording: a 140 Hz buzz in syllables three times a
    /// second, gliding a little, as a sung line does.
    pub(crate) fn write_voice(path: &std::path::Path, seconds: f64) {
        let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        let mut phase = 0.0f64;
        for n in 0..(seconds * f64::from(RATE)) as usize {
            let t = n as f64 / f64::from(RATE);
            let syllable = 0.5 - 0.5 * (std::f64::consts::TAU * 3.0 * t).cos();
            phase += (140.0 + 20.0 * (std::f64::consts::TAU * 0.5 * t).sin()) / f64::from(RATE);
            let buzz: f64 = (1..=24).map(|k| (std::f64::consts::TAU * f64::from(k) * phase).sin() / f64::from(k)).sum();
            w.write_sample((0.3 * syllable * buzz * 20_000.0).clamp(-32_000.0, 32_000.0) as i32).unwrap();
        }
        w.finalize().unwrap();
    }

    pub(crate) fn notes(notes: &[(u8, i64, i64)]) -> Vec<NoteSnapshot> {
        notes.iter().map(|&(note, start, len)| NoteSnapshot::new(note, 100, start, len)).collect()
    }

    /// A new instrument track called `name`, playing `clip` every bar.
    pub(crate) fn track(app: &mut App, instrument: InstrumentType, name: &str, bar: impl Fn(i64) -> Vec<NoteSnapshot>) -> usize {
        app.create_instrument_track(instrument);
        let index = app.nav.track_cursor;
        let t = &mut app.nav.tracks[index];
        t.name = name.into();
        t.clips = (0..BARS).map(|b| Clip::of_notes(b * BAR, BAR, bar(b))).collect();
        index
    }

    /// The song, saved in `dir` as `song.phos` with its voice beside it.
    /// Answers the path and the lead's place.
    pub(crate) fn full_song(dir: &std::path::Path, voice_wav: Option<&std::path::Path>) -> (std::path::PathBuf, usize) {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        let roots = [57u8, 53, 48, 55]; // A F C G
        let drums = track(&mut app, InstrumentType::DrumRack, "drums", |_| {
            let mut n: Vec<(u8, i64, i64)> = (0..4).map(|b| (KICK, b * BEAT, BEAT / 4)).collect();
            n.extend([(38, BEAT, BEAT / 4), (38, 3 * BEAT, BEAT / 4)]);
            n.extend((0..8).map(|e| (42, e * BEAT / 2, BEAT / 8)));
            notes(&n)
        });
        track(&mut app, InstrumentType::Synth, "bass", |b| notes(&[(roots[b as usize] - 24, 0, BAR)]));
        let triad = |b: i64, octave: i8| {
            let r = roots[b as usize] as i8 + 12 * octave;
            let minor = matches!(b, 0);
            notes(&[(r as u8, 0, BAR), ((r + if minor { 3 } else { 4 }) as u8, 0, BAR), ((r + 7) as u8, 0, BAR)])
        };
        track(&mut app, InstrumentType::Juno60, "chords", |b| triad(b, -1));
        let lead = track(&mut app, InstrumentType::Synth, "lead", |b| triad(b, 0));

        // The voice: a recording on an audio track, muted, as the setup
        // leaves one.
        let wav = dir.join("voice.wav");
        match voice_wav {
            Some(from) => drop(std::fs::copy(from, &wav).unwrap()),
            None => write_voice(&wav, (BARS * 2) as f64),
        }
        app.create_audio_track();
        let voice = app.nav.track_cursor;
        let take = AudioTake { path: "voice.wav".into(), pcm: Some(phosphor_app::sampler::wav::load_wav(&wav).unwrap()), skip: 0 };
        app.nav.tracks[voice].name = "voice".into();
        app.nav.tracks[voice].clips = vec![Clip::of_audio(0, BARS * BAR, AudioClip::of_take(take))];
        app.nav.tracks[voice].muted = true;

        // The lead: the vocoder sung by the voice, then a compressor after
        // it ducking to the kick.
        let ids = |i: usize| app.nav.tracks[i].mixer_id;
        let mut vocoder = FxInstance::new(FxType::Vocoder, phosphor_app::fx::default_params(FxType::Vocoder));
        vocoder.key.source = ids(voice);
        let mut duck = FxInstance::new(FxType::Compressor, phosphor_app::fx::default_params(FxType::Compressor));
        duck.params[phosphor_dsp::fx::compressor::PARAM_THRESHOLD_DB] = -40.0;
        duck.params[phosphor_dsp::fx::compressor::PARAM_RATIO] = 75.0;
        duck.key.source = ids(drums);
        duck.key.pad = Some(PadRange::note(KICK));
        app.nav.tracks[lead].fx_chain = vec![vocoder, duck];

        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));
        (path, lead)
    }

    pub(crate) fn render_song(song: &Song) -> Vec<f32> {
        let mut out = Vec::new();
        render::render(song, Span { start: 0, end: BARS * BAR, tail: false }, RATE, 1, &Progress::default(), |b| {
            out.extend_from_slice(b);
            Ok(())
        })
        .expect("the render finishes");
        out
    }

    pub(crate) fn opened(path: &std::path::Path) -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        app.do_load(&path.display().to_string());
        crate::test_support::settle_stretch(&mut app);
        app
    }

    /// **The song opens as it was saved** — both keys on the lead, each its
    /// own — **and exports exactly as it plays.**
    #[test]
    fn the_vocoder_song_exports_as_it_plays() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-vocoder-song-export");
        let (path, lead) = full_song(&dir, None);
        let app = opened(&path);
        let chain = &app.nav.tracks[lead].fx_chain;
        let kinds: Vec<FxType> = chain.iter().map(|f| f.fx_type).collect();
        assert_eq!(kinds, [FxType::Vocoder, FxType::Compressor], "the vocoder is not before the ducker");
        let id = |name: &str| app.nav.tracks.iter().find(|t| t.name == name).and_then(|t| t.mixer_id);
        assert_eq!(chain[0].key.source, id("voice"));
        assert_eq!((chain[1].key.source, chain[1].key.pad), (id("drums"), Some(PadRange::note(KICK))));
        crate::test_engine_build::tests::hold_export_to_playback(&path, |_| {});
    }

    /// **Each part is heard**: the vocoder changes the lead, and the ducker
    /// changes it again, on the kick.
    #[test]
    fn the_vocoder_and_the_ducker_both_work() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-vocoder-song-parts");
        let (path, lead) = full_song(&dir, None);
        let app = opened(&path);
        let song = Song::of(&app.nav);
        let full = render_song(&song);
        let without = |slot: usize| {
            let mut s = song.clone();
            s.tracks[lead].fx_chain[slot].bypass = true;
            render_song(&s)
        };
        let differ = |a: &[f32], b: &[f32]| a.iter().zip(b).filter(|(x, y)| (*x - *y).abs() > 1e-3).count();
        assert!(differ(&full, &without(0)) > full.len() / 20, "the vocoder did little");
        assert!(differ(&full, &without(1)) > full.len() / 100, "the ducker did little");
    }

    /// **The lead freezes to what it played**: the stem brings both its
    /// keys, the voice and the kick, and the frozen lead plays sample for
    /// sample what the vocoder and the ducker did live.
    #[test]
    fn the_vocoder_song_freezes_as_it_plays() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-vocoder-song-freeze");
        let (path, lead) = full_song(&dir, None);
        let app = opened(&path);
        let song = Song::of(&app.nav);
        let live = render_song(&song);
        let frozen = phosphor_app::freeze::Job::new(
            &song.tracks,
            lead,
            (&song.tempo, &app.nav.chords, &song.chords),
            RATE,
            &path,
        )
        .unwrap()
        .run(&Progress::default())
        .unwrap();
        let mut frozen_song = song.clone();
        frozen_song.tracks[lead].frozen = Some(frozen);
        frozen_song.tracks[lead].fx_chain.clear();
        let played = render_song(&frozen_song);
        assert!(live.iter().filter(|s| s.abs() > 0.01).count() > live.len() / 10, "the song is mostly silence");
        let first = live.iter().zip(&played).position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(first, None, "the frozen lead left the live one at sample {first:?}");
    }
}
