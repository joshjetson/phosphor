//! Every key that is waiting, before the next redraw.
//!
//! The loop used to take one event per pass, so twenty keys typed or pasted
//! in one go took twenty redraws to land — fast playing arrived late and in
//! a bunch. Now a pass takes everything waiting, within a few guards:
//!
//! - The screen's geometry the keys lean on (how many columns a clip has,
//!   how many track rows fit, which way the effect panel's keys point) is
//!   brought up to date after each key, exactly as a redraw used to do
//!   between them — see [`App::follow_layout`].
//! - A plugin picked waits for the redraw that says "loading…" and then
//!   loads onto the track under the cursor, so nothing after the pick is
//!   taken until it has.
//! - Anything that is not a key — a resize — ends the burst, so the next
//!   pass reads the new size before another key is handled.
//! - A quit, or the terminal going away, ends it too.
//! - A burst is capped by count and by time, so drawing and the per-pass
//!   MIDI polling never wait on a paste.

use super::*;

/// The most events one pass takes.
const BURST_EVENTS: usize = 64;

/// The longest one pass spends taking them.
const BURST_TIME: Duration = Duration::from_millis(8);

impl App {
    /// Bring the screen's geometry the keys rely on up to date with a
    /// terminal of `w` × `h`: called before each redraw and after each key.
    pub(crate) fn follow_layout(&mut self, w: u16, h: u16) {
        // How wide the bottom bar is, for the words that have to fit in it.
        self.screen_w = w;
        // How much of a help card is on the screen, so that scrolling it
        // stops where the drawing of it does.
        self.nav.space_menu.set_terminal_rows(h);
        // ...and how much of the file picker's list is, for the same
        // reason: the keys and the drawing have to agree about where
        // the bottom of a list is.
        file_picker::follow_terminal(&mut self.nav.file_picker, h);
        // ...and the what's-new card, whose prose wraps to the width it is
        // drawn in, so its scroll clamp needs both dimensions.
        self.nav.whats_new.set_layout(h, phosphor_app::state::card_inner_width(w));
        // How many tracks the pane has room for, with the cursor's
        // among them: a pane that drew fewer rows than the keys walked
        // let the track being edited slide off the bottom. Only when the
        // room changes — every key keeps the cursor in view already
        // (`App::after_input`), so this need not walk the rows.
        let rows = crate::ui::track_rows(&self.nav, h);
        if rows != self.nav.track_rows {
            self.nav.track_rows = rows;
            self.nav.keep_cursor_in_view();
        }
        // How many strips the mixer has room for, the cursor's in sight:
        // only when the room changes, as with the tracks.
        if self.nav.mixer.open {
            let fit = crate::ui::mixer::strips_fit(&self.nav, w, h);
            if fit != self.nav.mixer.fit {
                self.nav.mixer.fit = fit;
                self.nav.keep_strip_in_view();
            }
        }
        // How the playground lays its canvas on this screen, so the keys
        // walk and scroll it as it draws.
        if self.nav.playground_screen.open {
            let shape = crate::ui::playground_shape(&self.nav, w, h);
            self.nav.playground_screen.lay(shape.view, &self.nav.playground);
        }
        // Key listen never outlives the panel it was armed from. One rule
        // here rather than a clear on each of the half-dozen ways out of a
        // panel — see `App::enforce_key_listen`.
        self.enforce_key_listen();
        self.enforce_fx_listen();
        self.enforce_tune_learn();
        self.watch_pad_keys();
        self.enforce_key_lock();
        // The rows the roll draws, so its cursor scrolls the view where
        // the drawing ends rather than a guess at it.
        let piano_h = crate::ui::piano_rows(&self.nav, w, h);
        self.nav.clip_view.piano_roll.set_view_height(piano_h);
        self.nav.refresh_piano_rows();

        // The roll's columns follow the clip's length in beats — a clip
        // opened by the key before this one has its own — and the zoom
        // spreads them over the grid's width as the screen draws it.
        self.nav.clip_view.piano_roll.grid_cells = crate::ui::roll_grid_cells(&self.nav, w, h);
        self.refresh_roll_columns();
    }

