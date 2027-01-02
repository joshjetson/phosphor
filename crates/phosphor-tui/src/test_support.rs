//! What a journey test needs to play the app: a key, a shifted key, and
//! the screen as text.
//!
//! One copy. Several older suites carry their own; new suites use these.

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

use crate::app::App;

pub(crate) fn press(app: &mut App, code: KeyCode) {
    app.handle_event(Event::Key(KeyEvent {
        code,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    }));
}

/// A key with shift down, the way a terminal sends it: the uppercase
/// character *and* the modifier.
pub(crate) fn press_shift(app: &mut App, ch: char) {
    app.handle_event(Event::Key(KeyEvent {
        code: KeyCode::Char(ch),
        modifiers: KeyModifiers::SHIFT,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    }));
}

/// A key with control down: `Ctrl+R` redoes.
pub(crate) fn press_ctrl(app: &mut App, ch: char) {
    app.handle_event(Event::Key(KeyEvent {
        code: KeyCode::Char(ch),
        modifiers: KeyModifiers::CONTROL,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    }));
}

/// A key with `modifiers` down: Shift and an arrow, Ctrl and an arrow.
pub(crate) fn press_with(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_event(Event::Key(KeyEvent { code, modifiers, kind: KeyEventKind::Press, state: KeyEventState::NONE }));
}

/// In the open effects browser, walk to `entry` by the keys alone: up the
/// sections to the top, down to the entry's section, into its list and
/// down to the entry. On the Plugins section the `l` opens their list, as
/// it does for a player.
pub(crate) fn pick_fx(app: &mut App, entry: phosphor_app::state::fx_browser::Entry) {
    use phosphor_app::state::fx_browser::{catalog::section_of, Section};
    press(app, KeyCode::Char('h'));
    for _ in 0..Section::ALL.len() {
        press(app, KeyCode::Char('k'));
    }
    let section = section_of(entry);
    for _ in 0..section.index() {
        press(app, KeyCode::Char('j'));
    }
    press(app, KeyCode::Char('l'));
    if section == Section::Plugins {
        return;
    }
    for _ in 0..8 {
        press(app, KeyCode::Char('k'));
    }
    let row = app.nav.fx_menu.items().iter().position(|&e| e == entry).unwrap_or(0);
    for _ in 0..row {
        press(app, KeyCode::Char('j'));
    }
}

/// Type a line into whatever has the keys, a character at a time.
pub(crate) fn type_line(app: &mut App, text: &str) {
    for ch in text.chars() {
        press(app, KeyCode::Char(ch));
    }
}

/// What the running application would be showing, as text.
pub(crate) fn screen(app: &App, width: u16, height: u16) -> String {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let snapshot = app.engine.transport.snapshot();
    let status = app.live_status();
    terminal
        .draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, status))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The screen as a terminal would be sent it — colours, bold, reversed —
/// for a picture of it to be made outside the test.
pub(crate) fn screen_ansi(app: &App, width: u16, height: u16) -> Vec<u8> {
    use ratatui::style::{Color, Modifier};
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let snapshot = app.engine.transport.snapshot();
    let status = app.live_status();
    terminal.draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, status)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let sgr = |color: Color, ground: u8| match color {
        Color::Rgb(r, g, b) => format!("\x1b[{ground}8;2;{r};{g};{b}m"),
        Color::Indexed(i) => format!("\x1b[{ground}8;5;{i}m"),
        Color::Reset => format!("\x1b[{ground}9m"),
        other => {
            let named = [Color::Black, Color::Red, Color::Green, Color::Yellow, Color::Blue, Color::Magenta, Color::Cyan, Color::Gray];
            named.iter().position(|&c| c == other).map_or_else(|| format!("\x1b[{ground}9m"), |i| format!("\x1b[{ground}{i}m"))
        }
    };
    let mut out = String::from("\x1b[2J\x1b[H");
    for y in 0..height {
        out.push_str(&format!("\x1b[{};1H", y + 1));
        for x in 0..width {
            let cell = &buffer[(x, y)];
            out.push_str("\x1b[0m");
            out.push_str(&sgr(cell.fg, 3));
            out.push_str(&sgr(cell.bg, 4));
            if cell.modifier.contains(Modifier::BOLD) {
                out.push_str("\x1b[1m");
            }
            if cell.modifier.contains(Modifier::REVERSED) {
                out.push_str("\x1b[7m");
            }
            out.push_str(cell.symbol());
        }
    }
    out.push_str("\x1b[0m");
    out.into_bytes()
}

/// Poll `done` as the frame loop polls a job, until it says the job is
/// over. The two minutes guard against a job that never ends; they are
/// not a timing — a busy machine only makes it poll longer.
pub(crate) fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let guard = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !done() {
        assert!(std::time::Instant::now() < guard, "{what}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A freeze the keys started, run out as the frame loop polls it.
pub(crate) fn finish_freeze(app: &mut App) {
    wait_until("the freeze never finished", || {
        app.poll_freeze();
        app.freeze_job.is_none()
    });
}

/// A bounce or a join, run out as the frame loop polls it.
pub(crate) fn finish_bounce(app: &mut App) {
    wait_until("the bounce never finished", || {
        app.poll_bounce();
        app.bounce_job.is_none()
    });
}

/// An export the panel started, run out as the frame loop polls it.
pub(crate) fn finish_export(app: &mut App) {
    wait_until("the export never finished", || {
        app.poll_export();
        app.export_job.is_none()
    });
}

/// Frames, as the main loop runs them, until no loop on any pad and no
/// recording is waiting for its tempo render — and every synced one is
/// playing one, so a test built on this cannot pass by never having
/// stretched anything.
pub(crate) fn settle_stretch(app: &mut App) {
    use phosphor_app::stretch::{follow, SyncMode};
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        app.follow_tempo();
        let song = app.nav.tempo.base_bpm();
        let layers = || app.nav.tracks.iter().filter_map(|t| t.sampler.as_deref()).flat_map(|s| s.all_layers());
        let clips = || app.nav.tracks.iter().flat_map(|t| t.clips.iter());
        let map = &app.nav.tempo;
        // A clip's take sung with its moved notes waits the same way.
        let sung = || clips().filter_map(|c| c.audio.as_ref()).any(follow::pitch_is_pending);
        if !layers().any(|l| follow::is_pending(l, song)) && !clips().any(|c| follow::clip_is_pending(c, map)) && !sung() {
            for layer in layers().filter(|l| l.sync != SyncMode::Off && l.bpm.is_some_and(|b| (b - song).abs() > 0.005)) {
                assert!(layer.follow.is_some(), "{} settled on its recording", layer.name);
            }
            for audio in clips().filter_map(|c| c.audio.as_ref()).filter(|a| a.sync != SyncMode::Off && !map.is_constant()) {
                assert!(audio.follow.is_some(), "a synced recording settled on its take");
            }
            return;
        }
        assert!(std::time::Instant::now() < deadline, "a render never landed");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
