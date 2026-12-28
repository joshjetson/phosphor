//! The wingman, driven the way the front end drives it: added from the
//! menu, pointed, retargeted, switched, copied, undone, saved, its source
//! deleted and brought back — and what it lights, as heard.

#[cfg(test)]
mod tests {
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::transport::{Transport, TransportSnapshot};
    use phosphor_core::EngineConfig;
    use phosphor_dsp::fx::pitch::{PARAM_MIX, PARAM_SEMI};

    use crate::app::App;
    use crate::state::{Clip, ConfirmKind, FxInstance, FxType, InstrumentType, MidiFxType};

    const BAR: i64 = Transport::PPQ * 4;

    fn bits(pitches: &[u8]) -> u128 {
        pitches.iter().fold(0, |b, &p| b | 1u128 << p)
    }

    /// Am7 for a bar, then D9 for a bar.
    const AM7: [u8; 4] = [57, 60, 64, 67];
    const D9: [u8; 5] = [50, 54, 57, 60, 64];

    /// A song of two tracks: chords with Am7 then D9, and a bass with an
    /// empty clip, open in the roll.
    fn song() -> (App, usize, usize) {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        let chords = app.nav.track_cursor;
        app.nav.tracks[chords].name = "Chords".into();
        let notes = AM7
            .iter()
            .map(|&p| NoteSnapshot::new(p, 100, 0, BAR))
            .chain(D9.iter().map(|&p| NoteSnapshot::new(p, 100, BAR, BAR)))
            .collect();
        app.nav.tracks[chords].clips.push(Clip::of_notes(0, 2 * BAR, notes));
        app.create_instrument_track(InstrumentType::Synth);
        let bass = app.nav.track_cursor;
        app.nav.tracks[bass].name = "Bass".into();
        app.nav.tracks[bass].clips.push(Clip::of_notes(0, 2 * BAR, Vec::new()));
        app.nav.open_clip_view(bass, 0);
        (app, chords, bass)
    }

    fn at(app: &App, tick: i64) -> TransportSnapshot {
        TransportSnapshot { playing: true, position_ticks: tick, ..app.engine.transport.snapshot() }
    }

    /// The wingman's reading at `tick`, the song playing.
    fn read(app: &mut App, tick: i64) -> phosphor_app::wingman::View {
        let snap = at(app, tick);
        app.follow_wingman(&snap);
        app.nav.wingman.view().clone()
    }

    fn source_name(app: &App, ti: usize) -> Option<String> {
        phosphor_app::wingman::sources::of_track(&app.nav.tracks[ti]).map(|s| s.name.clone())
    }

    fn index_of(app: &App, name: &str) -> usize {
        app.nav.tracks.iter().position(|t| t.name == name).unwrap()
    }

    fn shifter(semi: f32) -> FxInstance {
        let mut params = phosphor_app::fx::default_params(FxType::PitchShifter);
        params[PARAM_SEMI] = semi;
        params[PARAM_MIX] = 100.0;
        FxInstance::new(FxType::PitchShifter, params)
    }

    /// From the add menu, the wingman lands last in the rack, pointed at
    /// the chords above, as one undo step that redo brings back pointed.
    #[test]
    fn the_menu_adds_it_aimed_at_the_chords() {
        let (mut app, _, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Arp);
        app.nav.fx_menu.cursor = FxType::ALL.len() + MidiFxType::ALL.iter().position(|&t| t == MidiFxType::Wingman).unwrap();
        app.nav.fx_menu.midi = true;
        app.fx_menu_choose();
        let rack: Vec<MidiFxType> = app.nav.tracks[bass].midi_fx.iter().map(|s| s.fx_type).collect();
        assert_eq!(rack, vec![MidiFxType::Arp, MidiFxType::Wingman], "the wingman is not last");
        assert_eq!(source_name(&app, bass).as_deref(), Some("Chords"));
        app.perform_undo();
        assert_eq!(app.nav.tracks[bass].midi_fx.len(), 1, "undo left the wingman");
        app.perform_redo();
        assert_eq!(source_name(&app, bass).as_deref(), Some("Chords"), "redo lost the source");
        // A second one is refused: one a track.
        app.add_midi_fx(bass, MidiFxType::Wingman);
        assert_eq!(app.nav.tracks[bass].midi_fx.len(), 2);
    }