    /// Handle the events `next` hands over until it runs dry or a guard
    /// in the module notes says stop; answers how many were handled.
    pub(crate) fn drain_input(
        &mut self,
        (w, h): (u16, u16),
        mut next: impl FnMut() -> Option<Event>,
    ) -> usize {
        // Timed from the first event, not from the wait for it: a key that
        // arrives late in the frame's wait still brings its burst with it.
        let mut started: Option<std::time::Instant> = None;
        let mut handled = 0;
        // What has happened since the screen was drawn: anything at all
        // (a wheel scrolls what a click would land on), and a key or a
        // click (either can open what a wheel would scroll).
        let mut moved_on = false;
        let mut changed = false;
        while handled < BURST_EVENTS
            && started.is_none_or(|at| at.elapsed() < BURST_TIME)
            && self.running
            && !self.hangup.raised()
            && self.plugin_wait.is_none()
        {
            let Some(event) = self.mouse.waiting.take().or_else(&mut next) else { break };
            started.get_or_insert_with(std::time::Instant::now);
            handled += 1;
            let wheel = match &event {
                Event::Key(_) => {
                    // A key puts the hints back where the pointer's line was.
                    self.mouse.at = None;
                    false
                }
                // Where the pointer is, and no more: a flood of moves is
                // one store each, read by the next frame.
                Event::Mouse(mouse) if self.mouse.follow(mouse) => continue,
                // A click or the wheel acts on what the last frame showed.
                // When the screen has changed under it since, it waits for
                // the frame that shows what it is landing on: a click after
                // anything, a wheel after a key or a click. Turns of the
                // wheel, many events each, still carry on together.
                Event::Mouse(mouse) if (if is_wheel(mouse) { changed } else { moved_on }) => {
                    self.mouse.waiting = Some(event);
                    break;
                }
                Event::Mouse(mouse) => is_wheel(mouse),
                _ => false,
            };
            let key = matches!(event, Event::Key(_));
            self.handle_event(event);
            moved_on = true;
            changed |= !wheel;
            // A click ends the pass, like a resize.
            if !key && !wheel {
                break;
            }
            self.follow_layout(w, h);
        }
        // A drag goes to where the pointer got to, once for the whole pass.
        self.settle_grab();
        handled
    }
}

