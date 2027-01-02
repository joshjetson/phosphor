//! The signal through the open effect, on the screen: the analyser aimed
//! where the panel is and let go when it closes, `i` stepping what is
//! shown, the spectrum behind the EQ's and the filter's curves, the meters'
//! row on every built-in effect's panel at both sizes, and the screen
//! resting once the signal has fallen silent.

#[cfg(test)]
pub(crate) mod tests {
    use crossterm::event::KeyCode;
    use ratatui::buffer::Buffer;

    use phosphor_app::analyser::{Aim, Analyser, View};
    use phosphor_app::state::FxType;
    use phosphor_core::fx::{FxChain, FxContext, FxScratch};
    use phosphor_core::mixer::MixerCommand;

    use crate::app::App;
    use crate::pixels::tests::Window;
    use crate::pixels::Shape;
    use crate::test_mouse_controls::fx_app;
    use crate::test_pixels_scenes::tests::{draw, drawn_in_a_window};
    use crate::test_support::press;

    const RATE: u32 = 48_000;

    /// A mix-like signal: pink-ish noise, a bass note and a chord.
    pub(crate) fn music() -> impl FnMut(usize) -> f32 {
        let mut seed = 0x2545_f491_u32;
        let (mut b0, mut b1) = (0.0f32, 0.0f32);
        move |i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let white = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
            b0 = 0.99 * b0 + white * 0.1;
            b1 = 0.6 * b1 + white * 0.4;
            let t = i as f32 / RATE as f32;
            let tone = |hz: f32, amp: f32| amp * (std::f32::consts::TAU * hz * t).sin();
            0.08 * (b0 + b1) + tone(55.0, 0.3) + tone(220.0, 0.08) + tone(277.2, 0.06) + tone(329.6, 0.06) + tone(1760.0, 0.02)
        }
    }

    /// The app's open effect playing `signal` for half a second through a
    /// copy of itself, the analyser reading it as the screen would — then
    /// handed to the app as though the engine had tapped it.
    pub(crate) fn playing(app: &mut App, mut signal: impl FnMut(usize) -> f32) {
        let index = app.nav.clip_view.fx.slot.expect("a panel is open");
        let fx = app.nav.fx_chain_here()[index].clone();
        let at = app.nav.analyser_aim().expect("a panel the analyser listens at").at;
        let (mut analyser, tap, _keep) = Analyser::open(Aim { at, slot: index }, RATE);
        let mut effect = phosphor_app::fx::build(fx.fx_type).expect("a built-in");
        effect.init(f64::from(RATE), 256);
        for (param, &value) in fx.params.iter().enumerate() {
            effect.set_parameter(param, value);
        }
        // Its meters are this copy's, as the engine's effect's are the
        // panel's: the reduction reads live beside the signal.
        let t = app.nav.track_cursor;
        if let Some(gr) = effect.gr_meter() {
            app.nav.tracks[t].fx_chain[index].gr = Some(gr);
        }
        // The effect at its own place, wires before it: a tap listens at a
        // place, and the analyser at the panel's.
        let mut chain = FxChain::new(RATE);
        for at in 0..index {
            assert!(chain.insert(at, Box::new(phosphor_core::fx::Gain::at(0.0))).is_none());
        }
        assert!(chain.insert(index, effect).is_none());
        chain.set_tap(Some(tap));
        let ctx = FxContext::bare(RATE as f32);
        let mut scratch = FxScratch::new(256);
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        let mut now = 0u64;
        for block in 0..(RATE as usize / 2 / 256) {
            for i in 0..256 {
                l[i] = signal(block * 256 + i);
                r[i] = l[i];
            }
            chain.process(&mut l, &mut r, &ctx, &mut scratch);
            now += 6;
            analyser.update(now);
        }
        app.nav.analyser = Some(Box::new(analyser));
    }

    /// How many cells of `buf` have a ground other than the theme's.
    fn tinted(buf: &Buffer) -> usize {
        let bg = crate::theme::bg_val();
        buf.content.iter().filter(|c| c.bg != bg && c.bg != ratatui::style::Color::Reset && c.symbol().chars().all(|ch| ch == ' ' || ('\u{2800}'..='\u{28ff}').contains(&ch) || "┈·│".contains(ch))).count()
    }

    fn text(buf: &Buffer) -> String {
        (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn taps(app: &App) -> Vec<(bool, Option<usize>)> {
        app.drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::SetFxTap { tap, .. } => Some((tap.is_some(), tap.map(|t| t.slot()))),
                _ => None,
            })
            .collect()
    }

    /// Opening a panel aims the analyser at its slot; another slot's panel
    /// moves it; closing the panel lets it go; the view off lets it go too.
    #[test]
    fn the_analyser_follows_the_open_panel_and_lets_go() {
        let mut app = fx_app(&[FxType::Eq, FxType::Compressor], false);
        let _ = app.drain_mixer_commands();
        app.follow_analyser(0);
        assert_eq!(taps(&app), vec![(true, Some(0))], "no tap at the EQ's slot");
        assert!(app.nav.analyser.is_some());
        app.follow_analyser(16);
        assert!(taps(&app).is_empty(), "a tap sent again with nothing moved");
        app.open_fx_panel(1);
        app.follow_analyser(32);
        assert_eq!(taps(&app), vec![(true, Some(1))], "the tap did not move to the compressor");
        app.close_fx_panel();
        app.follow_analyser(48);
        assert_eq!(taps(&app), vec![(false, None)], "closing the panel left the tap in");
        assert!(app.nav.analyser.is_none());
        app.open_fx_panel(0);
        app.nav.analyser_view = View::Off;
        app.follow_analyser(64);
        assert!(taps(&app).is_empty(), "the view off still tapped");
    }

    /// `i` steps in and out, out alone, off, and round; each says so.
    #[test]
    fn i_steps_the_view_and_says_so() {
        for fx in [FxType::Eq, FxType::Reverb] {
            let mut app = fx_app(&[fx], false);
            for (want, words) in [(View::Out, "out alone"), (View::Off, "signal off"), (View::InAndOut, "in (dim) and out")] {
                press(&mut app, KeyCode::Char('i'));
                assert_eq!(app.nav.analyser_view, want, "{fx:?}");
                let said = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
                assert!(said.contains(words), "{fx:?} said {said:?}");
            }
        }
    }

    /// The EQ's curve has the signal behind it while it plays — the ground
    /// tinted in the terminal, shaded bodies in a window — and nothing with
    /// no signal; its meters' row reads in and out.
    #[test]
    fn the_eq_draws_the_signal_behind_its_curve() {
        let mut quiet = fx_app(&[FxType::Eq], false);
        let mut loud = fx_app(&[FxType::Eq], false);
        playing(&mut loud, music());
        let (before, after) = (tinted(&draw(&mut quiet, 140, 42)), tinted(&draw(&mut loud, 140, 42)));
        assert!(after > before + 200, "{after} tinted cells playing, {before} quiet");
        let shown = text(&draw(&mut loud, 140, 42));
        assert!(shown.contains(" in ") && shown.contains(" out "), "no meters' row:\n{shown}");
        let _window = Window::open();
        let fills = |app: &mut App| drawn_in_a_window(app, 140, 42).1.shapes.iter().filter(|s| matches!(s, Shape::Fill { .. })).count();
        assert!(fills(&mut loud) >= fills(&mut quiet) + 2, "no bodies behind the curve in a window");
    }

    /// Every built-in effect's panel, and the faces, carry the meters' row
    /// at both sizes, in a terminal and in a window alike.
    #[test]
    fn every_effect_shows_its_signal_at_both_sizes() {
        for &fx in FxType::ALL.iter().filter(|fx| !matches!(fx, FxType::Plugin(_))) {
            for face in [false, true] {
                let mut app = fx_app(&[fx], face);
                playing(&mut app, music());
                for (w, h) in [(140, 42), (60, 16)] {
                    let shown = text(&draw(&mut app, w, h));
                    assert!(shown.contains(" out "), "{fx:?} (face {face}) at {w}x{h} has no meters' row:\n{shown}");
                }
            }
        }
    }

    /// An effect's panel (or face) playing the music, its EQ boosted and
    /// cut so the output parts from the input.
    fn scene(fx: FxType, face: bool) -> App {
        let mut app = fx_app(&[fx], face);
        if fx == FxType::Eq {
            let t = app.nav.track_cursor;
            let params = &mut app.nav.tracks[t].fx_chain[0].params;
            // Band 1's high-pass at 60 Hz, a cut at 300, a lift at 2.5k.
            params[5] = 1.0;
            params[1] = 63.0;
            params[2 * 6 + 2] = -8.0;
            params[4 * 6 + 2] = 9.0;
        }
        playing(&mut app, music());
        app
    }

    /// Saved for `phosphor-gui`'s `draw_a_terminal_dump`: `PHOS_PIXELS_DUMP`
    /// the folder; run by hand with `--ignored`.
    #[test]
    #[ignore]
    fn dump_the_live_effects_for_the_window() {
        let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
        let _window = Window::open();
        let scenes: [(&str, FxType, bool); 8] = [
            ("eq", FxType::Eq, false),
            ("eq-face", FxType::Eq, true),
            ("comp", FxType::Compressor, false),
            ("limiter", FxType::Limiter, false),
            ("gate", FxType::Gate, false),
            ("filter", FxType::Filter, false),
            ("saturator", FxType::Saturator, false),
            ("reverb", FxType::Reverb, false),
        ];
        for &(theme, tag) in &[(0usize, ""), (15, "-paper")] {
            crate::theme::set_theme(theme);
            for &(name, fx, face) in &scenes {
                let sizes: &[(u16, u16)] = if theme == 0 && fx == FxType::Eq { &[(140, 42), (60, 16)] } else { &[(140, 42)] };
                for &(w, h) in sizes {
                    let (cells, pictures) = drawn_in_a_window(&mut scene(fx, face), w, h);
                    crate::test_pixels_scenes::tests::save(&dir, &format!("live-{name}-{w}x{h}{tag}"), &cells, &pictures);
                }
            }
        }
        crate::theme::set_theme(0);
    }

    /// A window draws the live panels from the very cells the terminal
    /// gets — the EQ's, the compressor's and the limiter's, panel and face,
    /// at both sizes — and the terminal keeps no picture.
    #[test]
    fn the_live_panels_keep_the_terminals_cells() {
        for fx in [FxType::Eq, FxType::Compressor, FxType::Limiter] {
            for face in [false, true] {
                for (w, h) in [(140, 42), (60, 16)] {
                    let terminal = draw(&mut scene(fx, face), w, h);
                    assert!(crate::pixels::tests::sink_untouched(), "{fx:?}: the terminal kept a picture");
                    let _window = Window::open();
                    let (window, _) = drawn_in_a_window(&mut scene(fx, face), w, h);
                    assert!(terminal == window, "{fx:?} (face {face}) at {w}x{h}: the window's cells differ from the terminal's");
                }
            }
        }
    }

    /// The screen keeps moving while the signal shows, and rests once it
    /// has fallen to nothing.
    #[test]
    fn the_screen_rests_once_the_signal_has_fallen() {
        let mut app = fx_app(&[FxType::Eq], false);
        let moving = |app: &mut App| {
            let snapshot = app.engine.transport.snapshot();
            app.pace_signs(&snapshot, false, Default::default(), std::time::Instant::now()).moving
        };
        app.status_message = None;
        assert!(!moving(&mut app), "moving with no signal");
        playing(&mut app, music());
        assert!(moving(&mut app), "the signal does not keep the screen drawing");
        // Nothing more comes: the song stopped.
        let analyser = app.nav.analyser.as_mut().unwrap();
        for step in 0..200 {
            analyser.update(1_000 + step * 33);
        }
        assert!(!moving(&mut app), "silence kept the screen drawing");
    }
}
