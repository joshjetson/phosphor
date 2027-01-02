//! The window's pictures of every synth's face and every effect's panel,
//! and of the roll while it plays with motion: each drawn in a window
//! with the very cells the terminal gets, and saved for the screenshots
//! `phosphor-gui` draws through the GPU.

#[cfg(test)]
pub(crate) mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::motion::Level;
    use phosphor_core::transport::Transport;
    use ratatui::buffer::Buffer;

    use crate::app::App;
    use crate::pixels::tests::{sink_untouched, Window};
    use crate::pixels::{Overlays, Shape};
    use crate::state::*;
    use crate::test_pixels_scenes::tests::{app, draw, drawn_in_a_window, midi_clip, save};
    use crate::test_support::press;

    /// The instruments whose faces are pictured, most played first.
    pub(crate) const INSTRUMENTS: [InstrumentType; 15] = [
        InstrumentType::Synth,
        InstrumentType::Juno60,
        InstrumentType::Juno106,
        InstrumentType::DX7,
        InstrumentType::Prophet6,
        InstrumentType::Cs80,
        InstrumentType::Wavetable,
        InstrumentType::B3,
        InstrumentType::Sampler,
        InstrumentType::DrumRack,
        InstrumentType::Jupiter8,
        InstrumentType::Odyssey,
        InstrumentType::LittlePhatty,
        InstrumentType::Teo5,
        InstrumentType::Rhodes,
    ];

    /// Every effect a panel is drawn for.
    pub(crate) const EFFECTS: [FxType; 15] = [
        FxType::Eq,
        FxType::Compressor,
        FxType::Filter,
        FxType::Reverb,
        FxType::Delay,
        FxType::Saturator,
        FxType::Limiter,
        FxType::Tape,
        FxType::Gate,
        FxType::Utility,
        FxType::VintageSampler,
        FxType::TimeProcessor,
        FxType::PitchShifter,
        FxType::Vocoder,
        FxType::Tune,
    ];

    /// A track playing `instrument`, its face in front on page `page`.
    pub(crate) fn face(instrument: InstrumentType, page: usize) -> App {
        let mut app = app();
        app.create_instrument_track(instrument);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = 0;
        for _ in 0..page {
            press(&mut app, KeyCode::Char(']'));
        }
        let _ = app.drain_mixer_commands();
        app
    }

    /// A synth track with `effect` in its chain, its panel open.
    pub(crate) fn effect(effect: FxType) -> App {
        let mut app = face(InstrumentType::Synth, 0);
        let outcome = app.nav.add_fx(effect);
        app.apply_fx_add(outcome);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        press(&mut app, KeyCode::Enter);
        let _ = app.drain_mixer_commands();
        app
    }

    /// Tune's panel while a voice sings: three notes heard off their pitch,
    /// scooped into and swinging with a vibrato, and what it put out, in
    /// its meter as the audio thread leaves it.
    pub(crate) fn tune_singing() -> App {
        use phosphor_core::fx::{PitchHop, PitchNow};
        let app = effect(FxType::Tune);
        let meter = app.nav.tracks.iter().flat_map(|t| t.fx_chain.iter()).find_map(|f| f.pitch.clone()).expect("Tune's meter");
        for i in 0..900usize {
            let (note, off) = [(60.0f32, 0.3f32), (63.0, -0.25), (67.0, 0.2)][i / 300];
            let t = (i % 300) as f32 * 0.002_67;
            let scoop = -0.9 * (-t / 0.06).exp();
            let vibrato = if t > 0.3 { 0.45 * (std::f32::consts::TAU * 5.5 * t).sin() } else { 0.0 };
            meter.push(PitchHop { input: Some(note + off + scoop + vibrato), output: Some(note + 0.15 * vibrato + 0.3 * scoop) });
        }
        // C minor, the Cm chord's tones lit.
        meter.publish(PitchNow { target: Some(67), cents: 20.0, allowed: 0b1011_0101_1101, chord: 1 | 1 << 3 | 1 << 7, polyphonic: false, held: None });
        app
    }

    /// Each face's pages that draw differently, as (name, page) — a page
    /// the last one drew the same as is the end of them.
    pub(crate) fn pages(instrument: InstrumentType) -> Vec<usize> {
        let mut seen: Vec<Buffer> = Vec::new();
        for page in 0..16 {
            let cells = draw(&mut face(instrument, page), 140, 42);
            if seen.contains(&cells) {
                break;
            }
            seen.push(cells);
        }
        (0..seen.len()).collect()
    }

    fn name_of(instrument: InstrumentType) -> String {
        format!("{instrument:?}").to_lowercase()
    }

    /// A synth playing a clip with its roll open and motion full, the main
    /// loop's reading taken a frame at a time: `frames` frames of 16 ms.
    pub(crate) fn playing_roll(frames: u64) -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.place_clip(0, midi_clip(0, 8));
        app.nav.open_clip_view(0, 0);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.motion.level = Level::Full;
        app.engine.transport.play();
        // 120 beats a minute: a beat is half a second.
        let per_ms = Transport::PPQ as f64 * 2.0 / 1000.0;
        let start = 2 * Transport::PPQ - 40;
        for f in 0..=frames {
            let now = 10_000 + f * 16;
            app.engine.transport.set_position(start + (f as f64 * 16.0 * per_ms) as i64);
            let snap = app.engine.transport.snapshot();
            let mut motion = std::mem::take(&mut app.nav.motion);
            motion.follow(&app.nav, &snap, now, 0);
            app.nav.motion = motion;
        }
        app
    }

    /// A Juno's envelope page while its clip plays with motion full: the
    /// newest note's voice lit where it is on the envelope.
    pub(crate) fn face_playing() -> App {
        let mut app = face(InstrumentType::Juno60, 5);
        app.place_clip(0, midi_clip(0, 8));
        app.nav.motion.level = Level::Full;
        app.engine.transport.play();
        app.engine.transport.set_position(2 * Transport::PPQ + 30);
        let snap = app.engine.transport.snapshot();
        let mut motion = std::mem::take(&mut app.nav.motion);
        motion.follow(&app.nav, &snap, 10_000, 0);
        app.nav.motion = motion;
        app
    }

    /// The face's envelope marks the voice of the note playing, in the
    /// terminal and the window alike; with motion off, nothing is marked.
    #[test]
    fn the_envelope_marks_the_note_playing() {
        let mut app = face_playing();
        assert!(app.nav.motion.sounding.struck_on(app.nav.track_cursor).is_some(), "no note read");
        let marked = |app: &mut App| draw(app, 140, 42).content.iter().filter(|c| c.symbol() == "\u{25CF}").count();
        let lit = marked(&mut app);
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut face_playing(), 140, 42);
        assert!(o.shapes.iter().any(|s| matches!(s, Shape::Glow { .. })), "the window does not light the voice");
        drop(_window);
        app.nav.motion.level = Level::Off;
        assert!(marked(&mut app) < lit, "the voice is not marked on the envelope");
    }

    /// The timeline playing with motion full: the clips under the playhead
    /// lit.
    pub(crate) fn lanes_playing() -> App {
        let mut app = crate::test_pixels_scenes::tests::timeline();
        app.nav.motion.level = Level::Full;
        app
    }

    /// Every face page and effect panel: the window's cells are the
    /// terminal's, at both sizes, and each draws some picture.
    #[test]
    fn every_face_and_panel_keeps_the_terminals_cells() {
        type Make = Box<dyn Fn() -> App>;
        let mut scenes: Vec<(String, Make)> = Vec::new();
        for instrument in INSTRUMENTS {
            for page in pages(instrument) {
                scenes.push((format!("{}-{page}", name_of(instrument)), Box::new(move || face(instrument, page))));
            }
        }
        for fx in EFFECTS {
            scenes.push((format!("{fx:?}"), Box::new(move || effect(fx))));
        }
        scenes.push(("roll-playing".into(), Box::new(|| playing_roll(12))));
        scenes.push(("lanes-playing".into(), Box::new(lanes_playing)));
        scenes.push(("tune-singing".into(), Box::new(tune_singing)));
        for (name, make) in scenes {
            // Each pair made just before it is drawn, and its bottom-bar
            // message stamped with one moment: a message runs out four
            // seconds after it is set, and a slow runner that built every
            // scene first once drew the terminal's copy with the EQ's
            // opening message and the window's after it had run out.
            let (mut terminal_app, mut window_app) = (make(), make());
            let now = std::time::Instant::now();
            for app in [&mut terminal_app, &mut window_app] {
                if let Some((_, at)) = app.status_message.as_mut() {
                    *at = now;
                }
            }
            for (w, h) in [(140, 42), (60, 16)] {
                let terminal = draw(&mut terminal_app, w, h);
                assert!(sink_untouched(), "{name}: the terminal kept a picture");
                let _window = Window::open();
                let (window, pictures) = drawn_in_a_window(&mut window_app, w, h);
                assert!(terminal == window, "{name} at {w}x{h}: a window's cells differ from the terminal's");
                if w == 140 {
                    assert!(!pictures.is_empty(), "{name}: no pictures");
                }
            }
        }
    }

    /// A face's envelope, filter and LFO are smooth curves in a window,
    /// each with its body shaded and handles on its breakpoints.
    #[test]
    fn a_synths_pictures_are_smooth_curves() {
        let _window = Window::open();
        let count = |o: &Overlays, of: fn(&Shape) -> bool| o.shapes.iter().filter(|s| of(s)).count();
        let mut curves = 0;
        let mut fills = 0;
        for page in pages(InstrumentType::Juno60) {
            let (_, o) = drawn_in_a_window(&mut face(InstrumentType::Juno60, page), 140, 42);
            curves += count(&o, |s| matches!(s, Shape::Curve { .. }));
            fills += count(&o, |s| matches!(s, Shape::Fill { .. }));
        }
        assert!(curves >= 3, "{curves} curves over the Juno's pages");
        assert!(fills >= 2, "{fills} shaded bodies");
        // The DX7's algorithm: six operators, each a rounded key.
        let (_, o) = drawn_in_a_window(&mut face(InstrumentType::DX7, 0), 140, 42);
        let keys = count(&o, |s| matches!(s, Shape::Box { round, hollow, .. } if *round == 4.0 && *hollow == 0.0));
        assert_eq!(keys, 6, "{keys} operator keys");
    }

    /// Every face page that draws an oscillator's wave, as (instrument,
    /// page): the terminal's only change from the last release is these
    /// pages' big picture, the wave where the filter was, the filter moved
    /// into the small picture's place.
    const OSC_PAGES: [(InstrumentType, usize); 20] = [
        (InstrumentType::Synth, 1),
        (InstrumentType::Synth, 2),
        (InstrumentType::Synth, 3),
        (InstrumentType::Synth, 4),
        (InstrumentType::Juno60, 2),
        (InstrumentType::Juno106, 2),
        (InstrumentType::Jupiter8, 2),
        (InstrumentType::Jupiter8, 3),
        (InstrumentType::Odyssey, 1),
        (InstrumentType::Odyssey, 2),
        (InstrumentType::Odyssey, 3),
        (InstrumentType::Odyssey, 4),
        (InstrumentType::LittlePhatty, 2),
        (InstrumentType::LittlePhatty, 3),
        (InstrumentType::Prophet6, 1),
        (InstrumentType::Prophet6, 2),
        (InstrumentType::Teo5, 1),
        (InstrumentType::Teo5, 2),
        (InstrumentType::Teo5, 3),
        (InstrumentType::Teo5, 4),
    ];

    /// Each oscillator page shows its wave: titled, in braille in the
    /// terminal, and in a window a smooth line over a body shaded out from
    /// the middle line. No other page draws one.
    #[test]
    fn the_oscillator_pages_draw_their_wave() {
        let text = |b: &Buffer| b.content.iter().map(|c| c.symbol()).collect::<String>();
        for (instrument, page) in OSC_PAGES {
            let cells = draw(&mut face(instrument, page), 140, 42);
            assert!(text(&cells).contains("WAVE  "), "{instrument:?} page {page} has no wave");
            let _window = Window::open();
            let (_, o) = drawn_in_a_window(&mut face(instrument, page), 140, 42);
            let shaded = o.shapes.iter().any(|s| matches!(s, Shape::Fill { base, .. } if *base == 0.5));
            assert!(shaded, "{instrument:?} page {page}: no smooth wave in a window");
        }
        for instrument in INSTRUMENTS {
            for page in pages(instrument) {
                if !OSC_PAGES.contains(&(instrument, page)) {
                    assert!(!text(&draw(&mut face(instrument, page), 140, 42)).contains("WAVE  "), "{instrument:?} page {page}");
                }
            }
        }
    }

    /// At rest a window draws nothing new: the same face, or the roll with
    /// motion full but the song stopped, a frame later is no news.
    #[test]
    fn a_window_at_rest_rests() {
        let _window = Window::open();
        let scenes = [("start", app as fn() -> App), ("face", || face(InstrumentType::Juno60, 5)), ("roll", || playing_roll(12)), ("eq", || effect(FxType::Eq))];
        for (name, make) in scenes {
            let mut app = make();
            app.engine.transport.stop();
            // A minute on, once the last sparks have died, and a second more.
            let later = |app: &mut App, now: u64| {
                let snap = app.engine.transport.snapshot();
                let mut motion = std::mem::take(&mut app.nav.motion);
                motion.follow(&app.nav, &snap, now, 0);
                app.nav.motion = motion;
            };
            later(&mut app, 60_000);
            let (_, mut shown) = drawn_in_a_window(&mut app, 140, 42);
            later(&mut app, 61_000);
            let _ = draw(&mut app, 140, 42);
            assert!(!crate::pixels::take(&mut shown), "{name}: a stopped screen changed its pictures");
        }
    }

    /// Space+* in a window sets the window's motion and says so.
    #[test]
    fn the_motion_key_in_a_window_names_the_window() {
        let _window = Window::open();
        let mut app = face(InstrumentType::Synth, 0);
        app.step_motion();
        let said = app.status_message.as_ref().map(|(words, _)| words.clone());
        assert!(said.as_deref().is_some_and(|t| t.contains("(window)")), "{said:?}");
    }

    /// How long a frame of the busiest screens takes to draw in a window
    /// and in a terminal, against motion's slow-frame mark: printed, run by
    /// hand with `--ignored --nocapture` (in a release build for the real
    /// numbers).
    #[test]
    #[ignore]
    fn time_a_window_frame() {
        let time = |app: &mut App, window: bool| {
            let _w = window.then(Window::open);
            let _ = draw(app, 140, 42);
            let t = std::time::Instant::now();
            for _ in 0..20 {
                let _ = draw(app, 140, 42);
                if window {
                    crate::pixels::take(&mut Overlays::new());
                }
            }
            t.elapsed().as_secs_f64() * 1000.0 / 20.0
        };
        for (name, make) in [("roll playing", (|| playing_roll(12)) as fn() -> App), ("eq", || effect(FxType::Eq)), ("face", face_playing)] {
            let (terminal, window) = (time(&mut make(), false), time(&mut make(), true));
            println!("{name}: terminal {terminal:.2} ms, window {window:.2} ms (slow at {} ms)", phosphor_app::motion::SLOW_FRAME_MS);
        }
    }

    /// Every face page, effect panel and motion frame, drawn in a window and
    /// saved for `phosphor-gui`'s `draw_a_terminal_dump`: 140×42 and 60×16
    /// in the default theme, and 140×42 in four others. `PHOS_PIXELS_DUMP`
    /// is the folder; run by hand with `--ignored`.
    #[test]
    #[ignore]
    fn dump_every_face_for_the_window() {
        let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
        let _window = Window::open();
        let mut scenes: Vec<(String, Box<dyn Fn() -> App>)> = Vec::new();
        for instrument in INSTRUMENTS {
            for page in pages(instrument) {
                scenes.push((format!("face-{}-{page}", name_of(instrument)), Box::new(move || face(instrument, page))));
            }
        }
        for fx in EFFECTS {
            scenes.push((format!("fx-{}", format!("{fx:?}").to_lowercase()), Box::new(move || effect(fx))));
        }
        for f in [4u64, 8, 12, 16, 20] {
            scenes.push((format!("roll-motion-{f:02}"), Box::new(move || playing_roll(f))));
        }
        scenes.push(("lanes-motion".into(), Box::new(lanes_playing)));
        scenes.push(("face-playing".into(), Box::new(face_playing)));
        scenes.push(("fx-tune-singing".into(), Box::new(tune_singing)));
        for step in ["opened", "moved", "card"] {
            scenes.push((format!("pitch-{step}"), Box::new(move || crate::test_pitch_edit::tests::scene(step))));
        }
        // `PHOS_PIXELS_ONLY` keeps the scenes whose names hold it, in the
        // default theme only: a quick look while working.
        let only = std::env::var("PHOS_PIXELS_ONLY").ok();
        scenes.retain(|(name, _)| only.as_ref().is_none_or(|o| o.split(',').any(|o| name.contains(o))));
        let themes: &[(usize, &str)] =
            if only.is_some() { &[(0, "")] } else { &[(0, ""), (2, "-gruvbox"), (10, "-synthwave"), (14, "-scope"), (15, "-paper")] };
        for &(theme, tag) in themes {
            crate::theme::set_theme(theme);
            for (name, scene) in &scenes {
                let sizes: &[(u16, u16)] = if theme == 0 { &[(140, 42), (60, 16)] } else { &[(140, 42)] };
                for &(w, h) in sizes {
                    let (cells, pictures) = drawn_in_a_window(&mut scene(), w, h);
                    save(&dir, &format!("{name}-{w}x{h}{tag}"), &cells, &pictures);
                }
            }
        }
        crate::theme::set_theme(0);
    }
}
