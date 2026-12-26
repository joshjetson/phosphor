//! The wavetable synth's modulation, played on its panel as a player plays
//! it: `a` and the depth, the chip strip, the routings list, the mouse —
//! each through the real keys and clicks, its mode tag and hints named,
//! what it changes sent to the engine and undone in one step.

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use phosphor_app::wavetable::gesture::Mode;
    use phosphor_app::wavetable::routing::{self, Placed, Source};
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::wavetable::panel::{filt, filter_param, slot, slot_param};

    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::{frame, mouse, spot};
    use crate::test_mouse_controls::panel_app;
    use crate::test_support::{press, press_shift};
    use crate::ui::hit::{Control, Target};

    fn cutoff() -> usize {
        filter_param(0, filt::CUTOFF)
    }

    fn routings(app: &App) -> Vec<Placed> {
        routing::routings(app.nav.wavetable_panel().unwrap()).collect()
    }

    fn tag(app: &App) -> &'static str {
        crate::ui::mode_tag(&app.nav).0
    }

    /// The panel on knob `knob`, its matrix emptied of Init's macro
    /// routings, drawn, its engine commands so far taken.
    fn on_knob(knob: usize) -> App {
        let mut app = panel_app(InstrumentType::Wavetable);
        let track = app.nav.track_cursor;
        for slot in 0..phosphor_dsp::wavetable::panel::SLOTS {
            for (index, value) in routing::clearing(slot) {
                app.nav.tracks[track].synth_params[index] = value;
            }
        }
        app.nav.clip_view.synth_param_cursor = knob;
        frame(&mut app);
        app.drain_mixer_commands();
        app
    }

    /// The controls sent to the engine since the last look.
    fn sent(app: &App) -> Vec<usize> {
        app.drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::SetParameter { param_index, .. } => Some(param_index),
                _ => None,
            })
            .collect()
    }

    /// `a`, Enter, five presses of `l`, Enter: the source list's first pick
    /// routed onto the knob at +30%, every change heard, one undo step that
    /// takes it all away and one redo that brings it back.
    #[test]
    fn a_routing_made_with_the_keys_is_heard_and_undone_whole() {
        let mut app = on_knob(cutoff());
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(tag(&app), "-- MOD --");
        press(&mut app, KeyCode::Enter);
        assert_eq!(tag(&app), "-- DEPTH --");
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('l'));
        }
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.nav.wavetable_mod.mode, Mode::Off));
        let made = routings(&app);
        assert_eq!(made.len(), 1);
        let r = made[0].routing;
        assert_eq!((r.source, r.dest), (Source::Lfo1, cutoff()));
        assert!((r.amount - 0.30).abs() < 1e-3, "depth {}", r.amount);
        let amount = slot_param(made[0].slot, slot::AMOUNT);
        assert!(sent(&app).contains(&amount), "the engine never heard the depth");
        app.perform_undo();
        assert!(routings(&app).is_empty(), "one undo left part of the routing");
        app.perform_redo();
        assert_eq!(routings(&app), made);
    }

    /// The chip strip: `k` off the top of the panel onto it, `l` to LFO 1,
    /// Enter picks it up, the cursor walks to a knob and Enter routes it;
    /// Esc then puts the slot back and nothing is routed.
    #[test]
    fn a_chip_is_carried_to_a_knob() {
        let mut app = on_knob(0);
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('k'));
        }
        assert_eq!(app.nav.wavetable_mod.chip, Some(0), "k never reached the strip");
        assert_eq!(tag(&app), "-- SOURCES --");
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(tag(&app), "-- MOD \u{b7} L1 --");
        // Walking the panel still works while carrying: down off the bank
        // row the strip was reached from, then on.
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.clip_view.synth_param_cursor, 1, "j did not walk the panel");
        app.nav.clip_view.synth_param_cursor = cutoff();
        press(&mut app, KeyCode::Enter);
        assert_eq!(tag(&app), "-- DEPTH --");
        assert_eq!(routings(&app).len(), 1);
        press(&mut app, KeyCode::Esc);
        assert!(routings(&app).is_empty(), "esc kept the routing");
        assert!(sent(&app).contains(&slot_param(0, slot::SOURCE)), "the engine never heard the slot go back");
    }

    /// `A` on a routed knob lists its routings: `m` mutes, `d` asks and
    /// `y` removes; Esc closes the list.
    #[test]
    fn the_routings_list_mutes_and_removes() {
        let mut app = on_knob(cutoff());
        app.nav.route(Source::Env2, cutoff());
        app.nav.keep_mod_depth();
        press_shift(&mut app, 'A');
        assert_eq!(tag(&app), "-- ROUTINGS --");
        assert_eq!(app.nav.routing_rows().len(), 1);
        press(&mut app, KeyCode::Char('m'));
        assert!(!routings(&app)[0].routing.on, "m did not mute");
        assert_eq!(routing::onto(app.nav.wavetable_panel().unwrap(), cutoff()).mark(), "\u{25c7}", "a muted knob is not hollow");
        press(&mut app, KeyCode::Char('d'));
        assert!(app.status_message.as_ref().unwrap().0.ends_with("y/n"), "d did not ask");
        press(&mut app, KeyCode::Char('y'));
        assert!(routings(&app).is_empty(), "y did not remove");
        press(&mut app, KeyCode::Esc);
        assert!(matches!(app.nav.wavetable_mod.mode, Mode::Off));
    }

    /// The mouse: a chip dragged onto a knob routes it there and holds the
    /// depth; a click elsewhere keeps it; a right-click on the routed knob
    /// opens its routings.
    #[test]
    fn a_chip_dragged_onto_a_knob_routes_it() {
        let mut app = on_knob(cutoff());
        let from = spot(&app, Target::Control(Control::Chip(2)));
        let to = spot(&app, Target::Control(Control::Inst(cutoff())));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (from.0, from.1 + 1), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), to, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), to, KeyModifiers::NONE);
        frame(&mut app);
        assert_eq!(tag(&app), "-- DEPTH --", "the drop did not hold the depth");
        let r = routings(&app)[0].routing;
        assert_eq!((r.source, r.dest), (Source::Lfo1, cutoff()));
        let elsewhere = spot(&app, Target::Control(Control::Inst(cutoff() + 1)));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), elsewhere, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), elsewhere, KeyModifiers::NONE);
        frame(&mut app);
        assert!(matches!(app.nav.wavetable_mod.mode, Mode::Off), "a click elsewhere did not keep the depth");
        assert_eq!(routings(&app).len(), 1, "the click elsewhere lost the routing");
        let knob = spot(&app, Target::Control(Control::Inst(cutoff())));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Right), knob, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Right), knob, KeyModifiers::NONE);
        frame(&mut app);
        assert_eq!(tag(&app), "-- ROUTINGS --", "the right-click did not open the knob's routings");
    }

    /// Every chip is on the screen, at the smallest terminal too: one the
    /// keys can walk to but the screen does not show would be a hidden
    /// cursor.
    #[test]
    fn every_chip_is_drawn_at_60_by_16() {
        let mut app = on_knob(0);
        for (w, h) in [(60, 16), (140, 42)] {
            crate::test_mouse::frame_at(&mut app, w, h);
            for chip in 0..routing::CHIPS.len() {
                assert!(app.mouse.hits.find(Target::Control(Control::Chip(chip))).is_some(), "chip {chip} missing at {w}x{h}");
            }
        }
    }

    /// Every chip dragged onto a knob of every page that has one routes
    /// that source onto that knob (or, where the source cannot reach it,
    /// routes nothing), each one step taken back after.
    #[test]
    fn every_chip_drags_onto_a_knob_of_every_page() {
        let mut app = on_knob(cutoff());
        let count = app.nav.wavetable_panel().unwrap().len();
        let sections = phosphor_app::device::sections::panel_sections(InstrumentType::Wavetable, count);
        let mut pages = 0;
        for section in sections.iter() {
            let Some(knob) = (section.start..section.end).find(|&i| phosphor_dsp::wavetable::panel::is_destination(i)) else { continue };
            pages += 1;
            for (chip, &source) in routing::CHIPS.iter().enumerate() {
                app.nav.clip_view.synth_param_cursor = knob;
                frame(&mut app);
                let from = spot(&app, Target::Control(Control::Chip(chip)));
                let to = spot(&app, Target::Control(Control::Inst(knob)));
                mouse(&mut app, MouseEventKind::Down(MouseButton::Left), from, KeyModifiers::NONE);
                mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (from.0, from.1 + 1), KeyModifiers::NONE);
                mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), to, KeyModifiers::NONE);
                mouse(&mut app, MouseEventKind::Up(MouseButton::Left), to, KeyModifiers::NONE);
                frame(&mut app);
                press(&mut app, KeyCode::Enter);
                let made: Vec<_> = routings(&app).iter().map(|p| (p.routing.source, p.routing.dest)).collect();
                if routing::refusal(source, knob).is_some() {
                    assert!(made.is_empty(), "{source:?} reached {} which it cannot", section.name);
                } else {
                    assert_eq!(made, vec![(source, knob)], "chip {chip} dropped on {} ({knob})", section.name);
                    app.perform_undo();
                    app.after_input();
                }
                assert!(routings(&app).is_empty(), "the routing was not taken back");
            }
        }
        assert!(pages >= 10, "only {pages} pages had a knob to drop on");
    }

    /// The source list at the smallest size: every source reached with `j`
    /// is drawn, the list scrolling to it.
    #[test]
    fn the_source_list_fits_60_by_16() {
        let mut app = on_knob(cutoff());
        press(&mut app, KeyCode::Char('a'));
        let sources = routing::sources();
        let start = match app.nav.wavetable_mod.mode {
            Mode::Choosing { cursor, .. } => cursor,
            _ => panic!("a opened no source list"),
        };
        for step in 0..sources.len() {
            crate::test_mouse::frame_at(&mut app, 60, 16);
            let text = crate::test_support::screen(&app, 60, 16);
            let at = (start + step).min(sources.len() - 1);
            let name = routing::source_name(sources[at]);
            assert!(text.contains(name), "{name} is not drawn at 60x16:\n{text}");
            assert_eq!(tag(&app), "-- MOD --");
            press(&mut app, KeyCode::Char('j'));
        }
    }

    /// The routings list at the smallest size: every routing reached with
    /// `j` is drawn.
    #[test]
    fn the_routings_list_fits_60_by_16() {
        let mut app = on_knob(cutoff());
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('a'));
            press(&mut app, KeyCode::Enter);
            press(&mut app, KeyCode::Enter);
            press(&mut app, KeyCode::Char('j'));
        }
        app.nav.clip_view.synth_param_cursor = cutoff();
        let made = routings(&app);
        assert!(made.len() >= 2, "too few routings made: {}", made.len());
        press_shift(&mut app, 'A');
        assert_eq!(tag(&app), "-- ROUTINGS --");
        for placed in &made {
            crate::test_mouse::frame_at(&mut app, 60, 16);
            let text = crate::test_support::screen(&app, 60, 16);
            let name = routing::source_name(placed.routing.source);
            assert!(text.contains(name), "the {name} routing is not drawn at 60x16:\n{text}");
            press(&mut app, KeyCode::Char('j'));
        }
    }

    /// Leaving the panel mid-gesture puts the gesture away: a held depth
    /// kept, a carried chip put down.
    #[test]
    fn a_gesture_left_behind_is_put_away() {
        let mut app = on_knob(cutoff());
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        app.nav.focus_pane(Pane::Tracks);
        app.after_input();
        assert!(matches!(app.nav.wavetable_mod.mode, Mode::Off));
        assert_eq!(routings(&app).len(), 1, "the held routing was lost");
        app.perform_undo();
        assert!(routings(&app).is_empty(), "the kept routing took no undo step");
    }
}
