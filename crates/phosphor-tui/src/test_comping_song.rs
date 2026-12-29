//! A whole song made the way the comping feature is meant to be used,
//! through the real keys, the real mixer and the real recorder: a vocal
//! line loop-recorded in four takes (a fed input, a different voice each
//! pass), comped from three of them, one bar fixed with a punch-in, a
//! synth part's bar re-recorded with a MIDI punch — then saved, opened
//! again, exported exactly as it plays, and undone all the way back and
//! redone.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use crossterm::event::KeyCode;
    use phosphor_app::audio_track::recorder::{Event, TrackWriter};
    use phosphor_app::state::comp::Comp;
    use phosphor_app::state::punch::Punch;
    use phosphor_app::state::{Clip, InstrumentType, Pane, TrackElement};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::engine::VuLevels;
    use phosphor_core::mixer::{clip_snapshot_channel, Mixer, MixerCommand, Takes};
    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_midi::message::{MidiMessage, MidiMessageType};

    use crate::app::App;
    use crate::test_support::{press, press_shift, screen};

    const RATE: u32 = 44_100;
    const BLOCK: usize = 470;
    const BAR: i64 = Transport::PPQ * 4;
    /// A bar at 120 bpm: two seconds.
    const BAR_FRAMES: u64 = 2 * RATE as u64;
    /// The vocal's loop, two bars a pass.
    const PASS_FRAMES: u64 = 2 * BAR_FRAMES;

    /// The singer: a different voice each pass — a pitch and a level of
    /// its own — so every take says which pass it was.
    fn voice(frame: u64, pass: u64) -> f32 {
        let t = frame as f64 / f64::from(RATE);
        let pitch = 196.0 + 49.0 * pass as f64;
        let syllable = 0.5 - 0.5 * (std::f64::consts::TAU * 3.0 * t).cos();
        ((std::f64::consts::TAU * pitch * t).sin() * syllable * (0.15 + 0.05 * pass as f64)) as f32
    }

    fn note(on: bool, note: u8) -> MidiMessage {
        let (kind, status) = if on {
            (MidiMessageType::NoteOn { channel: 0, note, velocity: 100 }, 0x90)
        } else {
            (MidiMessageType::NoteOff { channel: 0, note, velocity: 0 }, 0x80)
        };
        MidiMessage { received_micros: None, message_type: kind, raw: [status, note, if on { 100 } else { 0 }], len: 3 }
    }

    /// The app, its mixer as the device would run it, and the vocal's
    /// recorder writing into the song's folder.
    struct Studio {
        app: App,
        mixer: Mixer,
        transport: Arc<Transport>,
        takes: Takes,
        writer: TrackWriter,
        folder: PathBuf,
        /// The voice the input carries now: which pass.
        pass: u64,
        fed: u64,
        keys: usize,
        vocal: usize,
    }

    impl Studio {
        fn new(path: &Path) -> Self {
            let mut app = App::new(EngineConfig { buffer_size: BLOCK as u32, sample_rate: RATE }, false, false);
            let rx = app.mixer_rx.clone().expect("a headless app keeps the command receiver");
            let (clip_tx, takes) = clip_snapshot_channel();
            let mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 4096);
            let transport = app.engine.transport.clone();
            // A synth part, a note on every beat for four bars.
            app.create_instrument_track(InstrumentType::Synth);
            let keys = app.nav.track_cursor;
            app.nav.tracks[keys].name = "keys".into();
            let beats: Vec<NoteSnapshot> = (0..16).map(|b| NoteSnapshot::new(60 + (b % 4) as u8, 90, b * Transport::PPQ, Transport::PPQ / 2)).collect();
            app.nav.tracks[keys].clips = vec![Clip::of_notes(0, BAR * 4, beats)];
            app.create_audio_track();
            let vocal = app.nav.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
            app.nav.tracks[vocal].name = "vocal".into();
            app.nav.sync_tracks_to_audio();
            assert!(app.do_save(&path.display().to_string()));
            let folder = phosphor_app::sampler::sidecar::sidecar_dir(path);
            std::fs::create_dir_all(&folder).unwrap();
            let id = app.nav.tracks[vocal].mixer_id.unwrap();
            let (tap, reader, _keep) = phosphor_core::record_tap::record_tap(RATE);
            let _ = app.engine.shared.mixer_command_tx.send(MixerCommand::SetRecordTap { track_id: id, tap });
            app.nav.focused_pane = Pane::Tracks;
            let mut studio = Self { app, mixer, transport, takes, writer: TrackWriter::new(id, reader), folder, pass: 0, fed: 0, keys, vocal };
            studio.settle();
            studio
        }

        fn settle(&mut self) {
            for _ in 0..1000 {
                if self.app.mixer_rx.as_ref().is_some_and(crossbeam_channel::Receiver::is_empty) {
                    return;
                }
                self.mixer.process(&mut [], &[], &self.transport);
            }
            panic!("the command queue never drained");
        }

        /// One block: the voice in, `midi` at its top, and whatever the
        /// recorder and the mixer hand back landed as the app lands it.
        fn block(&mut self, midi: &[MidiMessage]) {
            self.settle();
            let input = self.mixer.input_block(BLOCK);
            for (i, pair) in input.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let v = voice(self.fed + i as u64, self.pass);
                *pair = [v, v];
            }
            let mut out = vec![0.0f32; BLOCK * 2];
            self.mixer.process(&mut out, midi, &self.transport);
            self.transport.advance(BLOCK as u32, RATE);
            self.fed += BLOCK as u64;
            self.collect();
        }

        fn collect(&mut self) {
            for event in self.writer.service(&self.folder, Some(0), RATE) {
                if let Event::Landed(landed) = event {
                    self.app.land_audio_take(landed);
                }
            }
            while let Ok(snap) = self.takes.try_recv() {
                let recording = self.transport.is_recording();
                self.app.receive_take(snap, recording);
            }
        }

        /// Blocks for `frames`, the voice changing with each pass of the
        /// loop as it goes round.
        fn run(&mut self, frames: u64, midi: impl Fn(i64) -> Vec<MidiMessage>) {
            let mut done = 0;
            let mut last = self.transport.position_ticks();
            while done < frames {
                let at = self.transport.position_ticks();
                if at < last {
                    self.pass += 1;
                }
                last = at;
                let m = midi(at);
                self.block(&m);
                done += BLOCK as u64;
            }
        }

        /// Stopped, and the recorder given the round trip's tail.
        fn stop(&mut self) {
            press_shift(&mut self.app, 'R');
            for _ in 0..(RATE as usize / 2 / BLOCK) {
                self.block(&[]);
            }
        }

        fn on(&mut self, track: usize) {
            self.app.nav.focused_pane = Pane::Tracks;
            self.app.nav.track_cursor = track;
            self.app.nav.track_selected = true;
            self.app.nav.track_element = TrackElement::Label;
        }

        fn brace(&mut self, from: i64, to: i64) {
            self.app.edit_loop_range(|l, _| l.set_region(from, to));
        }

        fn plays(&self) -> Vec<(i64, i64, usize)> {
            let clips = &self.app.nav.tracks[self.vocal].clips;
            let comp = Comp::of(clips, 0, &self.app.nav.tempo).unwrap();
            comp.stretches(clips).into_iter().map(|s| (s.from, s.to, s.take)).collect()
        }
    }

    /// The song as a fingerprint: every clip of every track, where it is,
    /// its notes, and an audio clip's takes, the one it plays and its
    /// fades — what undo and redo must put back exactly.
    fn fingerprint(app: &App) -> String {
        app.nav
            .tracks
            .iter()
            .map(|t| {
                let clips: Vec<String> = t
                    .clips
                    .iter()
                    .map(|c| {
                        // A path is the same file whichever separator it
                        // is written with: Windows keeps `\` in memory and
                        // the song file stores the portable `/`.
                        let portable = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
                        let audio = c.audio.as_ref().map(|a| (a.takes.iter().map(|k| portable(k.path.as_ref())).collect::<Vec<_>>(), a.active, a.trim, a.fades));
                        let notes: Vec<_> = c.notes.iter().map(|n| (n.note, n.start_tick, n.duration_ticks)).collect();
                        format!("{}+{} {notes:?} {audio:?}", c.start_tick, c.length_ticks)
                    })
                    .collect();
                format!("{}: {clips:?}", t.name)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn make_the_song(dir: &Path) -> (Studio, PathBuf) {
        let path = dir.join("comped.phos");
        let mut s = Studio::new(&path);
        let (keys, vocal) = (s.keys, s.vocal);

        // ── Four passes of the vocal, looping two bars. ──
        s.on(vocal);
        s.app.brace_span(0, BAR * 2);
        press_shift(&mut s.app, 'R');
        assert!(s.transport.is_recording() && s.transport.is_looping());
        s.run(PASS_FRAMES * 4 + BAR_FRAMES / 4, |_| Vec::new());
        s.stop();
        // Stopped a beat into a fifth pass: that sliver is one u.
        let takes = |s: &Studio| s.app.nav.tracks[s.vocal].clips[0].audio.as_ref().unwrap().takes.len();
        assert_eq!(takes(&s), 5, "four passes and the start of a fifth, as takes");
        s.app.perform_undo();
        assert_eq!(takes(&s), 4, "u did not peel the fifth pass");
        assert_eq!(s.plays(), [(0, BAR * 2, 3)], "the newest pass does not play the whole loop");

        // ── Comp: take 1 for the first half bar, take 2 to the bar, the
        // fourth pass after — three takes, two seams. ──
        s.app.nav.track_element = TrackElement::Clip(0);
        press(&mut s.app, KeyCode::Enter);
        press(&mut s.app, KeyCode::Char('e'));
        assert!(s.app.nav.take_lanes.is_open(), "e did not open the takes");
        for _ in 0..3 {
            press(&mut s.app, KeyCode::Char('j'));
        }
        s.brace(0, BAR / 2);
        press(&mut s.app, KeyCode::Char('t'));
        press(&mut s.app, KeyCode::Char('k'));
        s.brace(BAR / 2, BAR);
        press(&mut s.app, KeyCode::Char('t'));
        assert_eq!(s.plays(), [(0, BAR / 2, 0), (BAR / 2, BAR, 1), (BAR, BAR * 2, 3)]);
        let shot = screen(&s.app, 140, 40);
        // The wide piece is labelled by its take; half a bar is too narrow
        // at this zoom to say.
        assert!(shot.contains("-- TAKES --") && shot.contains("t4"), "the comp does not read take by take:\n{shot}");
        press(&mut s.app, KeyCode::Esc);

        // ── A punch-in over bar 2: the loop off, a bar of pre-roll. ──
        s.app.nav.loop_editor.enabled = false;
        s.brace(BAR, BAR * 2);
        s.app.sync_loop_to_transport();
        s.app.step_punch(true);
        s.on(vocal);
        s.pass = 9;
        press_shift(&mut s.app, 'R');
        assert_eq!(s.transport.position_ticks(), 0, "the pre-roll does not start a bar before");
        assert!(!s.transport.is_looping());
        s.run(BAR_FRAMES * 3 + BAR_FRAMES / 4, |_| Vec::new());
        s.stop();
        assert_eq!(takes(&s), 5, "the punch is not a take of the comp");
        assert_eq!(s.plays(), [(0, BAR / 2, 0), (BAR / 2, BAR, 1), (BAR, BAR * 2, 4)], "the punch reached past bar 2");

        // ── A MIDI punch on the synth's bar 3, take mode new: a note in
        // the pre-roll and one after are not kept; bar 3 is re-played. ──
        s.brace(BAR * 2, BAR * 3);
        s.app.sync_loop_to_transport();
        s.app.nav.record_replace = true;
        // The singer is done: the vocal disarmed, or every armed audio
        // track records this punch too.
        s.on(vocal);
        press(&mut s.app, KeyCode::Char('r'));
        assert!(!s.app.nav.tracks[vocal].armed);
        s.on(keys);
        press_shift(&mut s.app, 'R');
        assert_eq!(s.transport.position_ticks(), BAR, "the synth's pre-roll is not bar 2");
        let strike = |at: i64| -> Vec<MidiMessage> {
            let hit = |tick: i64| (tick..tick + 13).contains(&at);
            if hit(BAR + BAR / 2) {
                vec![note(true, 50)]
            } else if hit(BAR * 2 + Transport::PPQ) {
                vec![note(true, 72)]
            } else if hit(BAR * 2 + Transport::PPQ * 2) {
                vec![note(false, 72)]
            } else if hit(BAR * 3 + Transport::PPQ) {
                vec![note(true, 74)]
            } else {
                Vec::new()
            }
        };
        s.run(BAR_FRAMES * 3, strike);
        s.stop();
        let notes: Vec<(u8, i64)> = s.app.nav.tracks[keys].clips.iter().flat_map(|c| c.notes.iter().map(move |n| (n.note, c.start_tick + n.start_tick))).collect();
        let in_bar3: Vec<_> = notes.iter().filter(|(_, t)| (BAR * 2..BAR * 3).contains(t)).collect();
        assert_eq!(in_bar3.len(), 1, "bar 3 holds {in_bar3:?}");
        assert_eq!(in_bar3[0].0, 72);
        assert_eq!(notes.len(), 13, "the punch took notes outside bar 3: {notes:?}");
        assert!(!notes.iter().any(|&(n, _)| n == 50 || n == 74), "a note outside the punch was kept");
        assert!(s.app.do_save(&path.display().to_string()));
        (s, path)
    }

    #[test]
    fn the_comped_song_saves_opens_exports_as_it_plays_and_undoes_all_the_way() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-comping-song");
        let (mut s, path) = make_the_song(&dir);
        let made = fingerprint(&s.app);

        // ── Opened again: the comp, its seams and the punch as saved. ──
        let mut opened = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        opened.do_load(&path.display().to_string());
        assert_eq!(fingerprint(&opened), made, "the song did not open as it was saved");
        assert_eq!(opened.nav.punch, Punch::On { pre_roll: 1 });
        let vocal = opened.nav.tracks.iter().position(|t| t.name == "vocal").unwrap();
        let clips = &opened.nav.tracks[vocal].clips;
        assert_eq!(clips.len(), 3);
        assert!(clips[1].audio.as_ref().unwrap().fades.crosses() && clips[2].audio.as_ref().unwrap().fades.crosses(), "a seam lost its crossfade");
        assert!(clips.iter().all(|c| c.audio.as_ref().unwrap().takes.iter().all(|t| t.pcm.is_some())), "a take did not load");

        // ── Export = playback, sample for sample. ──
        crate::test_engine_build::tests::hold_export_to_playback(&path, |_| {});

        // ── Undo deep: back to before the first take, then all the way
        // forward again, to exactly the song. ──
        let mut steps = 0;
        while s.app.nav.undo_stack.can_undo() {
            s.app.perform_undo();
            steps += 1;
            assert!(steps < 200, "the undo stack never ran out");
        }
        assert!(s.app.nav.tracks[s.vocal].clips.is_empty(), "undo left a take");
        assert_eq!(s.app.nav.tracks[s.keys].clips[0].notes.len(), 16, "undo did not give the synth part back");
        for _ in 0..steps {
            s.app.perform_redo();
        }
        assert_eq!(fingerprint(&s.app), made, "redo did not bring the song back exactly");
        assert!(steps >= 8, "only {steps} undo steps for the whole session");
    }
}
