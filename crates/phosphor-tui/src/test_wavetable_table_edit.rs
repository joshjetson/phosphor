//! Editing a table as a player does it: `e` on an oscillator page, a frame
//! held and drawn on with the keys, the engine given the edit, one undo a
//! ride; frames added and asked before deleting; a drag of the mouse
//! drawing every column it crosses, as one undo; and the editor drawn at
//! the smallest size.

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::wavetable::panel::{osc, osc_param};

    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::{frame, frame_at, mouse};
    use crate::test_mouse_controls::panel_app;
    use crate::test_support::press;
    use crate::ui::hit::Target;
    use crate::ui::PlotMap;

    /// The panel on oscillator A's first page, drawn, the engine's commands
    /// so far taken.
    fn on_osc_a() -> App {
        let mut app = panel_app(InstrumentType::Wavetable);
        app.nav.clip_view.synth_param_cursor = osc_param(0, osc::POS);
        app.after_input();
        frame(&mut app);
        app.drain_mixer_commands();
        app
    }

    fn tables_sent(app: &App) -> usize {
        app.drain_mixer_commands().into_iter().filter(|c| matches!(c, MixerCommand::SetWavetable { osc: 0, .. })).count()
    }

    fn points(app: &App) -> Vec<f32> {
        app.nav.table_frames(0).unwrap().points
    }

    /// `e`, Enter, a ride of k and l, Enter, Esc: the table is the
    /// oscillator's own, the engine has it, one undo takes the ride back.
    #[test]
    fn a_ride_reaches_the_engine_and_undoes_whole() {
        let mut app = on_osc_a();
        let before = points(&app);
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(crate::ui::mode_tag(&app.nav).0, "-- TABLE --");
        press(&mut app, KeyCode::Enter);
        for code in ['k', 'k', 'l', 'l', 'j'] {
            press(&mut app, KeyCode::Char(code));
        }
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.table_edit().is_none(), "Esc did not leave");
        assert_ne!(points(&app), before, "nothing was drawn");
        assert!(app.nav.user_table_reading(0).is_some(), "the table is not the oscillator's own");
        assert!(tables_sent(&app) > 0, "the engine never got the edit");
        app.perform_undo();
        app.after_input();
        assert_eq!(points(&app), before, "one undo did not take the whole ride back");
        assert!(app.nav.user_table_reading(0).is_none());
        assert!(tables_sent(&app) > 0, "the engine was not told of the undo");
    }

    /// `a` adds a frame; `d` asks, `n` keeps it, `d` and `y` delete it.
    #[test]
    fn delete_asks() {
        let mut app = on_osc_a();
        press(&mut app, KeyCode::Char('e'));
        let count = app.nav.table_frames(0).unwrap().count();
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.nav.table_frames(0).unwrap().count(), count + 1);
        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.asking_to_delete_frame());
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.nav.table_frames(0).unwrap().count(), count + 1, "n deleted the frame");
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(app.nav.table_frames(0).unwrap().count(), count);
        // A frame added at the end, the cursor on it, and the add undone:
        // the cursor comes back inside the table and the editor draws.
        press(&mut app, KeyCode::Char('L'));
        for _ in 0..count {
            press(&mut app, KeyCode::Char('l'));
        }
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.nav.table_edit().unwrap().frame, count);
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.table_frames(0).unwrap().count(), count);
        assert_eq!(app.nav.table_edit().unwrap().frame, count - 1, "the cursor was left past the end");
        frame(&mut app);
    }

    /// A drag across the frame, fast enough to skip columns, draws every
    /// column between, and is one undo step.
    #[test]
    fn a_drag_draws_a_line() {
        let mut app = on_osc_a();
        press(&mut app, KeyCode::Char('e'));
        frame(&mut app);
        let map = PlotMap(app.mouse.hits.find(Target::TablePlot).expect("no frame on the screen"));
        let steps = app.nav.undo_stack.done().len();
        let (from, to) = (map.cell_of(0.1, 0.8), map.cell_of(0.6, 0.8));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
        frame(&mut app);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), to, KeyModifiers::NONE);
        frame(&mut app);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), to, KeyModifiers::NONE);
        frame(&mut app);
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "the drag was not one step");
        let edit = app.nav.table_edit().unwrap();
        let frames = app.nav.table_frames(0).unwrap();
        let columns = edit.columns();
        let level = |c: usize| frames.column_level(edit.frame, c, columns);
        let (c0, c1) = ((0.1 * columns as f32) as usize, (0.6 * columns as f32) as usize - 1);
        for c in c0..=c1 {
            assert!((level(c) - level(c0)).abs() < 1e-3, "column {c} was skipped: {} against {}", level(c), level(c0));
        }
        assert!(level(c0) > 0.3, "the line sits at {}", level(c0));
    }

    /// The editor at the smallest size draws its frame and words, and at
    /// sizes too small for it draws nothing and does not panic.
    #[test]
    fn drawn_at_the_smallest_size() {
        let mut app = on_osc_a();
        press(&mut app, KeyCode::Char('e'));
        frame_at(&mut app, 60, 16);
        assert!(app.mouse.hits.find(Target::TablePlot).is_some(), "no frame at 60\u{00d7}16");
        let screen = crate::test_support::screen(&app, 60, 16);
        assert!(screen.contains("frame "), "no words at 60\u{00d7}16:\n{screen}");
        for (w, h) in [(20, 6), (1, 1), (0, 0), (300, 100)] {
            frame_at(&mut app, w, h);
        }
    }
}