/// Whether a mouse event is the wheel's.
fn is_wheel(event: &crossterm::event::MouseEvent) -> bool {
    use crossterm::event::MouseEventKind as Kind;
    matches!(event.kind, Kind::ScrollUp | Kind::ScrollDown | Kind::ScrollLeft | Kind::ScrollRight)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, KeyEventState};
    use phosphor_app::state::TrackElement;
    use phosphor_core::EngineConfig;

    const SIZE: (u16, u16) = (120, 32);
    const BAR: i64 = 4 * Transport::PPQ;

    fn press(code: KeyCode) -> Event {
        Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        })
    }

    fn keys(text: &str) -> Vec<Event> {
        text.chars().map(|c| press(KeyCode::Char(c))).collect()
    }

    /// The queue, one event at a time, the way `event::read` gives it.
    fn queue(events: Vec<Event>) -> impl FnMut() -> Option<Event> {
        let mut events = events.into_iter();
        move || events.next()
    }

    /// A synth track holding a one-bar clip and an eight-bar one, its row
    /// entered with the one-bar clip under the cursor.
    fn app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        for (start, bars) in [(0, 1), (BAR, 8)] {
            let number = app.nav.tracks[track].clips.len() + 1;
            app.nav.tracks[track].clips.push(state::Clip {
                number,
                width: (bars * 4) as u16,
                has_content: false,
                start_tick: start,
                length_ticks: bars * BAR,
                notes: Vec::new(),
                hidden_notes: Vec::new(),
                controls: Vec::new(),
                audio: None,
                loop_ticks: None,
                link: None,
                groove: None,
                pattern: None,
            });
        }
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(track, 0);
        // What Tab lands on in the clip view: the roll, browsing columns.
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.piano_roll.focus = PianoRollFocus::Navigation;
        app.follow_layout(SIZE.0, SIZE.1);
        app
    }

    /// Twenty keys waiting are twenty keys handled. A pass also stops at
    /// its time budget, which a loaded debug run can spend on a key or two,
    /// so the passes are run as the real loop runs them, until the keys run
    /// out: every key lands, none twice.
    #[test]
    fn twenty_waiting_keys_all_land() {
        let mut app = app();
        app.nav.open_clip_view(app.nav.track_cursor, 1);
        app.nav.focused_pane = Pane::ClipView;
        app.follow_layout(SIZE.0, SIZE.1);
        let before = app.nav.clip_view.piano_roll.column;
        let mut waiting = queue(keys(&"l".repeat(20)));
        let mut handled = 0;
        while let n @ 1.. = app.drain_input(SIZE, &mut waiting) {
            handled += n;
        }
        assert_eq!(handled, 20);
        assert_eq!(app.nav.clip_view.piano_roll.column, before + 20);
    }

    /// The clip a key opens has its own columns for the very next key: the
    /// roll's length follows each key, not each redraw.
    #[test]
    fn a_clip_opened_mid_burst_has_its_own_length() {
        let mut app = app();
        assert_eq!(app.nav.clip_view.piano_roll.total_beats, 4);
        // `l` steps onto the eight-bar clip, Tab goes into its roll, and
        // forty more walk to its end.
        let mut burst = keys("l");
        burst.push(press(KeyCode::Tab));
        burst.extend(keys(&"l".repeat(40)));
        // Frames until the keys run out, as the real loop does: a slow
        // machine can spend a whole burst's time on opening the clip, and
        // the rest of the keys then come in the next frame.
        let mut waiting = queue(burst);
        while app.drain_input(SIZE, &mut waiting) > 0 {}
        assert_eq!(app.nav.focused_pane, Pane::ClipView);
        let pr = &app.nav.clip_view.piano_roll;
        assert_eq!(pr.total_beats, 32, "the eight-bar clip is open");
        assert_eq!(pr.column, 40.min(pr.column_count - 1), "the walk stopped short of the clip's end");
        assert!(pr.column > 4 * 4, "the walk stopped at the one-bar clip's end");
    }

    /// A plugin picked loads after the redraw that says so, onto the track
    /// it was picked on: the key after the pick waits.
    #[test]
    fn a_plugin_pick_ends_the_burst() {
        use phosphor_app::plugins::{self, host::scan::Found};
        let gain = crate::test_plugins::tests::fixture_plugin_as(
            plugins::Format::Clap,
            phosphor_test_plugin::GAIN_ID,
            false,
        );
        let gain = plugins::plugin_ref(gain).expect("the fixture is registered");
        plugins::adopt_scan(&[Found {
            format: gain.format,
            id: gain.id,
            name: gain.name,
            vendor: gain.vendor,
            version: gain.version,
            path: gain.path,
            instrument: false,
        }]);
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_cursor = 0;
        app.nav.track_selected = false;
        app.nav.fx_menu.open_at_top();
        app.nav.fx_menu.cursor = app.nav.fx_menu.item_count() - 1;
        app.fx_menu_choose();
        for event in keys("test gain") {
            app.handle_event(event);
        }
        let mut waiting = queue(vec![press(KeyCode::Enter), press(KeyCode::Char('j'))]);
        assert_eq!(app.drain_input(SIZE, &mut waiting), 1, "the pick ends the burst");
        assert!(app.plugin_wait.is_some());
        // The redraw, then the load, then the rest of the queue.
        app.load_waiting_plugin();
        assert!(
            app.nav.tracks[0].fx_chain.iter().any(|s| matches!(s.fx_type, state::FxType::Plugin(_))),
            "the plugin went onto the track it was picked on"
        );
        assert_eq!(app.drain_input(SIZE, &mut waiting), 1);
        assert_eq!(app.nav.track_cursor, 1, "the j still lands, afterwards");
    }

    /// A quit ends the burst: nothing typed after it is acted on.
    #[test]
    fn a_quit_ends_the_burst() {
        let mut app = app();
        app.nav.track_selected = false;
        let cursor = app.nav.track_cursor;
        assert_eq!(app.drain_input(SIZE, queue(keys("qkkk"))), 1);
        assert!(!app.running);
        assert_eq!(app.nav.track_cursor, cursor);
    }

    /// A resize ends it too, so the next key is handled at the new size:
    /// whatever the time budget cuts, a pass ends right after the resize.
    #[test]
    fn a_resize_ends_the_burst() {
        let mut app = app();
        let mut burst = vec![press(KeyCode::Char('l')), Event::Resize(60, 16)];
        burst.extend(keys("ll"));
        let mut waiting = queue(burst);
        let (mut handled, mut ends) = (0, Vec::new());
        while let n @ 1.. = app.drain_input(SIZE, &mut waiting) {
            handled += n;
            ends.push(handled);
        }
        assert_eq!(handled, 4);
        assert!(ends.contains(&2), "a pass carried on past the resize: passes ended at {ends:?}");
    }
}
