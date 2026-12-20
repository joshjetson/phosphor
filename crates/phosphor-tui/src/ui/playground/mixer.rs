//! The mixer strip under the circles: deck A at the left, the crossfader
//! and the automatic mix in the middle, deck B at the right. Each deck
//! says what it holds, how long it has left as a bar that drains, and has
//! its cue switch and its stop.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use phosphor_app::playground::decks::{clock_words, Deck};
use phosphor_app::playground::screen::Focus;
use phosphor_core::mixer::playground::Views;

use super::super::hit::{HitMap, Spot, Target};
use super::super::kit::meter::{bar_h, rail};
use super::super::kit::put_str;
use crate::state::NavState;
use crate::theme;

pub(super) fn render(buf: &mut Buffer, area: Rect, nav: &NavState, views: &Views, hits: &mut HitMap) {
    let fader_w = (area.width / 4).clamp(12, 28).min(area.width);
    let deck_w = (area.width - fader_w) / 2;
    let a = Rect { width: deck_w, ..area };
    let middle = Rect { x: area.x + deck_w, width: area.width - 2 * deck_w, ..area };
    let b = Rect { x: middle.right(), width: deck_w, ..area };
    deck(buf, a, Deck::A, nav, views, hits);
    fader(buf, middle, nav, hits);
    deck(buf, b, Deck::B, nav, views, hits);
}

/// One deck's two rows: what it holds, its cue and its stop; then the bar
/// of what it has left and the time.
fn deck(buf: &mut Buffer, area: Rect, deck: Deck, nav: &NavState, views: &Views, hits: &mut HitMap) {
    if area.width < 8 {
        return;
    }
    let pg = &nav.playground;
    let song = super::song(nav);
    let colour = theme::deck_color(deck);
    let (x, y) = (area.x + 1, area.y);
    let letter = Style::default().fg(colour).add_modifier(Modifier::BOLD);
    put_str(buf, x, y, deck.letter(), letter);
    // The switches at the right: the cue, lit while it is on, and the stop.
    let cued = pg.deck_cued(deck);
    let cue_at = area.right().saturating_sub(6);
    let cue = if cued { Style::default().fg(theme::cue_color()).add_modifier(Modifier::BOLD) } else { theme::quiet() };
    put_str(buf, cue_at, y, "cue", cue);
    hits.add(Rect::new(cue_at, y, 3, 1), Target::Playground(Spot::DeckCue(deck)));
    put_str(buf, cue_at + 4, y, "\u{25A0}", theme::quiet());
    hits.add(Rect::new(cue_at + 4, y, 1, 1), Target::Playground(Spot::DeckStop(deck)));
    let name_room = usize::from(cue_at.saturating_sub(x + 3));
    let Some(held) = pg.deck_view(deck, views, song) else {
        let empty = match deck {
            Deck::A => "empty \u{b7} enter launches",
            Deck::B => "empty \u{b7} the next launch",
        };
        put_str(buf, x + 2, y, &phosphor_app::state::elide_right(empty, name_room), theme::muted());
        bar_h(buf, x, y + 1, area.width.saturating_sub(2), 0.0, colour, theme::bg_val());
        return;
    };
    let name = pg.slots.get(held.index).map_or("", |s| s.name.as_str());
    let ending = held.playing && pg.ending(held.index, held.seconds_left, song);
    let ink = if ending && super::super::meters::blink_on() { theme::glow().clip } else { colour };
    let name_style = if held.playing || super::super::meters::blink_on() { Style::default().fg(ink) } else { theme::muted() };
    put_str(buf, x + 2, y, &phosphor_app::state::elide_right(name, name_room), name_style);
    let right = if !held.playing {
        format!(" next {}", pg.quantum.label())
    } else if held.stopping {
        " stops".to_string()
    } else {
        format!(" {} {:.0}bpm", clock_words(held.seconds_left), pg.bpm_of(held.index, song))
    };
    let right_w = right.chars().count() as u16;
    let bar_w = area.width.saturating_sub(2 + right_w);
    bar_h(buf, x, y + 1, bar_w, if held.playing { 1.0 - held.phase } else { 0.0 }, ink, theme::bg_val());
    put_str(buf, x + bar_w, y + 1, &right, theme::normal());
}

/// The crossfader, A at its left and B at its right, with the handle where
/// the screen's crossfader is; under it the automatic mix's button.
fn fader(buf: &mut Buffer, area: Rect, nav: &NavState, hits: &mut HitMap) {
    if area.width < 6 {
        return;
    }
    let pg = &nav.playground;
    let held = nav.playground_screen.focus == Focus::Mixer;
    let bg = if held { theme::selection_bg() } else { theme::bg_val() };
    let ends = |deck: Deck| Style::default().fg(theme::deck_color(deck)).bg(bg).add_modifier(Modifier::BOLD);
    let (x, y) = (area.x + 1, area.y);
    put_str(buf, x, y, "A", ends(Deck::A));
    let rail_w = area.width.saturating_sub(4);
    let sides = (theme::deck_color(Deck::A), theme::deck_color(Deck::B));
    rail(buf, x + 1, y, rail_w, pg.shown_crossfader(), sides, bg);
    hits.add(Rect::new(x + 1, y, rail_w, 1), Target::Playground(Spot::Crossfader));
    put_str(buf, x + 1 + rail_w, y, "B", ends(Deck::B));
    let (words, style) = match (pg.next_in(super::song(nav)), pg.mix_progress()) {
        (Some(seconds), _) => (format!("next in {}", clock_words(seconds)), theme::amber_bright()),
        (None, Some(done)) => (format!("mixing {:.0}%", done * 100.0), theme::amber_bright()),
        (None, None) => (format!("mix {} bars", pg.mix_bars), theme::key_hint()),
    };
    let w = (words.chars().count() as u16).min(area.width);
    let at = area.x + (area.width - w) / 2;
    put_str(buf, at, y + 1, &phosphor_app::state::elide_right(&words, usize::from(w)), style);
    hits.add(Rect::new(at, y + 1, w, 1), Target::Playground(Spot::Mix));
}
