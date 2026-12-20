//! The buttons at the top left: `menu`, and `undo` and `redo` where there
//! is room — the three things a GUI's top left always has, for a player who
//! would rather click. Each is a key: `menu` is Space, `undo` is u, `redo`
//! is Ctrl+R, pressed through the keys' own door, so a button can never do
//! what its key would not.
//!
//! ```text
//!  menu      ◆ phosphor  ■ STOP …      two rows: menu over undo and redo
//!  undo redo untitled
//!  menu undo redo ¹phosphor  …         one row, 100 columns or more
//!  menu   play:off  bpm:120 …          under 100: the menu alone
//! ```

use crossterm::event::{KeyCode, KeyModifiers};

use super::super::*;

/// The width from which undo and redo are drawn: under it the transport's
/// own fields and beat lights need every column, and both are in the
/// menu's undo history.
const UNDO_FROM: u16 = 100;

type Button = (&'static str, Target);

const MENU: Button = ("menu", Target::Press(KeyCode::Char(' '), KeyModifiers::NONE));
const UNDO: Button = ("undo", Target::Press(KeyCode::Char('u'), KeyModifiers::NONE));
const REDO: Button = ("redo", Target::Press(KeyCode::Char('r'), KeyModifiers::CONTROL));
/// Space X, from the song's screen and back to it from the playground.
const PLAYGROUND: Button = ("playground", Target::Action(SpaceAction::Playground));
const SONG: Button = ("song", Target::Action(SpaceAction::Playground));
/// The playground's button while its decks play under the song's screen:
/// the sound is never from nowhere the screen shows.
const PLAYING: Button = ("\u{25B6} playground", Target::Action(SpaceAction::Playground));
/// ...and while the set is being recorded: a recording never runs unseen.
const RECORDING: Button = ("\u{25CF} rec playground", Target::Action(SpaceAction::Playground));

/// Draw the buttons at the left of the top bar's `area` and register each
/// where it landed. Answers the room left for the rest of the bar.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) -> Rect {
    // The practice room keeps undo to itself: nothing there is undone.
    let undoes = area.width >= UNDO_FROM && !nav.practice.open;
    let room = match (nav.playground_screen.open, nav.playground_screen.recording.is_some(), nav.playground.decks_playing()) {
        (true, ..) => SONG,
        (false, true, _) => RECORDING,
        (false, false, true) => PLAYING,
        (false, false, false) => PLAYGROUND,
    };
    let one_row = [MENU, UNDO, REDO, room];
    let rows: &[&[Button]] = match (area.height >= 2, undoes) {
        (true, true) => &[&[MENU, room], &[UNDO, REDO]],
        (false, true) => &[&one_row],
        (_, false) => &[&[MENU]],
    };
    // A cell's margin at the left, as the bottom bar's mode tag has; the
    // bar's own cell there still focuses the transport.
    let left = area.x + 1;
    let mut width = 0;
    for (y, row) in (area.y..).zip(rows.iter()) {
        let mut x = left;
        let mut spans = Vec::with_capacity(2 * row.len());
        for &(word, target) in *row {
            let w = word.chars().count() as u16;
            hits.add(Rect::new(x, y, w, 1).intersection(area), target);
            spans.push(Span::styled(word, theme::key_hint()));
            spans.push(Span::styled(" ", theme::bg()));
            x += w + 1;
        }
        width = width.max(x - area.x);
        frame.render_widget(Paragraph::new(Line::from(spans)), Rect { x: left, y, height: 1, width: area.width.saturating_sub(1) });
    }
    // Each word's trailing space is the gap after the last, so the buttons
    // never read as a field.
    let used = width.min(area.width);
    Rect { x: area.x + used, width: area.width - used, ..area }
}
