//! The Tonnetz driven the way the front end drives it: where it may go,
//! its words, undo, saving, copy and paste, its panel at every size, the
//! panel's own keys, and a click on the lattice.

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use phosphor_core::midi_fx::tonnetz::lattice::Triad;
    use phosphor_core::midi_fx::tonnetz::walk::Walk;
    use phosphor_core::midi_fx::tonnetz::{
        TONNETZ_BASS_PARAM, TONNETZ_HIGH_PARAM, TONNETZ_LOW_PARAM, TONNETZ_START_PARAM, TONNETZ_TRAIL_PARAM,
    };
    use phosphor_core::midi_fx::HandKeys;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{InstrumentType, MidiFxType};
    use crate::test_mouse::{frame_at, mouse};
    use crate::test_support::{press, press_shift, screen};
    use crate::ui::hit::Target;

    fn fresh() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn app_with(instrument: InstrumentType) -> (App, usize) {
        let mut app = fresh();
        app.create_instrument_track(instrument);
        let ti = app.nav.track_cursor;
        (app, ti)
    }

    fn status(app: &App) -> String {
        app.status_message.clone().map(|(m, _)| m).unwrap_or_default()
    }

    /// A synth with the Tonnetz added and its panel open.
    fn with_panel() -> (App, usize) {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.add_midi_fx(ti, MidiFxType::Tonnetz);
        app.nav.clip_view.fx.open_midi(0);
        app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        app.nav.clip_view_visible = true;
        app.nav.focus_pane(crate::state::Pane::ClipView);
        app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        (app, ti)
    }

    /// The engine's word for a walk at `chord` after `trail`, sounding.
    fn tell(app: &App, ti: usize, trail: &[Triad], chord: Triad) {
        let mut walk = Walk::at(trail.first().copied().unwrap_or(chord));
        for &t in trail.iter().skip(1).chain(std::iter::once(&chord)) {
            walk.go(t);
        }
        let handle = app.nav.tracks[ti].handle.clone().unwrap();
        handle.walk.store(walk.to_bits(true), std::sync::atomic::Ordering::Relaxed);
        handle.hand_keys.store(HandKeys { chord: 1 << 57 | 1 << 60 | 1 << 64, pressed: 1 << 69, fitted: 1 << 57 }, 0);
    }

    /// It goes on pitched instruments only, says why it will not on drums,
    /// and its knobs read in words.
    #[test]
    fn it_goes_where_pitches_are_and_reads_in_words() {
        let (mut app, ti) = app_with(InstrumentType::DrumRack);
        app.add_midi_fx(ti, MidiFxType::Tonnetz);
        assert!(app.nav.tracks[ti].midi_fx.is_empty(), "a tonnetz went on a Drum Rack");
        let said = status(&app);
        assert!(said.contains("needs pitched notes") && said.chars().count() <= 60, "{said}");
        let t = MidiFxType::Tonnetz;
        assert_eq!(t.menu_label(), "tonnetz \u{00b7} midi");
        assert_eq!(t.value_text(0, 0.0), "walk");
        assert_eq!(t.value_text(1, 60.0), "C4");
        assert_eq!(t.value_text(TONNETZ_START_PARAM, 19.0), "Am");
        assert_eq!(t.value_text(TONNETZ_LOW_PARAM, 53.0), "F3");
        assert_eq!(t.value_text(TONNETZ_HIGH_PARAM, 77.0), "F5");
        assert_eq!(t.value_text(TONNETZ_BASS_PARAM, 2.0), "lowest");
        assert_eq!(t.value_text(TONNETZ_TRAIL_PARAM, 0.0), "off");
        assert_eq!(t.value_text(TONNETZ_TRAIL_PARAM, 4.0), "4");
    }

    /// Adding and turning are undo steps; the device crosses a session file
    /// with its knobs; copy and paste carry them.
    #[test]
    fn undo_save_and_copy() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.add_midi_fx(ti, MidiFxType::Tonnetz);
        app.set_midi_fx_param(ti, 0, TONNETZ_START_PARAM, 19.0);
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[TONNETZ_START_PARAM], 0.0, "the turn did not undo");
        app.perform_redo();
        app.set_midi_fx_param(ti, 0, TONNETZ_BASS_PARAM, 1.0);
        let stored = crate::session::midi_fx_to_session(&app.nav.tracks[ti].midi_fx);
        assert_eq!(stored[0].kind, "tonnetz");
        let (rack, dropped) = crate::session::midi_fx_from_session(&stored);
        assert_eq!(dropped, 0);
        assert_eq!(rack, app.nav.tracks[ti].midi_fx);
        app.copy_midi_fx(0);
        app.create_instrument_track(InstrumentType::Synth);
        let second = app.nav.track_cursor;
        app.paste_midi_fx();
        assert_eq!(app.nav.tracks[second].midi_fx[0].params[TONNETZ_START_PARAM], 19.0, "the settings did not travel");
        app.perform_undo();
        assert!(app.nav.tracks[second].midi_fx.is_empty(), "one u lifts the paste");
        app.perform_undo();
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[TONNETZ_START_PARAM], 0.0);
    }

    /// The panel draws the walk the engine reports: the chord, its numeral,
    /// the move, the path and the key map — and the smallest screen still
    /// names the chord, odd sizes without a panic.
    #[test]
    fn the_panel_draws_the_walk() {
        let (app, ti) = with_panel();
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("tonnetz walk"), "{shown}");
        assert!(shown.contains("home"), "a walk not yet started says so: {shown}");
        let c = Triad::C;
        tell(&app, ti, &[c, c.r()], c.r().l());
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("IV of C"), "F is IV of C: {shown}");
        assert!(shown.contains("L \u{00b7} Am\u{2192}F"), "{shown}");
        assert!(shown.contains("C \u{203A} Am \u{203A} F"), "{shown}");
        assert!(shown.contains("m3\u{2191}") && shown.contains("Dm"), "the key map: {shown}");
        let small = screen(&app, 60, 16);
        assert!(small.contains("tonnetz walk \u{00b7} F"), "{small}");
        for (w, h) in [(61, 17), (89, 20), (90, 14), (99, 23), (120, 32), (200, 60)] {
            let _ = screen(&app, w, h);
        }
    }

    /// `G` makes the chord the walk is on the start chord, as one undo
    /// step; `g` and `x` answer in words; none of them on a bypassed
    /// device.
    #[test]
    fn the_panel_keys() {
        let (mut app, ti) = with_panel();
        tell(&app, ti, &[Triad::C], Triad::new(8, false));
        press_shift(&mut app, 'G');
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[TONNETZ_START_PARAM], 16.0, "Ab is index 16");
        assert_eq!(status(&app), "start is now Ab \u{00b7} g comes back here");
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[TONNETZ_START_PARAM], 0.0);
        press(&mut app, KeyCode::Char('g'));
        assert!(status(&app).starts_with("back home to C"), "{}", status(&app));
        press(&mut app, KeyCode::Char('x'));
        assert!(status(&app).starts_with("stopped") && status(&app).chars().count() <= 60, "{}", status(&app));
        app.set_midi_fx_bypass(ti, 0, true);
        press(&mut app, KeyCode::Char('g'));
        assert!(status(&app).contains("bypassed"), "{}", status(&app));
    }

    /// A triangle on the lattice is a place the mouse can press: it plays
    /// the keys under the split that name its chord, for as long as the
    /// button is held, and the hint bar names it first.
    #[test]
    fn a_click_on_a_triangle_plays_its_chord() {
        let (mut app, _) = with_panel();
        frame_at(&mut app, 140, 40);
        let am = Triad::C.r().index();
        let at = (0..40u16)
            .flat_map(|y| (0..140u16).map(move |x| (x, y)))
            .find(|&(x, y)| app.mouse.hits.at(x, y).is_some_and(|(_, t)| t == Target::Triangle(am)))
            .expect("no Am on the lattice");
        mouse(&mut app, MouseEventKind::Moved, at, KeyModifiers::NONE);
        frame_at(&mut app, 140, 40);
        let tip = crate::ui::hit::tip(Target::Triangle(am), &app.nav).unwrap();
        assert_eq!(tip, "Am \u{00b7} click plays it \u{00b7} key A (R)");
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        app.settle_grab();
        let grab = app.mouse.grab.as_ref().expect("the press took no hold");
        assert_eq!((grab.sounding, grab.sounding_also), (Some(45), Some(48)), "A2 and C3 name Am under C4");
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
        app.settle_grab();
        assert!(app.mouse.grab.is_none(), "the button came up and the chord did not");
    }
}
