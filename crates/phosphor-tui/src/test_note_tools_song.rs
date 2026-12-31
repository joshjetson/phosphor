//! A whole song made with the note tools, through the real keys, the real
//! mixer and the real recorder: a lead line played sloppily and recorded,
//! quantized at 70%; a hi-hat swung by the clip's groove, its velocity
//! ramped and humanized; a chord part strummed; a melody moved up an
//! octave and fitted to the song's key — then saved, opened again,
//! exported exactly as it plays, and undone all the way back and redone.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use crossterm::event::KeyCode;
    use phosphor_app::state::context_menu::Line;
    use phosphor_app::state::{Clip, ClipTab, ClipViewFocus, InstrumentType, Pane, PianoRollFocus, TrackElement};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::engine::VuLevels;
    use phosphor_core::groove::Groove;
    use phosphor_core::mixer::{clip_snapshot_channel, Mixer, Takes};
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_midi::message::{MidiMessage, MidiMessageType};

    use crate::app::App;
    use crate::test_support::{press, press_shift, screen};

    const RATE: u32 = 44_100;
    const BLOCK: usize = 470;
    const BAR: i64 = Transport::PPQ * 4;
    const EIGHTH: i64 = Transport::PPQ / 2;
    /// A bar at 120 bpm: two seconds.
    const BAR_FRAMES: u64 = 2 * RATE as u64;
    /// How late (or early) each of the lead's eighths was played.
    const SLOP: [i64; 8] = [37, -29, 44, -18, 31, -40, 22, -35];

    fn midi(on: bool, note: u8) -> MidiMessage {
        let (kind, status) = if on {
            (MidiMessageType::NoteOn { channel: 0, note, velocity: 100 }, 0x90)
        } else {
            (MidiMessageType::NoteOff { channel: 0, note, velocity: 0 }, 0x80)
        };
        MidiMessage { received_micros: None, message_type: kind, raw: [status, note, if on { 100 } else { 0 }], len: 3 }
    }

    /// The app and its mixer, as the device would run it.
    struct Studio {
        app: App,
        mixer: Mixer,
        transport: Arc<Transport>,
        takes: Takes,
        lead: usize,
        hats: usize,
        chords: usize,
        melody: usize,
    }

    impl Studio {
        fn new(path: &Path) -> Self {
            let mut app = App::new(EngineConfig { buffer_size: BLOCK as u32, sample_rate: RATE }, false, false);
            let rx = app.mixer_rx.clone().expect("a headless app keeps the command receiver");
            let (clip_tx, takes) = clip_snapshot_channel();
            let mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 4096);
            let transport = app.engine.transport.clone();
            let track = |app: &mut App, name: &str, notes: Vec<NoteSnapshot>| {
                app.create_instrument_track(InstrumentType::Synth);
                let t = app.nav.track_cursor;
                app.nav.tracks[t].name = name.into();
                if !notes.is_empty() {
                    app.nav.tracks[t].clips = vec![Clip::of_notes(0, 2 * BAR, notes)];
                }
                t
            };
            let lead = track(&mut app, "lead", Vec::new());
            // Sixteenths, soft to loud across two bars.
            let hats = track(
                &mut app,
                "hats",
                (0..32).map(|k| NoteSnapshot::new(42, if k == 31 { 120 } else if k == 0 { 40 } else { 90 }, k * 240, 120)).collect(),
            );
            // C major on each bar, a bar long.
            let chords = track(
                &mut app,
                "chords",
                [0, BAR].iter().flat_map(|&at| [48u8, 52, 55].map(|p| NoteSnapshot::new(p, 90, at, BAR))).collect(),
            );
            // A line with notes outside D dorian.
            let melody = track(
                &mut app,
                "melody",
                [61u8, 63, 66, 68, 70, 62].iter().enumerate().map(|(k, &p)| NoteSnapshot::new(p, 100, k as i64 * Transport::PPQ, Transport::PPQ)).collect(),
            );
            app.nav.sync_tracks_to_audio();
            assert!(app.do_save(&path.display().to_string()));
            app.nav.focused_pane = Pane::Tracks;
            let mut studio = Self { app, mixer, transport, takes, lead, hats, chords, melody };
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

        fn block(&mut self, midi: &[MidiMessage]) {
            self.settle();
            let mut out = vec![0.0f32; BLOCK * 2];
            self.mixer.process(&mut out, midi, &self.transport);
            self.transport.advance(BLOCK as u32, RATE);
            while let Ok(snap) = self.takes.try_recv() {
                let recording = self.transport.is_recording();
                self.app.receive_take(snap, recording);
            }
        }

        fn run(&mut self, frames: u64, mut midi: impl FnMut(i64) -> Vec<MidiMessage>) {
            let mut done = 0;
            while done < frames {
                let m = midi(self.transport.position_ticks());
                self.block(&m);
                done += BLOCK as u64;
            }
        }

        fn on(&mut self, track: usize) {
            self.app.nav.focused_pane = Pane::Tracks;
            self.app.nav.track_cursor = track;
            self.app.nav.track_selected = true;
            self.app.nav.track_element = TrackElement::Label;
        }

        /// The track's first clip open in the roll, browsing, a frame
        /// drawn so the roll knows its columns.
        fn roll(&mut self, track: usize) {
            self.on(track);
            self.app.nav.track_element = TrackElement::Clip(0);
            self.app.nav.open_clip_view(track, 0);
            self.app.nav.focused_pane = Pane::ClipView;
            self.app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
            self.app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
            self.app.nav.clip_view.piano_roll.focus = PianoRollFocus::Navigation;
            let _ = screen(&self.app, 140, 40);
            crate::test_mouse::frame_at(&mut self.app, 140, 40);
        }

        /// The whole clip highlighted, by the keys: H/L from the first
        /// column to the last.
        fn highlight_all(&mut self) {
            // Esc lets go of the last clip's highlight first.
            if self.app.nav.clip_view.piano_roll.has_highlights() {
                press(&mut self.app, KeyCode::Esc);
            }
            press(&mut self.app, KeyCode::Home);
            let columns = self.app.nav.clip_view.piano_roll.column_count;
            for _ in 1..columns {
                press_shift(&mut self.app, 'L');
            }
        }

        /// An item of the notes menu chosen by its name.
        fn menu(&mut self, label: &str) {
            press(&mut self.app, KeyCode::Char('?'));
            let menu = self.app.nav.context_menu.as_ref().expect("? opened no menu");
            let line = menu.lines().iter().position(|l| matches!(l, Line::Item { label: l, .. } if *l == label)).unwrap();
            self.app.run_context_line(line);
        }

        fn notes(&self, track: usize) -> Vec<NoteSnapshot> {
            let mut all: Vec<NoteSnapshot> =
                self.app.nav.tracks[track].clips.iter().flat_map(|c| c.notes.iter().map(move |n| NoteSnapshot { start_tick: c.start_tick + n.start_tick, ..n.clone() })).collect();
            all.sort_by_key(|n| (n.start_tick, n.note));
            all
        }
    }

    /// Every clip of every track: where it is, its groove and every note
    /// with its velocity and where it was played — what a save, an open,
    /// an undo and a redo must keep exactly.
    fn fingerprint(app: &App) -> String {
        app.nav
            .tracks
            .iter()
            .map(|t| {
                let clips: Vec<String> = t
                    .clips
                    .iter()
                    .map(|c| {
                        let notes: Vec<_> = c.notes.iter().map(|n| (n.note, n.start_tick, n.duration_ticks, n.velocity, n.played)).collect();
                        format!("{}+{} {:?} {notes:?}", c.start_tick, c.length_ticks, c.groove)
                    })
                    .collect();
                format!("{}: {clips:?}", t.name)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn make_the_song(dir: &Path) -> (Studio, PathBuf) {
        let path = dir.join("tools.phos");
        let mut s = Studio::new(&path);
        let (lead, hats, chords, melody) = (s.lead, s.hats, s.chords, s.melody);

        // ── The lead, played sloppily into a two-bar loop: one pass. ──
        s.on(lead);
        press(&mut s.app, KeyCode::Char('r'));
        s.app.brace_span(0, BAR * 2);
        press_shift(&mut s.app, 'R');
        assert!(s.transport.is_recording(), "R did not record");
        // Each key struck in the block its tick falls in, let go an
        // eighth later.
        let mut keys: Vec<(i64, bool, u8)> = (0..8i64)
            .flat_map(|k| {
                let (at, note) = (k * BAR / 4 + SLOP[k as usize], 60 + 2 * k as u8);
                [(at, true, note), (at + EIGHTH, false, note)]
            })
            .collect();
        keys.sort_by_key(|&(at, on, _)| (at, on));
        let strike = move |at: i64| -> Vec<MidiMessage> {
            let due = keys.iter().take_while(|&&(tick, ..)| tick <= at).count();
            keys.drain(..due).map(|(_, on, note)| midi(on, note)).collect()
        };
        s.run(BAR_FRAMES * 2 - BLOCK as u64 * 4, strike);
        press_shift(&mut s.app, 'R');
        for _ in 0..(RATE as usize / 2 / BLOCK) {
            s.block(&[]);
        }
        let taken = s.notes(lead);
        assert_eq!(taken.len(), 8, "the lead's take: {taken:?}");
        let heard: Vec<i64> = taken.iter().map(|n| n.start_tick).collect();

        // ── Quantized at 70% with the card: the feel kept, tighter. ──
        s.roll(lead);
        crate::test_mouse::space(&mut s.app, 'q');
        assert!(s.app.nav.note_card.is_some(), "Space then q opened no card");
        assert_eq!(s.app.nav.card_settings.quantize.grid_word(), "1/8", "the card did not open on the roll's grid");
        press(&mut s.app, KeyCode::Char('j'));
        press(&mut s.app, KeyCode::Char('j'));
        for _ in 0..6 {
            press(&mut s.app, KeyCode::Char('h'));
        }
        press(&mut s.app, KeyCode::Enter);
        for (n, &was) in s.notes(lead).iter().zip(&heard) {
            let line = (was as f64 / EIGHTH as f64).round() as i64 * EIGHTH;
            let want = was + ((line - was) as f64 * 0.7).round() as i64;
            assert!((n.start_tick - want).abs() <= 1, "{was} quantized to {} not {want}", n.start_tick);
            assert_eq!(n.played_start(), was, "the played timing was not kept");
        }

        // ── The hats: swung by the groove, ramped, humanized. ──
        s.roll(hats);
        press(&mut s.app, KeyCode::Char(';'));
        for _ in 0..3 {
            press_shift(&mut s.app, 'L');
        }
        press(&mut s.app, KeyCode::Enter);
        assert_eq!(s.app.nav.tracks[hats].clips[0].groove, Some(Groove { swing: 62, ..Groove::straight(240) }));
        s.highlight_all();
        press_shift(&mut s.app, 'A');
        press(&mut s.app, KeyCode::Char('r'));
        press_shift(&mut s.app, 'A');
        let ramp: Vec<u8> = s.notes(hats).iter().map(|n| n.velocity).collect();
        assert!(ramp.windows(2).all(|w| w[0] <= w[1]) && ramp[0] == 40 && ramp[31] == 120, "the ramp: {ramp:?}");
        s.menu("humanize\u{2026}");
        assert!(s.app.nav.note_card.is_some(), "humanize… opened no card");
        // Timing to nothing — the groove is the feel — velocity ±8.
        for _ in 0..2 {
            press_shift(&mut s.app, 'H');
        }
        press(&mut s.app, KeyCode::Enter);
        let human: Vec<NoteSnapshot> = s.notes(hats);
        assert!(human.iter().enumerate().all(|(k, n)| n.start_tick == k as i64 * 240), "humanize moved a hat with timing at nothing");
        assert!(human.iter().zip(&ramp).all(|(n, &v)| (i16::from(n.velocity) - i16::from(v)).abs() <= 8), "humanize went past ±8");
        assert!(human.iter().zip(&ramp).any(|(n, &v)| n.velocity != v), "humanize changed nothing");

        // ── The chords, strummed up, 15 ms a note. ──
        s.roll(chords);
        s.highlight_all();
        s.menu("strum\u{2026}");
        press(&mut s.app, KeyCode::Enter);
        let strum = phosphor_app::state::groove::ms_to_ticks(15.0, 120.0);
        let starts: Vec<i64> = s.notes(chords).iter().map(|n| n.start_tick).collect();
        assert_eq!(starts, vec![0, strum, 2 * strum, BAR, BAR + strum, BAR + 2 * strum]);

        // ── The melody up an octave and fitted to D dorian. ──
        let dorian = phosphor_core::chord_vocab::KEY_SCALES.iter().position(|(w, _)| *w == "dorian").unwrap();
        let key = phosphor_app::chords::SongKey { tonic: 2, scale: dorian };
        s.app.nav.chords = s.app.nav.chords.clone().keyed(Some(key));
        s.app.push_chord_map();
        s.roll(melody);
        s.highlight_all();
        press(&mut s.app, KeyCode::Char('}'));
        press_shift(&mut s.app, 'F');
        let mask = key.mask();
        let line: Vec<u8> = s.notes(melody).iter().map(|n| n.note).collect();
        assert!(line.iter().all(|p| mask & (1 << (p % 12)) != 0), "a note is still off the key: {line:?}");
        assert_eq!(line, vec![72, 74, 77, 79, 81, 74]);

        assert!(s.app.do_save(&path.display().to_string()));
        (s, path)
    }

    #[test]
    fn the_tooled_song_saves_opens_exports_as_it_plays_and_undoes_all_the_way() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-note-tools-song");
        let (mut s, path) = make_the_song(&dir);
        let made = fingerprint(&s.app);

        // ── Opened again, exactly. ──
        let mut opened = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        opened.do_load(&path.display().to_string());
        assert_eq!(fingerprint(&opened), made, "the song did not open as it was saved");

        // ── Export = playback, sample for sample, swing and all. ──
        crate::test_engine_build::tests::hold_song_export_to_playback(&path, |_| {}, false);

        // ── Undo deep, then all the way forward again. ──
        let mut steps = 0;
        while s.app.nav.undo_stack.can_undo() {
            s.app.perform_undo();
            steps += 1;
            assert!(steps < 200, "the undo stack never ran out");
        }
        assert!(s.app.nav.tracks[s.lead].clips.is_empty(), "undo left the take");
        assert_eq!(s.app.nav.tracks[s.hats].clips[0].groove, None, "undo left the groove");
        for _ in 0..steps {
            s.app.perform_redo();
        }
        assert_eq!(fingerprint(&s.app), made, "redo did not bring the song back exactly");
        assert!(steps >= 8, "only {steps} undo steps for the whole session");
    }
}