    /// Playing, the keys are the chord's, named, with the next one named a
    /// beat before it comes and not sooner.
    #[test]
    fn it_lights_the_chord_and_names_the_next() {
        let (mut app, _, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        let view = read(&mut app, 100);
        assert!(view.lit);
        assert_eq!(view.keys, bits(&AM7));
        assert_eq!(view.chord.as_deref(), Some("Am7"));
        assert_eq!(view.next, None, "the next chord was named a bar early");
        let view = read(&mut app, BAR - Transport::PPQ / 2);
        assert_eq!(view.next.as_deref(), Some("D9"));
        let view = read(&mut app, BAR + 10);
        assert_eq!(view.keys, bits(&D9));
        assert_eq!(view.chord.as_deref(), Some("D9"));
        let view = read(&mut app, 3 * BAR);
        assert_eq!((view.keys, view.chord), (0, None), "silence lit something");
    }

    /// A pitch shifter up three on the chords moves the keys and the name
    /// up three; the same shifter on the bass moves them back, so the keys
    /// are the keys to press.
    #[test]
    fn it_lights_what_is_heard() {
        let (mut app, chords, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.nav.tracks[chords].fx_chain.push(shifter(3.0));
        let view = read(&mut app, 100);
        assert_eq!(view.keys, bits(&AM7) << 3);
        assert_eq!(view.chord.as_deref(), Some("Cm7"));
        app.nav.tracks[bass].fx_chain.push(shifter(3.0));
        let view = read(&mut app, 100);
        assert_eq!(view.keys, bits(&AM7), "the bass's own shift was not taken back");
        assert_eq!(view.chord.as_deref(), Some("Cm7"), "the name is the chord heard");
        app.nav.tracks[chords].fx_chain[0].bypass = true;
        assert_eq!(read(&mut app, 100).keys, bits(&AM7) >> 3);
    }

    /// The source follows the clips as they change, and the switch hides
    /// the lights.
    #[test]
    fn it_follows_edits_and_its_switch() {
        let (mut app, chords, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        assert_eq!(read(&mut app, 100).keys, bits(&AM7));
        let before = app.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackClips { track_idx: chords });
        app.nav.tracks[chords].clips[0].notes.retain(|n| n.note != 67);
        app.nav.commit_undo(before, "edit");
        assert_eq!(read(&mut app, 100).keys, bits(&[57, 60, 64]), "an edit was not seen");
        app.set_midi_fx_bypass(bass, 0, true);
        assert!(!read(&mut app, 100).lit, "a switched-off wingman lit keys");
    }

    /// h/l steps the source through the instrument tracks it can light —
    /// never the bass itself, never an audio track — as an undo step.
    #[test]
    fn the_source_steps_and_undoes() {
        let (mut app, _, bass) = song();
        app.create_instrument_track(InstrumentType::Synth);
        let lead = app.nav.track_cursor;
        app.nav.tracks[lead].name = "Lead".into();
        app.create_audio_track();
        app.nav.track_cursor = bass;
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.step_wingman_source(0, 1);
        assert_eq!(source_name(&app, bass).as_deref(), Some("Lead"));
        app.step_wingman_source(0, 1);
        assert_eq!(source_name(&app, bass).as_deref(), Some("Chords"), "it should wrap, skipping audio and itself");
        app.perform_undo();
        assert_eq!(source_name(&app, bass).as_deref(), Some("Lead"), "undo did not take the step back");
    }

    /// Copied and pasted, it keeps its source; pasted onto its own source
    /// it picks another rather than light its own keys.
    #[test]
    fn a_pasted_wingman_keeps_or_repicks_its_source() {
        let (mut app, chords, bass) = song();
        app.create_instrument_track(InstrumentType::Synth);
        let lead = app.nav.track_cursor;
        app.nav.track_cursor = bass;
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.copy_midi_fx(0);
        app.nav.track_cursor = lead;
        app.paste_midi_fx();
        assert_eq!(source_name(&app, lead).as_deref(), Some("Chords"));
        app.nav.track_cursor = chords;
        app.paste_midi_fx();
        assert_ne!(source_name(&app, chords).as_deref(), Some("Chords"), "it lights its own track");
    }

    /// The source deleted, the wingman says so and lights nothing; undo
    /// brings the track back and the wingman finds it again.
    #[test]
    fn a_deleted_source_is_missing_until_undo_brings_it_back() {
        let (mut app, chords, _) = song();
        let bass = index_of(&app, "Bass");
        app.add_midi_fx(bass, MidiFxType::Wingman);
        app.nav.track_cursor = chords;
        app.nav.confirm_modal.kind = ConfirmKind::DeleteTrack;
        app.execute_delete(ConfirmKind::DeleteTrack);
        let bass = index_of(&app, "Bass");
        app.nav.open_clip_view(bass, 0);
        assert!(!read(&mut app, 100).lit);
        let source = phosphor_app::wingman::sources::of_track(&app.nav.tracks[bass]).cloned().unwrap();
        assert_eq!(app.source_label(&source), "Chords (missing)");
        app.perform_undo();
        let bass = index_of(&app, "Bass");
        app.nav.open_clip_view(bass, 0);
        let view = read(&mut app, 100);
        assert!(view.lit, "undo did not find the source again");
        assert_eq!(view.keys, bits(&AM7));
    }

    /// Saved and opened, the wingman points at the same track.
    #[test]
    fn the_source_survives_a_save() {
        let (mut app, _, bass) = song();
        app.add_midi_fx(bass, MidiFxType::Wingman);
        let dir = std::env::temp_dir().join(format!("phosphor-wingman-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song.phos");
        app.do_save(path.to_str().unwrap());
        let mut opened = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        opened.do_load(path.to_str().unwrap());
        let bass = index_of(&opened, "Bass");
        assert_eq!(source_name(&opened, bass).as_deref(), Some("Chords"));
        opened.nav.open_clip_view(bass, 0);
        assert_eq!(read(&mut opened, 100).keys, bits(&AM7));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A drum kit's rows are sounds: no wingman there.
    #[test]
    fn a_drum_kit_refuses_it() {
        let (mut app, _, _) = song();
        app.create_instrument_track(InstrumentType::DrumRack);
        let drums = app.nav.track_cursor;
        app.add_midi_fx(drums, MidiFxType::Wingman);
        assert!(app.nav.tracks[drums].midi_fx.is_empty());
    }
}
