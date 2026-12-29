//! A whole song on the everyday effects: a pad whose filter sweeps open
//! over four bars on an automation lane, drums through the saturator, a
//! snare roll gated open only by the kick, a bass made mono below 120 Hz by
//! the utility, and a recorded texture widened by another. Saved and
//! opened it comes back as it was, exports exactly as it plays, and the pad
//! freezes exactly as it played live.

#[cfg(test)]
mod tests {
    use phosphor_app::envelope::{self, Param};
    use phosphor_app::lfo::Target;
    use phosphor_app::render::{Progress, Song};
    use phosphor_app::state::{AudioClip, AudioTake, Clip, FxInstance, FxType, InstrumentType};
    use phosphor_core::EngineConfig;
    use phosphor_plugin::pad_tap::PadRange;

    use crate::app::App;
    use crate::test_vocoder_song::tests::{notes, opened, render_song, track, write_voice, BAR, BARS, BEAT, KICK, RATE};

    fn fx(fx_type: FxType, settings: &[(usize, f32)]) -> FxInstance {
        let mut params = phosphor_app::fx::default_params(fx_type);
        for &(index, value) in settings {
            params[index] = value;
        }
        FxInstance::new(fx_type, params)
    }

    /// The song, saved in `dir`; answers its path.
    fn everyday_song(dir: &std::path::Path) -> std::path::PathBuf {
        use phosphor_dsp::fx::{filter, gate, saturator, utility};
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        let roots = [57u8, 53, 48, 55];
        let drums = track(&mut app, InstrumentType::DrumRack, "drums", |_| {
            let mut n: Vec<(u8, i64, i64)> = (0..4).map(|b| (KICK, b * BEAT, BEAT / 4)).collect();
            n.extend((0..8).map(|e| (42, e * BEAT / 2, BEAT / 8)));
            notes(&n)
        });
        // A snare on every sixteenth: only the gate, opened by the kick,
        // lets the ones on the beat through.
        let snare = track(&mut app, InstrumentType::DrumRack, "snare", |_| notes(&(0..16).map(|s| (38, s * BEAT / 4, BEAT / 8)).collect::<Vec<_>>()));
        // A Juno, whose chorus spreads the bass across the field: what the
        // utility folds back to the middle below 120 Hz.
        let bass = track(&mut app, InstrumentType::Juno60, "bass", |b| notes(&[(roots[b as usize] - 24, 0, BAR)]));
        let pad = track(&mut app, InstrumentType::Juno60, "pad", |b| {
            let r = roots[b as usize];
            notes(&[(r - 12, 0, BAR), (r - 8, 0, BAR), (r - 5, 0, BAR)])
        });
        let wav = dir.join("texture.wav");
        write_voice(&wav, (BARS * 2) as f64);
        app.create_audio_track();
        let texture = app.nav.track_cursor;
        let take = AudioTake { path: "texture.wav".into(), pcm: Some(phosphor_app::sampler::wav::load_wav(&wav).unwrap()), skip: 0 };
        app.nav.tracks[texture].name = "texture".into();
        app.nav.tracks[texture].clips = vec![Clip::of_audio(0, BARS * BAR, AudioClip::of_take(take))];

        let drums_id = app.nav.tracks[drums].mixer_id;
        app.nav.tracks[drums].fx_chain = vec![fx(FxType::Saturator, &[(saturator::PARAM_MODE, 3.0), (saturator::PARAM_DRIVE, 18.0)])];
        let mut keyed = fx(FxType::Gate, &[(gate::PARAM_THRESHOLD, -30.0), (gate::PARAM_HOLD, 30.0), (gate::PARAM_RELEASE, 40.0)]);
        keyed.key.source = drums_id;
        keyed.key.pad = Some(PadRange::note(KICK));
        app.nav.tracks[snare].fx_chain = vec![keyed];
        app.nav.tracks[bass].fx_chain = vec![fx(FxType::Utility, &[(utility::PARAM_BASS_MONO, 1.0), (utility::PARAM_BASS_HZ, 120.0), (utility::PARAM_WIDTH, 130.0)])];
        app.nav.tracks[texture].fx_chain = vec![fx(FxType::Utility, &[(utility::PARAM_WIDTH, 170.0), (utility::PARAM_GAIN, -6.0)])];
        app.nav.tracks[pad].fx_chain = vec![fx(FxType::Filter, &[(filter::PARAM_RESONANCE, 45.0), (filter::PARAM_DRIVE, 4.0)])];
        // The sweep: the cutoff drawn from low to nearly open across the
        // four bars.
        let lane = envelope::show_param(&mut app.nav.tracks[pad], Param::Control(Target::Effect { slot: 0, param: filter::PARAM_CUTOFF })).unwrap();
        let points = app.nav.tracks[pad].automation.get_mut(lane).unwrap();
        points.write(0, 0.25);
        points.write(BARS * BAR, 0.9);

        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));
        path
    }

    fn index(app: &App, name: &str) -> usize {
        app.nav.tracks.iter().position(|t| t.name == name).unwrap_or_else(|| panic!("no {name}"))
    }

    /// **It opens as it was saved** — every effect, every key, the lane —
    /// **and exports exactly as it plays**, the lane moving the cutoff in
    /// both.
    #[test]
    fn the_everyday_song_exports_as_it_plays() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-everyday-song-export");
        let path = everyday_song(&dir);
        let app = opened(&path);
        let kinds = |name: &str| app.nav.tracks[index(&app, name)].fx_chain.iter().map(|f| f.fx_type).collect::<Vec<_>>();
        assert_eq!(kinds("drums"), [FxType::Saturator]);
        assert_eq!(kinds("snare"), [FxType::Gate]);
        assert_eq!(kinds("bass"), [FxType::Utility]);
        assert_eq!(kinds("pad"), [FxType::Filter]);
        let snare = &app.nav.tracks[index(&app, "snare")].fx_chain[0];
        assert_eq!((snare.key.source, snare.key.pad), (app.nav.tracks[index(&app, "drums")].mixer_id, Some(PadRange::note(KICK))));
        assert!(app.nav.tracks[index(&app, "pad")].automation.iter().any(|l| l.points.len() == 2), "the sweep's lane did not come back");
        crate::test_engine_build::tests::hold_export_to_playback(&path, |_| {});
    }

    /// **Each effect is heard**: bypassing any one changes the song.
    #[test]
    fn every_effect_in_it_is_heard() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-everyday-song-parts");
        let path = everyday_song(&dir);
        let app = opened(&path);
        let song = Song::of(&app.nav);
        let full = render_song(&song);
        for name in ["drums", "snare", "bass", "pad", "texture"] {
            let mut s = song.clone();
            s.tracks[index(&app, name)].fx_chain[0].bypass = true;
            let without = render_song(&s);
            let differ = full.iter().zip(&without).filter(|(a, b)| (*a - *b).abs() > 1.0e-3).count();
            assert!(differ > full.len() / 200, "bypassing {name}'s effect changed only {differ} samples");
        }
    }

    /// **The swept pad freezes to what it played**, its lane and all.
    #[test]
    fn the_swept_pad_freezes_as_it_plays() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-everyday-song-freeze");
        let path = everyday_song(&dir);
        let app = opened(&path);
        let song = Song::of(&app.nav);
        let pad = index(&app, "pad");
        let live = render_song(&song);
        let frozen = phosphor_app::freeze::Job::new(&song.tracks, pad, (&song.tempo, &app.nav.chords, &song.chords), RATE, &path)
            .unwrap()
            .run(&Progress::default())
            .unwrap();
        let mut frozen_song = song.clone();
        frozen_song.tracks[pad].frozen = Some(frozen);
        frozen_song.tracks[pad].fx_chain.clear();
        frozen_song.tracks[pad].automation = Default::default();
        let played = render_song(&frozen_song);
        let first = live.iter().zip(&played).position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(first, None, "the frozen pad left the live one at sample {first:?}");
    }
}
