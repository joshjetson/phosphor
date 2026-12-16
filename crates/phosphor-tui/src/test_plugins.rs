//! Plugins through the real application: sessions that hold them, slots
//! that keep their place when one cannot be played, and the panel.
//!
//! These drive the real `do_save` / `do_load`, because a session format is
//! only half of what keeps a song — the other half is the loader putting
//! it back on fresh tracks.

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::session::SessionFile;
    use crate::state::*;
    use phosphor_app::plugins;
    use phosphor_core::EngineConfig;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// A directory of this test's own, so two of them cannot race on a file.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-plugins-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("song.phos")
    }

    fn read(path: &std::path::Path) -> SessionFile {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// A song that uses a little of everything a session stores, and no
    /// plugin: reopened and saved, it is the same file — and nothing about
    /// plugins was written into it.
    ///
    /// Held from the second save, not the first: a brand-new track's
    /// selector knobs sit at 0.0 and a reopened one's at the centre of the
    /// same position, an old quirk of the selector format that settles on
    /// the first reopen and is not what this test is about.
    #[test]
    fn a_song_without_plugins_saves_back_byte_for_byte() {
        let path = scratch("bytes");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Prophet6);
        app.create_instrument_track(InstrumentType::DrumRack);
        let track = app.nav.track_cursor;
        app.nav.tracks[track].fx_chain.push(FxInstance::new(FxType::Reverb, phosphor_app::fx::default_params(FxType::Reverb)));
        app.nav.tracks[track].pan = -0.25;
        app.do_save(path.to_str().unwrap());

        let resave = || {
            let mut reopened = self::app();
            reopened.do_load(path.to_str().unwrap());
            reopened.do_save(path.to_str().unwrap());
            std::fs::read_to_string(&path).unwrap()
        };
        let settled = resave();
        let again = resave();
        assert_eq!(settled, again, "reopening and saving changed the file");
        assert!(!again.contains("\"plugin\""), "a song with no plugin wrote a plugin field:\n{again}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// An instrument and an effect a newer Phosphor wrote keep the track and
    /// the slot — clips, panel and all — and save back under the names they
    /// were read with. They used to be dropped, and the next save lost them
    /// for good.
    #[test]
    fn what_a_newer_phosphor_wrote_keeps_its_place_and_saves_back() {
        let path = scratch("newer");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.tracks[app.nav.track_cursor].fx_chain.push(FxInstance::new(FxType::Eq, vec![1.0, 2.0]));
        app.do_save(path.to_str().unwrap());

        // The file as a newer build would have written it.
        let mut file = read(&path);
        file.tracks[0].instrument_type = "theremin".into();
        file.tracks[0].synth_params = vec![0.1, 0.2, 0.3];
        file.tracks[0].fx[0].kind = "chorus".into();
        file.tracks[0].clips.push(crate::session::SessionClip {
            start_tick: 0,
            length_ticks: 3840,
            notes: Vec::new(),
            controls: Vec::new(),
        });
        std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        let track = reopened.nav.tracks.iter().find(|t| t.instrument_type.is_some()).expect("the track was dropped");
        let id = track.instrument_type.and_then(InstrumentType::plugin).expect("not kept as a stand-in");
        assert!(plugins::is_missing(id), "a theremin this build does not have is playable?");
        assert_eq!(track.synth_params, [0.1, 0.2, 0.3]);
        assert_eq!(track.clips.len(), 1);
        assert_eq!(track.fx_chain.len(), 1, "the unknown effect lost its slot");
        assert!(crate::ui::missing_reason(id).is_some_and(|r| r.contains("newer Phosphor")));

        reopened.do_save(path.to_str().unwrap());
        let again = read(&path);
        assert_eq!(again.tracks[0].instrument_type, "theremin");
        assert_eq!(again.tracks[0].synth_params, [0.1, 0.2, 0.3]);
        assert_eq!(again.tracks[0].fx[0].kind, "chorus");
        assert_eq!(again.tracks[0].fx[0].params, [1.0, 2.0]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A plugin that is not installed keeps its track and its effect slot,
    /// silent and red, and its saved state is written back untouched — the
    /// day it is installed again, the song sounds as it was left.
    #[test]
    fn a_missing_plugin_keeps_its_place_and_its_state() {
        use phosphor_app::plugins::session::SessionPlugin;
        let path = scratch("missing");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.do_save(path.to_str().unwrap());

        let block = |id: &str, state: &[u8]| SessionPlugin {
            format: plugins::Format::Clap,
            id: id.into(),
            name: "Nowhere".into(),
            vendor: "Tests".into(),
            version: "2.1".into(),
            path: "/nowhere/at/all.clap".into(),
            state: plugins::base64::encode(state),
            controller_state: String::new(),
        };
        let mut file = read(&path);
        file.tracks[0].instrument_type = "plugin".into();
        file.tracks[0].plugin = Some(block("test.missing.synth", b"synth state \x00\xff"));
        file.tracks[0].fx = vec![crate::session::SessionFx {
            kind: "plugin".into(),
            bypass: true,
            params: vec![0.5],
            chords: Vec::new(),
            chords_name: String::new(),
            plugin: Some(block("test.missing.verb", b"verb state")),
        }];
        std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();
        let written = read(&path);

        let mut reopened = self::app();
        reopened.do_load(path.to_str().unwrap());
        let track = reopened.nav.tracks.iter().find(|t| t.instrument_type.is_some()).unwrap();
        let id = track.instrument_type.and_then(InstrumentType::plugin).expect("dropped");
        assert!(plugins::is_missing(id));
        assert_eq!(&*track.plugin.as_ref().unwrap().state, b"synth state \x00\xff");
        assert!(crate::ui::missing_reason(id).is_some_and(|r| r.starts_with("Nowhere is missing")));

        reopened.do_save(path.to_str().unwrap());
        let again = read(&path);
        assert_eq!(again.tracks[0].plugin, written.tracks[0].plugin, "the instrument's state changed");
        assert_eq!(again.tracks[0].fx, written.tracks[0].fx, "the effect's slot changed");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// The headless export plays the same song the screen opens: a track
    /// whose plugin is missing is there, and silent, not left out.
    #[test]
    fn the_headless_song_keeps_a_track_whose_instrument_is_missing() {
        let path = scratch("headless");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::Rhodes);
        app.do_save(path.to_str().unwrap());
        let mut file = read(&path);
        file.tracks[0].instrument_type = "theremin".into();
        let restored = phosphor_app::session_load::restore(&file, path.parent().unwrap());
        assert_eq!(restored.unknown, 1);
        let tracks = phosphor_app::session_load::song_tracks(&file, restored);
        let instruments: Vec<_> = tracks.iter().filter(|t| t.instrument_type.is_some()).collect();
        assert_eq!(instruments.len(), 2);
        assert_eq!(instruments[1].mixer_id, Some(1), "the tracks after it kept their numbers");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
