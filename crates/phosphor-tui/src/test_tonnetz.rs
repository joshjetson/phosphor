//! The Tonnetz driven the way the front end drives it: where it may go,
//! its words, undo, saving, copy and paste, an old session's device, its
//! panel in every mode at every size, the panel's own keys, learning a pad
//! grid, a click on the lattice and on the pads, and the grid mode's
//! knobs, panel, window and clicks.

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use phosphor_core::midi_fx::tonnetz::lattice::Triad;
    use phosphor_core::midi_fx::tonnetz::colour::Colour;
    use phosphor_core::midi_fx::tonnetz::layers::Layer;
    use phosphor_core::midi_fx::tonnetz::walk::Walk;
    use phosphor_core::midi_fx::tonnetz::{
        Played, TONNETZ_BASS_PARAM, TONNETZ_CHORD_PARAM, TONNETZ_FIRST_PARAM, TONNETZ_HIGH_PARAM, TONNETZ_LOW_PARAM, TONNETZ_MODE_PARAM,
        TONNETZ_PADS_PARAM, TONNETZ_PARAMS, TONNETZ_START_PARAM, TONNETZ_TRAIL_PARAM,
    };
    use phosphor_core::midi_fx::HandKeys;
    use phosphor_core::EngineConfig;
    use phosphor_midi::message::MidiMessageType;

    use crate::app::App;
    use crate::state::{InstrumentType, MidiFxType};
    use crate::test_mouse::{frame_at, mouse};
    use crate::test_support::{press, press_shift, screen};
    use crate::ui::hit::Target;

    const SIMPLE: f32 = 0.0;
    const LAYERS: f32 = 1.0;
    const PADS: f32 = 2.0;
    const GRID: f32 = 3.0;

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

    /// A synth with the Tonnetz added in `mode` and its panel open.
    fn with_panel(mode: f32) -> (App, usize) {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.add_midi_fx(ti, MidiFxType::Tonnetz);
        app.write_midi_fx_param(ti, 0, TONNETZ_MODE_PARAM, mode);
        app.nav.clip_view.fx.open_midi(0);
        app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        app.nav.clip_view_visible = true;
        app.nav.focus_pane(crate::state::Pane::ClipView);
        app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        (app, ti)
    }

    /// The engine's word for a walk at `chord` after `trail`, sounding,
    /// with what else it says; and the keys it reports.
    fn tell_all(app: &App, ti: usize, trail: &[Triad], chord: Triad, played: Played, keys: HandKeys) {
        let mut walk = Walk::at(trail.first().copied().unwrap_or(chord));
        for &t in trail.iter().skip(1).chain(std::iter::once(&chord)) {
            walk.go(t);
        }
        let handle = app.nav.tracks[ti].handle.clone().unwrap();
        handle.walk.store(walk.to_bits(true) | played.bits(), std::sync::atomic::Ordering::Relaxed);
        handle.hand_keys.store(keys, 0);
    }

    fn played(layer: Layer) -> Played {
        Played { colour: Colour::Plain, flip: false, layer, corner: 0, octaves: 0 }
    }

    fn tell(app: &App, ti: usize, trail: &[Triad], chord: Triad) {
        let keys = HandKeys { chord: 1 << 57 | 1 << 60 | 1 << 64, pressed: 1 << 69, fitted: 1 << 57, again: 0 };
        tell_all(app, ti, trail, chord, played(Layer::Single), keys);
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
        assert_eq!(t.value_text(0, 0.0), "simple");
        assert_eq!(t.value_text(0, 1.0), "layers");
        assert_eq!(t.value_text(0, 2.0), "pads");
        assert_eq!(t.value_text(1, 60.0), "C4");
        assert_eq!(t.value_text(TONNETZ_START_PARAM, 19.0), "Am");
        assert_eq!(t.value_text(TONNETZ_LOW_PARAM, 53.0), "F3");
        assert_eq!(t.value_text(TONNETZ_HIGH_PARAM, 77.0), "F5");
        assert_eq!(t.value_text(TONNETZ_BASS_PARAM, 2.0), "lowest");
        assert_eq!(t.value_text(TONNETZ_TRAIL_PARAM, 0.0), "off");
        assert_eq!(t.value_text(TONNETZ_TRAIL_PARAM, 4.0), "4");
        assert_eq!(t.value_text(TONNETZ_PADS_PARAM, 3.0), "lpad");
        assert_eq!(t.value_text(TONNETZ_FIRST_PARAM, 36.0), "C2");
        // A knob the mode does not use is drawn dim.
        let defaults: Vec<f32> = TONNETZ_PARAMS.iter().map(|p| p.default).collect();
        assert!(!t.param_active(&defaults, 1), "the split does nothing in the layers");
        assert!(t.param_active(&defaults, TONNETZ_START_PARAM));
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
        app.set_midi_fx_param(ti, 0, TONNETZ_PADS_PARAM, 1.0);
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
        assert_eq!(app.nav.tracks[second].midi_fx[0].params[TONNETZ_PADS_PARAM], 1.0);
        app.perform_undo();
        assert!(app.nav.tracks[second].midi_fx.is_empty(), "one u lifts the paste");
        app.perform_undo();
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[TONNETZ_START_PARAM], 0.0);
    }

    /// A device saved before the layers came — ten knobs, mode 0 — opens
    /// as the simple layout it always was, and the knobs it never had turn
    /// as soon as they are reached for.
    #[test]
    fn an_old_session_opens_in_the_simple_layout() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.add_midi_fx(ti, MidiFxType::Tonnetz);
        let mut stored = crate::session::midi_fx_to_session(&app.nav.tracks[ti].midi_fx);
        stored[0].params = vec![0.0, 60.0, 19.0, 53.0, 77.0, 0.0, 0.0, 0.0, 0.0, 4.0];
        let (rack, _) = crate::session::midi_fx_from_session(&stored);
        app.nav.tracks[ti].midi_fx = rack;
        app.install_midi_fx(ti);
        let t = MidiFxType::Tonnetz;
        let params = &app.nav.tracks[ti].midi_fx[0].params;
        assert_eq!(t.value_text(0, params[0]), "simple");
        assert!(t.param_active(params, 1), "the split works in the simple layout");
        app.set_midi_fx_param(ti, 0, TONNETZ_MODE_PARAM, PADS);
        app.set_midi_fx_param(ti, 0, TONNETZ_PADS_PARAM, 0.0);
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[TONNETZ_PADS_PARAM], 0.0, "a knob the old session lacked");
        app.nav.clip_view.fx.open_midi(0);
        app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        app.nav.clip_view_visible = true;
        let _ = screen(&app, 140, 40);
    }

    /// The simple layout's panel draws the walk the engine reports: the
    /// chord, its numeral, the move, the path and the key map — and the
    /// smallest screen still names the chord, odd sizes without a panic.
    #[test]
    fn the_panel_draws_the_walk() {
        let (app, ti) = with_panel(SIMPLE);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("tonnetz simple"), "{shown}");
        assert!(shown.contains("home"), "a walk not yet started says so: {shown}");
        let c = Triad::C;
        tell(&app, ti, &[c, c.r()], c.r().l());
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("IV of C"), "F is IV of C: {shown}");
        assert!(shown.contains("L \u{00b7} Am\u{2192}F"), "{shown}");
        assert!(shown.contains("C \u{203A} Am \u{203A} F"), "{shown}");
        assert!(shown.contains("m3\u{2191}") && shown.contains("Dm"), "the key map: {shown}");
        let small = screen(&app, 60, 16);
        assert!(small.contains("tonnetz simple \u{00b7} F"), "{small}");
    }

    /// The layers' panel: the ribbon names every layer and lights the one
    /// the last move key was on, and the keys under it are that layer's —
    /// the named moves after a key in C5, with the move written in words
    /// and the mediants numbered in the chord's case.
    #[test]
    fn the_layers_panel_shows_the_layer_in_play() {
        let (app, ti) = with_panel(LAYERS);
        let shown = screen(&app, 140, 40);
        for name in ["bass", "start", "moves", "two-step", "named", "colour", "voicing"] {
            assert!(shown.contains(name), "{name} missing: {shown}");
        }
        let c = Triad::C;
        let g = Triad::new(7, false);
        let mut seven = played(Layer::Named);
        seven.colour = Colour::Dom7;
        let keys = HandKeys { chord: 1 << 55 | 1 << 59 | 1 << 62 | 1 << 65, pressed: 1 << 79, fitted: 1 << 55, again: 0 };
        tell_all(&app, ti, &[c], g, seven, keys);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("V/V") && shown.contains("bk7") && shown.contains("bIII"), "the named keys: {shown}");
        assert!(shown.contains("the V7 \u{00b7} C\u{2192}G"), "the move in words: {shown}");
        assert!(shown.contains("G7"), "the chord in its colour: {shown}");
        let small = screen(&app, 60, 16);
        assert!(small.contains("tonnetz layers \u{00b7} G7"), "{small}");
        let a_minor = Triad::new(9, true);
        tell_all(&app, ti, &[c], a_minor, played(Layer::Named), keys);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("biii") && !shown.contains("bIII"), "from Am the mediants are minor: {shown}");
    }

    /// The pads' panel draws the grid: every pad a note, the corner the
    /// start chord's root, the two shapes spelled out under it, and the
    /// chord three held pads make named — and under everything a keyboard
    /// the panel's width with the notes sounding lit and named, so a chord
    /// found on the pads can be learnt on the keys. The smallest screen
    /// names the notes instead.
    #[test]
    fn the_pads_panel_draws_the_grid() {
        let (app, ti) = with_panel(PADS);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("tonnetz pads"), "{shown}");
        assert!(shown.contains("\u{231E} major"), "{shown}");
        assert!(shown.contains("bottom-left C"), "{shown}");
        assert!(shown.contains("no chord \u{00b7} hold pads"), "the keyboard says what it is for: {shown}");
        // The Launchpad's pads 11, 12 and 21: C, G and E.
        let keys = HandKeys { chord: 1 << 55 | 1 << 60 | 1 << 64, pressed: 1 << 11 | 1 << 12 | 1 << 21, fitted: 0, again: 0 };
        let mut at = played(Layer::Single);
        at.corner = 0;
        tell_all(&app, ti, &[], Triad::C, at, keys);
        for (w, h) in [(140, 40), (200, 60)] {
            let shown = screen(&app, w, h);
            assert!(shown.contains("C \u{00b7} G3  C4  E4"), "the chord and its notes: {shown}");
            let under = shown.lines().find(|l| l.contains("G3") && l.contains("E4") && !l.contains('\u{00b7}'));
            assert!(under.is_some(), "each note named under its key: {shown}");
        }
        let small = screen(&app, 60, 16);
        assert!(small.contains("tonnetz pads \u{00b7} C "), "the pads' chord named, its inversion not: {small}");
        assert!(small.contains("C \u{00b7} G3  C4  E4"), "the notes named where no keyboard fits: {small}");
    }

    /// Every mode at every size: nothing panics, and the smallest still
    /// shows the mode and the chord.
    #[test]
    fn every_mode_fits_every_size() {
        for mode in [SIMPLE, LAYERS, PADS] {
            let (app, _) = with_panel(mode);
            for (w, h) in [(61, 17), (89, 20), (90, 14), (99, 23), (120, 32), (200, 60), (1, 1), (0, 0)] {
                let _ = screen(&app, w, h);
            }
            for (w, h) in [(60, 16), (140, 40)] {
                let shown = screen(&app, w, h);
                assert!(shown.contains("tonnetz"), "{mode} at {w}x{h}: {shown}");
            }
        }
    }

    /// `G` makes the chord the walk is on the start chord, as one undo
    /// step; `g` and `x` answer in words; none of them on a bypassed
    /// device.
    #[test]
    fn the_panel_keys() {
        let (mut app, ti) = with_panel(LAYERS);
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
        press(&mut app, KeyCode::Char('r'));
        assert!(status(&app).contains("turn mode to pads"), "{}", status(&app));
        app.set_midi_fx_bypass(ti, 0, true);
        press(&mut app, KeyCode::Char('g'));
        assert!(status(&app).contains("bypassed"), "{}", status(&app));
    }

    /// `r` on the pads learns the grid from two pads: the bottom-left one,
    /// then the one above it. Rows ten apart are the Launchpad; four apart
    /// a 4×4 from the first pad's note — one undo step, the notes still
    /// heard; Esc calls it off; a gap no layout has says so.
    #[test]
    fn r_learns_the_pad_grid() {
        let (mut app, ti) = with_panel(PADS);
        let hit = |app: &mut App, note: u8| {
            app.handle_tap_event(MidiMessageType::NoteOn { channel: 0, note, velocity: 100 }, None);
            app.handle_tap_event(MidiMessageType::NoteOff { channel: 0, note, velocity: 0 }, None);
        };
        app.set_midi_fx_param(ti, 0, TONNETZ_PADS_PARAM, 2.0);
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(status(&app), "hit the bottom-left pad \u{00b7} esc cancels");
        hit(&mut app, 44);
        assert!(status(&app).starts_with("now the pad just above it"), "{}", status(&app));
        hit(&mut app, 48);
        let params = &app.nav.tracks[ti].midi_fx[0].params;
        assert_eq!((params[TONNETZ_PADS_PARAM], params[TONNETZ_FIRST_PARAM]), (0.0, 44.0), "a 4×4 from G#2");
        assert!(status(&app).starts_with("pads learnt") && status(&app).chars().count() <= 60, "{}", status(&app));
        app.perform_undo();
        let params = &app.nav.tracks[ti].midi_fx[0].params;
        assert_eq!((params[TONNETZ_PADS_PARAM], params[TONNETZ_FIRST_PARAM]), (2.0, 36.0), "one u puts both back");
        press(&mut app, KeyCode::Char('r'));
        hit(&mut app, 11);
        hit(&mut app, 21);
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[TONNETZ_PADS_PARAM], 3.0, "rows ten apart: the Launchpad");
        assert_eq!(status(&app), "pads learnt \u{00b7} Programmer mode \u{00b7} u undoes");
        press(&mut app, KeyCode::Char('r'));
        hit(&mut app, 40);
        hit(&mut app, 47);
        assert!(status(&app).contains("need 4, 8 or 10"), "{}", status(&app));
        press(&mut app, KeyCode::Char('r'));
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.clip_view.fx.pad_learn.is_none() && status(&app).contains("cancelled"), "{}", status(&app));
        assert!(app.nav.clip_view.fx.midi_slot.is_some(), "the esc called off the learn, not the panel");
    }

    /// A triangle on the lattice is a place the mouse can press: it plays
    /// the keys that name its chord — under the split in the simple
    /// layout, in the C2 octave in the layers — for as long as the button
    /// is held, and the hint bar names it first.
    #[test]
    fn a_click_on_a_triangle_plays_its_chord() {
        for (mode, keys) in [(SIMPLE, [Some(45), Some(48), None]), (LAYERS, [Some(45), Some(36), Some(40)])] {
            let (mut app, _) = with_panel(mode);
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
            assert_eq!([grab.sounding, grab.sounding_also[0], grab.sounding_also[1]], keys, "mode {mode}");
            mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
            app.settle_grab();
            assert!(app.mouse.grab.is_none(), "the button came up and the chord did not");
        }
    }

    /// The grid's knobs read in words, and the ones it does not use are
    /// dim: the range (the keys set the register), and latch on a stack;
    /// the keys knob is the grid's alone. Its turns undo, save and copy.
    #[test]
    fn the_grid_s_knobs() {
        use phosphor_core::midi_fx::tonnetz::{TONNETZ_KEYS_PARAM, TONNETZ_LATCH_PARAM};
        let t = MidiFxType::Tonnetz;
        assert_eq!(t.value_text(0, GRID), "grid");
        assert_eq!(t.value_text(TONNETZ_KEYS_PARAM, 0.0), "one");
        assert_eq!(t.value_text(TONNETZ_KEYS_PARAM, 1.0), "stack");
        let mut params: Vec<f32> = TONNETZ_PARAMS.iter().map(|p| p.default).collect();
        assert!(!t.param_active(&params, TONNETZ_KEYS_PARAM), "keys does nothing in the layers");
        params[TONNETZ_MODE_PARAM] = GRID;
        assert!(t.param_active(&params, TONNETZ_KEYS_PARAM));
        assert!(!t.param_active(&params, TONNETZ_LOW_PARAM) && !t.param_active(&params, TONNETZ_HIGH_PARAM));
        assert!(t.param_active(&params, TONNETZ_LATCH_PARAM) && t.param_active(&params, TONNETZ_START_PARAM));
        params[TONNETZ_KEYS_PARAM] = 1.0;
        assert!(!t.param_active(&params, TONNETZ_LATCH_PARAM), "a stack does not latch");

        let (mut app, ti) = with_panel(GRID);
        app.set_midi_fx_param(ti, 0, TONNETZ_KEYS_PARAM, 1.0);
        let stored = crate::session::midi_fx_to_session(&app.nav.tracks[ti].midi_fx);
        let (rack, _) = crate::session::midi_fx_from_session(&stored);
        assert_eq!(rack, app.nav.tracks[ti].midi_fx, "the grid crosses a session file");
        app.copy_midi_fx(0);
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[TONNETZ_KEYS_PARAM], 0.0, "the turn undoes");
        app.perform_redo();
        app.create_instrument_track(InstrumentType::Synth);
        let second = app.nav.track_cursor;
        app.paste_midi_fx();
        let pasted = &app.nav.tracks[second].midi_fx[0].params;
        assert_eq!((pasted[TONNETZ_MODE_PARAM], pasted[TONNETZ_KEYS_PARAM]), (GRID, 1.0), "the copy carries both");
        // A device saved with twelve knobs, before the grid, opens playing
        // one chord at a time if it is turned to the grid.
        let mut old = stored.clone();
        old[0].params.truncate(12);
        let (rack, _) = crate::session::midi_fx_from_session(&old);
        assert!(t.param_active(&rack[0].params, TONNETZ_LATCH_PARAM), "latch works: the missing keys reads one");
    }

    /// The grid's panel: the rows of the keyboard named by octave, each
    /// triangle its chord, the start chord marked; the keys down named in
    /// the status line — the newest, and those held behind it, in one;
    /// all of them in a stack — and the smallest screen still names the
    /// mode and the chord.
    #[test]
    fn the_grid_panel_draws_the_keyboard() {
        use phosphor_core::midi_fx::tonnetz::TONNETZ_KEYS_PARAM;
        let (app, ti) = with_panel(GRID);
        let shown = screen(&app, 140, 40);
        for row in ["C1", "C4", "C7"] {
            assert!(shown.contains(row), "{row} missing: {shown}");
        }
        assert!(shown.contains("F4 plays C"), "at rest it says where the start is: {shown}");
        assert!(shown.contains("Gm") && shown.contains("F#m") && shown.contains("\u{25C6}"), "{shown}");
        assert!(shown.contains("C4\u{00b7}C") && shown.contains("C5\u{00b7}E"), "the ribbon names each row: {shown}");
        let em = Triad::new(4, true);
        let keys = HandKeys { chord: 1 << 59 | 1 << 64 | 1 << 67, pressed: 1 << 65 | 1 << 66, fitted: 1 << 59, again: 0 };
        tell_all(&app, ti, &[Triad::C], em, played(Layer::Single), keys);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("key F#4: Em") && shown.contains("1 held behind"), "{shown}");
        let small = screen(&app, 60, 16);
        assert!(small.contains("tonnetz grid \u{00b7} Em"), "{small}");
        let (mut app, ti) = with_panel(GRID);
        app.write_midi_fx_param(ti, 0, TONNETZ_KEYS_PARAM, 1.0);
        tell_all(&app, ti, &[Triad::C], em, played(Layer::Single), keys);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("key F4: C + key F#4: Em"), "every key of a stack: {shown}");
        for (w, h) in [(60, 16), (61, 17), (89, 20), (90, 14), (99, 23), (120, 32), (200, 60), (12, 5), (1, 1), (0, 0)] {
            let _ = screen(&app, w, h);
        }
    }

    /// A short panel shows a window of the rows, round the row played last
    /// — C7's when a key there is down, or after it comes up.
    #[test]
    fn a_small_grid_follows_the_row_played() {
        let (app, ti) = with_panel(GRID);
        let rows = |app: &App| {
            let shown = screen(app, 200, 22);
            (1..=7).filter(|o| shown.contains(&format!(" C{o} "))).collect::<Vec<_>>()
        };
        let rest = rows(&app);
        assert!(rest.contains(&4) && !rest.contains(&7), "at rest round C4: {rest:?}");
        let mut at = played(Layer::Single);
        at.octaves = 3;
        tell_all(&app, ti, &[], Triad::C, at, HandKeys::default());
        assert!(rows(&app).contains(&7), "round C7 after a key there came up: {:?}", rows(&app));
    }

    /// A panel too narrow for the triangles' names lists the octave played
    /// last, key by key with its chord, and names what sounds in its
    /// colour — Cmaj7 with the chord knob on 7th, not C.
    #[test]
    fn a_narrow_grid_lists_its_keys_and_names_what_sounds() {
        let (mut app, ti) = with_panel(GRID);
        let small = screen(&app, 60, 16);
        // The octave once at the top, each key by its letter: "C7 Gm" would
        // read as a seventh chord.
        assert!(small.contains("octave 4") && small.contains(" C  Gm") && small.contains("\u{25C6}F  C"), "{small}");
        assert!(!small.contains("C4  Gm"), "no octave on the keys: {small}");
        app.write_midi_fx_param(ti, 0, TONNETZ_CHORD_PARAM, 1.0);
        let keys = HandKeys { chord: 1 << 60 | 1 << 64 | 1 << 67 | 1 << 71, pressed: 1 << 65, fitted: 0, again: 0 };
        tell_all(&app, ti, &[], Triad::C, played(Layer::Single), keys);
        let small = screen(&app, 60, 16);
        assert!(small.contains("tonnetz grid \u{00b7} Cmaj7") && small.contains("\u{25C6}F  Cmaj"), "in its colour: {small}");
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("key F4: Cmaj7"), "so does the status line: {shown}");
    }

    /// The chord knob names every chord as it sounds, in lead-sheet marks:
    /// the title, the big letters' words, the status line, the path, the
    /// keys' chips and the grid's triangles — and its knob reads in words.
    #[test]
    fn the_chord_knob_names_chords_as_they_sound() {
        let (mut app, ti) = with_panel(LAYERS);
        let t = Triad::new;
        for (knob, chord, want) in [
            (Colour::Ninth, Triad::C, "Cmaj9"),
            (Colour::Eleventh, t(9, true), "Am11"),
            (Colour::Eleventh, Triad::C, "Cmaj9#11"),
            (Colour::Thirteenth, Triad::C, "Cmaj13"),
            (Colour::Dim7, Triad::C, "C\u{00b0}7"),
            (Colour::Dim, t(11, true), "B\u{00b0}"),
            (Colour::HalfDim, t(11, true), "B\u{00f8}7"),
            (Colour::Aug, Triad::C, "C+"),
            (Colour::Sus4, Triad::C, "Csus4"),
            (Colour::Sixth, Triad::C, "C6"),
            (Colour::Add9, Triad::C, "Cadd9"),
            (Colour::Dom7, t(9, true), "A7"),
        ] {
            app.write_midi_fx_param(ti, 0, TONNETZ_CHORD_PARAM, f32::from(knob.knob()));
            tell(&app, ti, &[], chord);
            let small = screen(&app, 60, 16);
            assert!(small.contains(&format!("tonnetz layers \u{00b7} {want} ")), "{knob:?}: {small}");
            let wide = screen(&app, 140, 40);
            let row = wide.lines().find(|l| l.contains(" chord ")).unwrap_or_default();
            assert!(row.contains(knob.label()), "the knob reads {}: {wide}", knob.label());
        }
        // In key, from C up a fifth: the path and the status name what
        // sounded — the I's maj7, the V's dominant — and the chips each
        // key's chord as it will sound.
        app.write_midi_fx_param(ti, 0, TONNETZ_CHORD_PARAM, f32::from(Colour::InKey.knob()));
        tell(&app, ti, &[Triad::C], t(7, false));
        let wide = screen(&app, 140, 40);
        assert!(wide.contains("Cmaj7\u{2192}G7"), "the status line: {wide}");
        assert!(wide.contains("Cmaj7 \u{203A} G7"), "the path: {wide}");
        // From G: up a fifth is D7, L is Bm7, R is Em7 — where every name
        // fits its chip; where one would be cut, the bare triads, so no
        // chip says "Cmaj" for Cmaj7.
        let wider = screen(&app, 180, 45);
        assert!(wider.contains(" D7 ") && wider.contains(" Bm7 ") && wider.contains(" Em7 "), "the chips, from G: {wider}");
        assert!(wide.contains(" Bm ") && !wide.contains("Cmaj "), "the chips cut: {wide}");
        assert!(wide.contains("+in key"), "the colour said once: {wide}");
        // The 11th never fits a chip: the row says so.
        app.write_midi_fx_param(ti, 0, TONNETZ_CHORD_PARAM, f32::from(Colour::Eleventh.knob()));
        assert!(screen(&app, 180, 45).contains("+11th"), "an 11th row is marked");
        // The voicing key's toggle, told by the engine: the colour off.
        let mut off = played(Layer::Single);
        off.flip = true;
        tell_all(&app, ti, &[], t(7, false), off, HandKeys::default());
        assert!(screen(&app, 60, 16).contains("tonnetz layers \u{00b7} G "), "the triad");
        // The grid names every key's chord in the knob's colour.
        let (mut grid, gi) = with_panel(GRID);
        grid.write_midi_fx_param(gi, 0, TONNETZ_CHORD_PARAM, f32::from(Colour::InKey.knob()));
        let shown = screen(&grid, 140, 40);
        assert!(shown.contains("Cmaj7") && shown.contains("G7") && shown.contains("Am7"), "{shown}");
    }

    /// Every triangle of the grid is a place: pressed, it plays the one
    /// key that plays it, and the hint bar names its chord and the key.
    #[test]
    fn a_click_on_the_grid_plays_its_key() {
        let (mut app, _) = with_panel(GRID);
        frame_at(&mut app, 140, 40);
        let key = Target::GridKey(66);
        let at = (0..40u16)
            .flat_map(|y| (0..140u16).map(move |x| (x, y)))
            .find(|&(x, y)| app.mouse.hits.at(x, y).is_some_and(|(_, t)| t == key))
            .expect("no F#4 on the grid");
        assert_eq!(crate::ui::hit::tip(key, &app.nav).unwrap(), "Em \u{00b7} iii of C \u{00b7} key F#4 \u{00b7} click plays it");
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        app.settle_grab();
        let grab = app.mouse.grab.as_ref().expect("the press took no hold");
        assert_eq!([grab.sounding, grab.sounding_also[0], grab.sounding_also[1]], [Some(66), None, None]);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
        app.settle_grab();
        assert!(app.mouse.grab.is_none());
        // `G` on the grid says where the chord now is.
        tell(&app, 0, &[Triad::C], Triad::new(4, true));
        press_shift(&mut app, 'G');
        assert_eq!(status(&app), "start is now Em \u{00b7} F4 plays it \u{00b7} u undoes");
    }

    /// On the pads every triangle is a place too: pressed, it plays its
    /// three pads' notes, and the hint bar names its chord.
    #[test]
    fn a_click_on_the_pad_grid_plays_three_pads() {
        let (mut app, _) = with_panel(PADS);
        frame_at(&mut app, 140, 40);
        let major = Target::PadTriangle([11, 12, 21]);
        let at = (0..40u16)
            .flat_map(|y| (0..140u16).map(move |x| (x, y)))
            .find(|&(x, y)| app.mouse.hits.at(x, y).is_some_and(|(_, t)| t == major))
            .expect("no C triangle on the grid");
        assert_eq!(crate::ui::hit::tip(major, &app.nav).unwrap(), "C \u{00b7} click plays its three pads");
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        app.settle_grab();
        let grab = app.mouse.grab.as_ref().expect("the press took no hold");
        assert_eq!([grab.sounding, grab.sounding_also[0], grab.sounding_also[1]], [Some(11), Some(12), Some(21)]);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
        app.settle_grab();
        assert!(app.mouse.grab.is_none());
    }

    /// The repeat knob: stay on a new device, walk on a session saved
    /// before it, dim on the grid. On stay the key that made the last move
    /// reads "again" under the lattice, its triangle unlabelled and the
    /// hint naming another key; the title says which keys name a chord and
    /// which move.
    #[test]
    fn the_panel_shows_what_the_same_key_again_does() {
        use phosphor_core::midi_fx::tonnetz::TONNETZ_REPEAT_PARAM;
        let t = MidiFxType::Tonnetz;
        let (mut app, ti) = with_panel(LAYERS);
        assert_eq!(t.value_text(TONNETZ_REPEAT_PARAM, app.nav.tracks[ti].midi_fx[0].params[TONNETZ_REPEAT_PARAM]), "stay");
        let mut old = crate::session::midi_fx_to_session(&app.nav.tracks[ti].midi_fx);
        old[0].params.truncate(TONNETZ_REPEAT_PARAM);
        let (rack, _) = crate::session::midi_fx_from_session(&old);
        assert_eq!(t.value_text(TONNETZ_REPEAT_PARAM, rack[0].params[TONNETZ_REPEAT_PARAM]), "walk", "an old song walks");
        let mut grid = rack[0].params.clone();
        grid[TONNETZ_MODE_PARAM] = GRID;
        assert!(!t.param_active(&grid, TONNETZ_REPEAT_PARAM), "the grid's keys never move");
        // G3 took the walk from C to G: on stay G3 plays G again.
        let g = Triad::new(7, false);
        let keys = HandKeys { chord: 1 << 59 | 1 << 62 | 1 << 67, pressed: 0, fitted: 1 << 59, again: 1 << 55 };
        tell_all(&app, ti, &[Triad::C], g, played(Layer::Single), keys);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("C2 names a chord, C3\u{2013}C6 move from it"), "{shown}");
        assert!(shown.contains("repeat stay"), "{shown}");
        assert!(shown.contains("\u{21bb}"), "G's chip says it strikes G again: {shown}");
        frame_at(&mut app, 140, 40);
        let d = Target::Triangle(Triad::new(2, false).index());
        let tip = crate::ui::hit::tip(d, &app.nav).unwrap_or_default();
        assert!(!tip.contains("key G"), "G plays G again on stay: {tip}");
        // On walk the same key moves on, and says so.
        app.set_midi_fx_param(ti, 0, TONNETZ_REPEAT_PARAM, 0.0);
        tell_all(&app, ti, &[Triad::C], g, played(Layer::Single), HandKeys { again: 0, ..keys });
        let tip = crate::ui::hit::tip(d, &app.nav).unwrap_or_default();
        assert!(tip.contains("key G"), "{tip}");
        let (app, _) = with_panel(SIMPLE);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("low keys name a chord, high keys move from it"), "{shown}");
        assert!(shown.contains("simple \u{00b7} repeat stay"), "{shown}");
        let (app, _) = with_panel(GRID);
        assert!(!screen(&app, 140, 40).contains("repeat"), "the grid has no repeat to say");
        let (app, _) = with_panel(LAYERS);
        assert!(screen(&app, 100, 30).contains("home \u{00b7} start C \u{00b7} repeat stay"), "narrow: after the chord");
    }
}
