//! Motion, driven the way the front end drives it: sparks thrown as the
//! playhead strikes notes and never more than the pool, the sounding
//! notes and their chord on the transport, the activity bars following
//! the meters, the scope's tap reaching the mixer only while it is up,
//! and off drawing the screen exactly as it was.

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
    use phosphor_app::motion::groups::Group;
    use phosphor_app::motion::sparks::{LIFE_MS, MOST_STRIKES, POOL};
    use phosphor_app::motion::Level;
    use phosphor_app::render;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::mixer::{Mixer, MixerCommand};
    use phosphor_core::transport::Transport;

    use crate::app::App;
    use crate::state::{InstrumentType, Pane};
    use crate::test_chords::tests::{app_with, clip_of};

    const BAR: i64 = Transport::PPQ * 4;

    fn press(app: &mut App, code: KeyCode) {
        app.handle_event(Event::Key(KeyEvent { code, modifiers: KeyModifiers::NONE, kind: KeyEventKind::Press, state: KeyEventState::NONE }));
    }

    fn screen(app: &App, width: u16, height: u16) -> String {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        terminal.draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, None)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The playhead at `at` and motion's reading of it at `now` ms, as the
    /// main loop takes it before a frame.
    fn follow(app: &mut App, at: i64, now: u64) {
        app.engine.transport.set_position(at);
        let snap = app.engine.transport.snapshot();
        let mut motion = std::mem::take(&mut app.nav.motion);
        motion.follow(&app.nav, &snap, now, 0);
        app.nav.motion = motion;
    }

    /// The sparks one note at velocity 100 throws on `level`.
    fn burst(level: Level) -> usize {
        level.burst().map_or(0, |b| b.count_for(100))
    }

    fn live(app: &App) -> usize {
        app.nav.motion.sparks.live(app.nav.motion.now_ms).count()
    }

    /// A synth playing one note a bar — 60 then 62 — with motion `level`,
    /// its roll open, the song playing.
    fn playing(level: Level) -> (App, usize) {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        clip_of(&mut app, ti, &[60, 62]);
        app.nav.motion.level = level;
        app.engine.transport.play();
        (app, ti)
    }

    /// **A spark is thrown on the frame the playhead crosses a note's
    /// start, and on no other.** Before it nothing; across it one burst;
    /// after it no second; a locate back past it throws nothing; and the
    /// burst is gone once its life is over.
    #[test]
    fn sparks_spawn_exactly_when_the_playhead_crosses_a_note_start() {
        let (mut app, _) = playing(Level::Calm);
        follow(&mut app, BAR - 200, 1_000);
        follow(&mut app, BAR - 10, 1_016);
        assert_eq!(live(&app), 0, "sparks before the note");
        follow(&mut app, BAR + 10, 1_032);
        assert_eq!(live(&app), burst(Level::Calm));
        assert!(app.nav.motion.sparks.live(1_032).all(|s| s.pitch == 62 && s.tick == BAR));
        follow(&mut app, BAR + 40, 1_048);
        assert_eq!(live(&app), burst(Level::Calm), "the note was struck twice");
        follow(&mut app, 20, 1_064);
        follow(&mut app, 50, 1_080);
        assert_eq!(live(&app), burst(Level::Calm), "a locate struck the note it passed");
        follow(&mut app, 80, 1_032 + LIFE_MS);
        assert_eq!(live(&app), 0, "a spark outlived its life");
    }

    /// A muted track, or motion off, throws nothing.
    #[test]
    fn a_muted_track_and_motion_off_throw_nothing() {
        let (mut app, ti) = playing(Level::Full);
        app.nav.tracks[ti].muted = true;
        follow(&mut app, BAR - 10, 1_000);
        follow(&mut app, BAR + 10, 1_016);
        assert_eq!(live(&app), 0, "a muted track threw sparks");
        let (mut app, _) = playing(Level::Off);
        follow(&mut app, BAR - 10, 1_000);
        follow(&mut app, BAR + 10, 1_016);
        assert_eq!(live(&app), 0, "motion off threw sparks");
    }

    /// **The pool is bounded.** A forty-note cluster struck at once throws
    /// for the most strikes a frame allows, and frame after frame of it
    /// never holds more than the pool.
    #[test]
    fn the_spark_pool_is_bounded() {
        let (mut app, ti) = playing(Level::Full);
        let clip = &mut app.nav.tracks[ti].clips[0];
        clip.notes.extend((30..70).map(|p| NoteSnapshot::new(p, 100, BAR / 2, 120)));
        follow(&mut app, BAR / 2 - 10, 1_000);
        follow(&mut app, BAR / 2 + 10, 1_016);
        assert_eq!(live(&app), (MOST_STRIKES * burst(Level::Full)).min(POOL));
        for k in 0..20u64 {
            app.engine.transport.set_position(0);
            follow(&mut app, BAR / 2 - 10, 1_100 + k * 200);
            follow(&mut app, BAR / 2 + 10, 1_116 + k * 200);
            assert!(live(&app) <= POOL);
        }
    }

    /// A synth sounding D minor seven: D3 F3 A3 C4 from the top of bar 1.
    fn dm7(level: Level) -> App {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        clip_of(&mut app, ti, &[50]);
        let clip = &mut app.nav.tracks[ti].clips[0];
        clip.notes.extend([53, 57, 60].map(|p| NoteSnapshot::new(p, 100, 0, Transport::PPQ)));
        app.nav.motion.level = level;
        app.nav.focus_pane(Pane::Tracks);
        app.engine.transport.play();
        app
    }

    /// **The transport names what the track under the cursor sounds**,
    /// and the chord when the notes make one; narrow, the chord alone.
    /// Stopped, the keys held on it are named.
    #[test]
    fn the_sounding_readout_names_the_notes_and_the_chord() {
        let mut app = dm7(Level::Calm);
        follow(&mut app, 100, 1_000);
        assert_eq!(app.nav.motion.sounding.chord(), Some("Dm7"));
        let wide = screen(&app, 180, 34);
        assert!(wide.contains("SOUNDING Dm7  D3 F3 A3 C4"), "{wide}");
        let narrow = screen(&app, 120, 30);
        assert!(narrow.contains("\u{266A} Dm7"), "{narrow}");
        // Stopped: the held keys, after the clip's notes have let go.
        app.engine.transport.stop();
        for p in [60, 64, 67] {
            app.nav.live_keys.set(p, true);
        }
        follow(&mut app, 0, 2_000);
        assert_eq!(app.nav.motion.sounding.chord(), Some("C"));
    }

    /// **The bars follow the meters**: a drum machine's hit lifts DR to
    /// the top at once, the synth beside it stays down, and DR falls away
    /// within a third of a second of the hit ending.
    #[test]
    fn the_group_bars_follow_the_levels() {
        let (mut app, drums) = app_with(InstrumentType::DrumRack);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.motion.level = Level::Calm;
        let vu = |app: &App, l: f32| app.nav.tracks[drums].handle.as_ref().unwrap().vu.set(l, l);
        vu(&app, 0.9);
        follow(&mut app, 0, 1_000);
        let groups = app.nav.motion.groups;
        assert!(groups.level(Group::Drums) > 0.85);
        assert_eq!(groups.level(Group::Instruments), 0.0);
        assert!(groups.present(Group::Instruments) && !groups.present(Group::Audio));
        let text = screen(&app, 170, 34);
        assert!(text.contains("\u{25A0} DR \u{2588}\u{2588}\u{2588}"), "{text}");
        assert!(text.contains("\u{25A0} IN     "), "{text}");
        // Too narrow for every bar whole: none, never a squashed one.
        let narrow = screen(&app, 120, 34);
        assert!(!narrow.contains("\u{25A0} DR") && !narrow.contains("\u{25A0} IN"), "{narrow}");
        vu(&app, 0.0);
        follow(&mut app, 0, 1_350);
        assert!(app.nav.motion.groups.level(Group::Drums) < 0.05);
    }

    /// **Off draws the screen as it always was**: with sparks in the pool,
    /// notes sounding and the bars up, turning motion off draws exactly
    /// what a run that never had motion draws — and calm draws more.
    #[test]
    fn motion_off_draws_static() {
        let mut moving = dm7(Level::Full);
        follow(&mut moving, 5, 1_000);
        follow(&mut moving, 30, 1_010);
        assert!(live(&moving) > 0);
        let mut still = dm7(Level::Off);
        follow(&mut still, 5, 1_000);
        follow(&mut still, 30, 1_010);
        // Whole buffers, colours and all: a glow is a colour, not a symbol.
        // 170 columns takes in the box beside the roll and the bars.
        for (w, h) in [(170, 40), (140, 34), (60, 16), (100, 24)] {
            let lit = buffer(&moving, w, h);
            moving.nav.motion.level = Level::Off;
            assert!(buffer(&moving, w, h) == buffer(&still, w, h), "off drew something at {w}x{h}");
            moving.nav.motion.level = Level::Full;
            if w >= 100 {
                assert!(lit != buffer(&still, w, h), "motion drew nothing at {w}x{h}");
            }
        }
    }

    /// **The scope's tap reaches the mixer only while the scope is up.**
    /// Space = hands the master a ring and the keys leave the clip view;
    /// the audio thread copies the master into it — the test tone comes
    /// back as a mono picture — and Space = again takes it away, after
    /// which nothing more arrives.
    #[test]
    fn the_scope_taps_the_master_only_while_open() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        app.nav.focus_pane(Pane::ClipView);
        let rate = 44_100;
        let mut engine = render::Engine::with_mixer(rate, render::BLOCK, 120.0, |rx, vu, takes| Mixer::new(rx, vu, takes, rate, render::BLOCK));
        for command in app.drain_mixer_commands() {
            engine.send(command);
        }
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('='));
        assert!(app.nav.scope_open());
        assert_eq!(app.nav.focused_pane, Pane::Tracks, "the keys stayed on a hidden roll");
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetScopeTap(Some(_)))));
        for command in sent {
            engine.send(command);
        }
        engine.send(MixerCommand::SetTestTone { on: true });
        for _ in 0..64 {
            engine.block(render::BLOCK, &[]);
        }
        let scope = app.nav.motion.scope.as_mut().unwrap();
        scope.update(1_000);
        let picture = scope.stereo.expect("the tone did not reach the scope");
        assert!(picture.correlation > 0.99, "the tone read {picture:?}");
        let text = screen(&app, 120, 40);
        assert!(text.contains("SCOPE") && text.contains("CORR +1.00") && text.contains("-- SCOPE --"), "{text}");
        assert!(screen(&app, 60, 16).contains("SCOPE"));

        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('='));
        assert!(!app.nav.scope_open());
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetScopeTap(None))));
    }

    /// **A new song never reads an old song's note order.** A song opened
    /// clears the history and with it the edit ids the orders are keyed
    /// by; a clip of the new song in the old one's memory, as many notes
    /// long, is sorted afresh — what sounds, and what the sparks strike,
    /// is the new song's.
    #[test]
    fn a_new_song_is_read_afresh() {
        use phosphor_app::state::note_order::sounding_bits;
        let (mut app, ti) = playing(Level::Full);
        // Song A: 60 at the top, 62 a bar in — sorted and kept.
        assert_eq!(sounding_bits(&app.nav, &app.nav.tracks[ti].clips[0], 10), 1u128 << 60);
        // Song B lands in the same memory, as many notes, the other way
        // round: 74 at the top, 72 a bar in. Opening it clears the history.
        let notes = &mut app.nav.tracks[ti].clips[0].notes;
        (notes[0].note, notes[0].start_tick) = (72, BAR);
        (notes[1].note, notes[1].start_tick) = (74, 0);
        app.nav.undo_stack.clear();
        assert_eq!(sounding_bits(&app.nav, &app.nav.tracks[ti].clips[0], 10), 1u128 << 74, "the old song's order was read");
        follow(&mut app, 0, 1_000);
        follow(&mut app, 20, 1_016);
        assert!(app.nav.motion.sparks.live(1_016).all(|s| s.pitch == 74), "the sparks struck the old song");
        assert!(live(&app) > 0);
    }

    fn buffer(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = app.engine.transport.snapshot();
        terminal.draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, None)).unwrap();
        terminal.backend().buffer().clone()
    }

    /// **The light travels with the playhead**: on the lanes only the cells
    /// just behind it glow — a beat's trail — not the whole clip, whose
    /// other columns look exactly as they do with motion off.
    #[test]
    fn the_lanes_glow_only_just_behind_the_playhead() {
        let lit = |level: Level| {
            let (mut app, ti) = app_with(InstrumentType::Synth);
            clip_of(&mut app, ti, &[60, 62, 64, 65, 67, 69, 71, 72]);
            app.nav.motion.level = level;
            app.nav.focus_pane(Pane::Tracks);
            app.engine.transport.play();
            follow(&mut app, 4 * BAR + 100, 1_000);
            buffer(&app, 140, 34)
        };
        let (moving, still) = (lit(Level::Calm), lit(Level::Off));
        // The track's lane: the rows above the clip view's tab line, under
        // the transport.
        let tabs = (0..34).find(|&y| (0..140).map(|x| still[(x, y)].symbol()).collect::<String>().contains("[piano")).unwrap();
        let mut columns = std::collections::BTreeSet::new();
        for y in 3..tabs {
            for x in 30..140 {
                if moving[(x, y)] != still[(x, y)] {
                    columns.insert(x);
                }
            }
        }
        assert!(!columns.is_empty(), "nothing glowed");
        let (first, last) = (*columns.first().unwrap(), *columns.last().unwrap());
        assert!(last - first <= 4, "the glow spread over columns {first}..={last}");
    }

    /// The clip view's part of a screen: everything under its tab line.
    fn roll_part(text: &str) -> String {
        text.lines().skip_while(|l| !l.contains("[piano")).collect::<Vec<_>>().join("\n")
    }

    /// **Struck notes throw sparks on the roll, over empty grid only**:
    /// braille appears around the struck chord, and not one cell of a note
    /// is covered — the roll's note cells are the same as with motion off.
    #[test]
    fn sparks_draw_on_the_roll_and_never_cover_a_note() {
        let mut moving = dm7(Level::Full);
        follow(&mut moving, 5, 1_000);
        follow(&mut moving, 30, 1_100);
        let mut still = dm7(Level::Off);
        follow(&mut still, 5, 1_000);
        follow(&mut still, 30, 1_100);
        let braille = |s: &str| s.chars().filter(|c| ('\u{2801}'..='\u{28FF}').contains(c)).count();
        let notes = |s: &str| s.chars().filter(|&c| c == '\u{2588}').count();
        let (lit, plain) = (roll_part(&screen(&moving, 140, 40)), roll_part(&screen(&still, 140, 40)));
        assert!(braille(&lit) > braille(&plain), "no sparks on the roll:\n{lit}");
        assert_eq!(notes(&lit), notes(&plain), "a spark covered a note");
    }

    /// Esc on the tracks puts the scope away, as Esc backs out of anything
    /// — but a selection on the tracks is backed out of first.
    #[test]
    fn esc_closes_the_scope() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        app.nav.focus_pane(Pane::Tracks);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('='));
        assert!(app.nav.scope_open());
        app.nav.track_selected = true;
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.scope_open(), "Esc closed the scope before the selection");
        assert!(!app.nav.track_selected);
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.scope_open(), "Esc left the scope up");
    }

    /// The smallest screen, everything moving, scope shut and open: drawn
    /// whole, never a panic.
    #[test]
    fn motion_fits_sixty_by_sixteen() {
        let mut app = dm7(Level::Full);
        follow(&mut app, 5, 1_000);
        follow(&mut app, 20, 1_016);
        assert!(live(&app) > 0);
        for (w, h) in [(60, 16), (61, 17), (80, 24)] {
            let text = screen(&app, w, h);
            assert!(!text.contains("Make the window bigger"), "{text}");
        }
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('='));
        for (w, h) in [(60, 16), (79, 20), (200, 60)] {
            assert!(screen(&app, w, h).contains("SCOPE"));
        }
    }
}
