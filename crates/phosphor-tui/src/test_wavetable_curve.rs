//! Drawing a wavetable LFO, played as a player plays it: `e` on its page,
//! the keys and the mouse, the curve reaching the engine, one undo, and the
//! drawing kept by the song.

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::wavetable::lfo::Shape;
    use phosphor_dsp::wavetable::panel::{lfo, lfo_param};

    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::{frame, mouse, spot};
    use crate::test_mouse_controls::panel_app;
    use crate::test_support::press;
    use crate::ui::hit::Target;
    use crate::ui::PlotMap;

    /// The panel on LFO 1's page, drawn, the engine's commands so far taken.
    fn on_lfo() -> App {
        let mut app = panel_app(InstrumentType::Wavetable);
        app.nav.clip_view.synth_param_cursor = lfo_param(0, lfo::SHAPE);
        app.after_input();
        frame(&mut app);
        app.drain_mixer_commands();
        app
    }

    /// The curves the engine was sent since the last look, LFO 1's each.
    fn curves_sent(app: &App) -> Vec<phosphor_plugin::curve::Curve> {
        app.drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::SetLfoCurves { curves, .. } => Some(curves[0]),
                _ => None,
            })
            .collect()
    }

    fn points(app: &App) -> usize {
        app.nav.lfo_curve(0).unwrap().points().len()
    }

    /// `e`, a point held and raised, Esc twice: the shape is custom, the
    /// engine has the drawing, one undo takes it all back.
    #[test]
    fn a_drawing_reaches_the_engine_and_undoes_whole() {
        let mut app = on_lfo();
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(crate::ui::mode_tag(&app.nav).0, "-- CURVE --");
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Enter);
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('k'));
        }
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.curve_edit().is_none(), "two Escs did not leave");
        let drawn = app.nav.lfo_curve(0).unwrap();
        assert_eq!(Shape::of(app.nav.wavetable_panel().unwrap(), 0), Shape::Custom);
        assert_eq!(curves_sent(&app).last(), Some(&drawn), "the engine never got the drawing");
        app.perform_undo();
        app.after_input();
        assert_eq!(Shape::of(app.nav.wavetable_panel().unwrap(), 0), Shape::Sine, "the undo left the shape custom");
        assert!(app.nav.tracks[app.nav.track_cursor].lfo_curves.is_none(), "the undo left the drawing");
        assert!(!curves_sent(&app).is_empty(), "the engine was not told of the undo");
    }

    /// The editor at the smallest size: its plot laid out for the mouse,
    /// its words saying where the cursor is, every point reached with `l`;
    /// too small for it, nothing drawn and nothing broken.
    #[test]
    fn the_curve_editor_fits_60_by_16() {
        let mut app = on_lfo();
        press(&mut app, KeyCode::Char('e'));
        for point in 0..points(&app) {
            crate::test_mouse::frame_at(&mut app, 60, 16);
            assert!(app.mouse.hits.find(Target::CurvePlot).is_some(), "no plot at 60x16");
            let text = crate::test_support::screen(&app, 60, 16);
            assert!(text.contains(&format!("point {}", point + 1)), "point {} is not said at 60x16:\n{text}", point + 1);
            press(&mut app, KeyCode::Char('l'));
        }
        for (w, h) in [(20, 6), (1, 1), (0, 0)] {
            crate::test_mouse::frame_at(&mut app, w, h);
        }
    }

    /// The mouse: a click on empty space adds a point, a drag on a point
    /// moves it, a right-click deletes it.
    #[test]
    fn the_mouse_draws() {
        let mut app = on_lfo();
        press(&mut app, KeyCode::Char('e'));
        frame(&mut app);
        let map = PlotMap(app.mouse.hits.find(Target::CurvePlot).expect("no plot on the screen"));
        let before = points(&app);
        // Empty space a little above the sine's falling middle.
        let empty = map.cell_of(0.53, 0.9);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), empty, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), empty, KeyModifiers::NONE);
        frame(&mut app);
        assert_eq!(points(&app), before + 1, "a click on empty space added nothing");
        let added = app.nav.curve_edit().unwrap().point;
        let p = app.nav.lfo_curve(0).unwrap().points()[added];
        let at = map.cell_of(p.x, p.y);
        let to = (at.0, at.1.saturating_sub(2));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), to, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), to, KeyModifiers::NONE);
        frame(&mut app);
        let moved = app.nav.lfo_curve(0).unwrap().points()[added];
        assert!(moved.y > p.y, "the drag did not raise the point ({} to {})", p.y, moved.y);
        assert!(!app.nav.curve_edit().unwrap().held, "the point stayed held after the button came up");
        let at = map.cell_of(moved.x, moved.y);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Right), at, KeyModifiers::NONE);
        frame(&mut app);
        assert_eq!(points(&app), before, "a right-click did not delete the point");
        assert!(spot(&app, Target::CurvePlot).0 > 0);
    }

    /// The drawing is kept by the song, and a song without one writes
    /// nothing new.
    #[test]
    fn a_drawing_survives_the_song() {
        let dir = std::env::temp_dir().join(format!("phosphor-wt-curve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = on_lfo();
        let plain = dir.join("plain.phos");
        assert!(app.do_save(plain.to_str().unwrap()));
        assert!(!std::fs::read_to_string(&plain).unwrap().contains("lfo_curves"), "a song without a drawing wrote one");
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::Char('a'));
        let drawn = app.nav.lfo_curve(0).unwrap();
        let path = dir.join("drawn.phos");
        assert!(app.do_save(path.to_str().unwrap()));
        let mut opened = crate::test_mouse::app();
        opened.do_load(path.to_str().unwrap());
        let track = opened.nav.tracks.iter().find(|t| t.instrument_type == Some(InstrumentType::Wavetable)).unwrap();
        assert_eq!(track.lfo_curves.as_ref().map(|c| c[0]), Some(drawn), "the song lost the drawing");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
