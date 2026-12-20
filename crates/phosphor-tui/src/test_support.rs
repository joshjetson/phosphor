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
        if !layers().any(|l| follow::is_pending(l, song)) && !clips().any(|c| follow::clip_is_pending(c, map)) {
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
