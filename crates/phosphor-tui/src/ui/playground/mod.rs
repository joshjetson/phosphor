//! The playground's screen: a line saying how launches land and where the
//! cue goes, the circles on their canvas with their chains' wires between
//! them (see [`canvas`] and [`wires`]), and the mixer strip under them —
//! deck A, the crossfader, deck B.
//!
//! ```text
//!  launch bar · mix 8 bars · cue 3/4                        120 bpm
//!    ⢀⡴⠋⠉⠙⢦⡀   ⢀⡴⠋⠉⠙⢦⡀   ⢀⡴⠋⠉⠙⢦⡀
//!    ⡇ 0:07 ⢸●▸ ⡇  92  ⢸○  ⡇  +   ⢸
//!    ⠈⠳⣄⣀⣠⠞⠁   ⠈⠳⣄⣀⣠⠞⠁   ⠈⠳⣄⣀⣠⠞⠁
//!    break  ◖   pads   ◖   add
//!  A break        cue ■  A━━━●───B  B pads         cue ■
//!  ██████▋· 0:07  92bpm   mix 8 bars  ·········  next bar
//! ```
//!
//! Every place a click acts on is registered where it is drawn, as the
//! key it stands for — see [`super::hit::Spot`].

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;

use phosphor_app::playground::decks::{clock_words, Look};
use phosphor_app::playground::screen::{Focus, Holding};
use phosphor_app::playground::{PlaygroundState, SlotSource, Song};
use phosphor_core::mixer::playground::{PlayerId, Views};

use super::hit::{HitMap, Spot, Target};
use super::kit::{put_char, put_str};
use crate::state::NavState;
use crate::theme;

pub(crate) mod canvas;
mod circle;
mod fx;
mod mixer;
pub(crate) mod set;
pub(crate) mod wires;

use canvas::MIXER_ROWS;
pub(crate) use canvas::{shape, Shape};
use circle::{draw_ring, words_in, Ink, SIZES};

/// The song, as the playground reads it.
fn song(nav: &NavState) -> Song<'_> {
    Song { tracks: &nav.tracks, tempo: &nav.tempo }
}

pub(super) fn render_playground(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    if area.width == 0 || area.height < 4 {
        return;
    }
    let pg = &nav.playground;
    let views = pg.meter.views();
    // The fx panel's rows come off the circles' room, over the decks.
    let (body, panel) = fx::split(nav, area);
    let shape = shape(body, nav);
    let buf = frame.buffer_mut();
    header(buf, Rect { height: 1, ..area }, nav, hits);
    // The open panel may take every row the circles had.
    if body.height > 1 + MIXER_ROWS {
        grid(buf, &shape, nav, &views, hits);
        set::strip(buf, shape.grid, nav, hits);
    }
    let strip = Rect { y: area.bottom() - MIXER_ROWS, height: MIXER_ROWS, ..area };
    mixer::render(buf, strip, nav, &views, hits);
    fx::render(frame, panel, nav, &views, hits);
    if let Some((rows, at)) = nav.playground_screen.adding.as_ref() {
        add_list(frame.buffer_mut(), shape.grid, rows, *at, hits);
    }
}

/// The room the circles are laid out in, of the playground's `area`: what
/// the fx panel leaves them.
pub(crate) fn body(nav: &NavState, area: Rect) -> Rect {
    fx::split(nav, area).0
}

/// The line over the circles: the quantum, the mix's length, the cue's
/// route and the tempo the loops follow — each a click on its key.
fn header(buf: &mut Buffer, area: Rect, nav: &NavState, hits: &mut HitMap) {
    // The set's own news at the right — recording, a rehearsal — over the
    // tempo; a link being made or an edit held says what it is about in
    // place of the line's chips.
    let right = set::right_side(nav);
    let room = right.as_ref().map_or(0, |(text, ..)| text.chars().count() as u16);
    let left = Rect { width: area.width.saturating_sub(room), ..area };
    if !set::held_line(buf, left, nav) {
        chips(buf, left, nav, hits, right.is_none());
    }
    if let Some((text, style, spot)) = right {
        let x = area.right().saturating_sub(room);
        put_str(buf, x, area.y, &text, style);
        if let Some(spot) = spot {
            hits.add(Rect::new(x, area.y, room, 1).intersection(area), Target::Playground(spot));
        }
    }
}

/// The line's chips — the quantum, the mix's length, the cue's route —
/// and the tempo at the right when `tempo`.
fn chips(buf: &mut Buffer, area: Rect, nav: &NavState, hits: &mut HitMap, tempo: bool) {
    let pg = &nav.playground;
    let (dim, key) = (theme::muted(), theme::key_hint());
    let route = nav.audio_setup.cue.route();
    let cue = if route == phosphor_core::cue::CueRoute::Off { "off \u{b7} spc g".to_string() } else { route.label().to_string() };
    let chips = [
        ("launch ", pg.quantum.label().to_string(), Spot::Quantum),
        ("mix ", format!("{} bars", pg.mix_bars), Spot::MixLength),
        ("cue ", cue, Spot::CueRoute),
    ];
    let mut x = area.x + 1;
    for (n, (label, value, spot)) in chips.into_iter().enumerate() {
        if n > 0 {
            x = put_str(buf, x, area.y, " \u{b7} ", dim);
        }
        let start = x;
        x = put_str(buf, x, area.y, label, dim);
        x = put_str(buf, x, area.y, &value, key);
        hits.add(Rect::new(start, area.y, x - start, 1).intersection(area), Target::Playground(spot));
    }
    let bpm = format!("{:.0} bpm ", nav.tempo.base_bpm());
    let tx = area.right().saturating_sub(bpm.chars().count() as u16);
    if tempo && tx > x {
        put_str(buf, tx, area.y, &bpm, theme::normal());
    }
}

/// The circles on the canvas — their wires under them, the add circle
/// where the next one lands, the one being carried over the rest — and
/// what the scroll hides counted at the room's edges.
fn grid(buf: &mut Buffer, shape: &Shape, nav: &NavState, views: &Views, hits: &mut HitMap) {
    let screen = &nav.playground_screen;
    let pg = &nav.playground;
    let count = pg.slots.len();
    let (layout, anchor) = (shape.view.grid, screen.anchor);
    // The empty canvas under everything: the wheel scrolls it.
    hits.add(shape.grid, Target::Playground(Spot::Canvas));
    // One map of the links for the frame, as the chain marks need too.
    let targets = pg.link_targets();
    let chains = pg.chain_marks_of(&targets);
    let ctx = Ctx { nav, views, chains, up_next: set::up_next(nav, views) };
    let live = [set::on_air(nav, views), pg.rehearsing(), screen.held.as_ref().filter(|h| h.what == Holding::Link).map(|h| h.index)];
    wires::draw_links(buf, shape, nav, &wires::Links { targets: &targets, chains: &ctx.chains, live }, hits);
    let carried = screen.held.as_ref().filter(|h| h.what == Holding::Move).map(|h| h.index);
    // The circle a wire being drawn would go into, lit as the cursor is.
    let aimed = screen.wiring.and_then(|(from, at)| canvas::aimed_at(shape, nav, at).filter(|&i| i != from));
    let mut hidden = canvas::Hidden::default();
    for index in (0..=count).filter(|&i| Some(i) != carried).chain(carried) {
        let place = pg.place(index, layout, anchor);
        let Some(ring) = shape.ring(place) else {
            hidden.count(shape, place);
            continue;
        };
        if Some(index) == carried {
            canvas::landing(buf, shape, pg, index);
        }
        let mark = match (screen.cursor == index || aimed == Some(index), screen.focus) {
            (false, _) => Mark::None,
            (true, Focus::Grid) => Mark::Here,
            (true, Focus::Mixer) => Mark::Held,
        };
        canvas::clear(buf, Rect { height: ring.height + 1, ..ring });
        let at = (ring.x, ring.y);
        if index == count {
            add_circle(buf, at, shape.size, mark, hits);
        } else {
            circle(buf, (at, shape.size), index, &ctx, mark, hits);
        }
    }
    if let Some((from, to)) = screen.wiring {
        let ring = shape.cell(pg.place(from, layout, anchor));
        wires::draw_loose(buf, shape, ring, to, theme::glow().accent);
    }
    hidden.say(buf, shape.grid);
}

/// How the cursor marks a circle's name: on it with the circles' keys, or
/// held while the keys are on the mixer strip — still the circle `e`, `x`,
/// `d` and the rest act on, so it stays in sight.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    Here,
    Held,
}

/// The colours and the words of a circle, from what it is doing.
struct Face {
    ink: Ink,
    /// Three lines inside a ring with room for them: playing, the bars
    /// over the time left over the deck; at rest, the tempo over the bars
    /// over what it waits for.
    lines: [String; 3],
    /// The one line inside the smallest ring: the time left playing, the
    /// deck it waits for, the tempo at rest.
    small: String,
    /// The name's colour under the ring.
    name: ratatui::style::Color,
}

/// A song clip's circle finds its clip by walking its track's clips — a
/// few dozen at most, for the few dozen circles on the screen; a file's is
/// read off the circle.
fn face(pg: &PlaygroundState, index: usize, look: Look, views: &Views, song: Song) -> Face {
    let g = theme::glow();
    let unlit = g.knob_unlit;
    let slot = &pg.slots[index];
    let bpm = format!("{:.0}", pg.bpm_of(index, song));
    let bars = format!("{:.0} bars", pg.bars_of(index, song));
    let at_rest = |ink: Ink, state: String, name| {
        let small = if look.waiting.is_some() { state.clone() } else { bpm.clone() };
        Face { ink, lines: [format!("{bpm} bpm"), bars.clone(), state], small, name }
    };
    if pg.is_missing(index, song) {
        let red = theme::rec_active_val();
        let ink = Ink { lit: red, unlit: red, from: 0.0 };
        return Face { ink, lines: [String::new(), "missing".into(), String::new()], small: "?".into(), name: red };
    }
    if let Some((deck, phase)) = look.playing {
        let left = pg.seconds_left(index, phase, song);
        let ending = pg.ending(index, left, song);
        let lit = match (ending, super::meters::blink_on()) {
            (true, true) => g.clip,
            (true, false) => theme::rec_active_val(),
            _ => theme::deck_color(deck),
        };
        let time = clock_words(left);
        return Face { ink: Ink { lit, unlit, from: phase }, lines: [bars, time.clone(), deck.letter().into()], small: time, name: lit };
    }
    if let Some(deck) = look.waiting {
        let lit = if super::meters::blink_on() { theme::deck_color(deck) } else { unlit };
        return at_rest(Ink { lit, unlit, from: 0.0 }, format!("next {}", deck.letter()), theme::deck_color(deck));
    }
    if look.cued {
        let phase = views[PlayerId::Preview.index()].phase;
        let cue = theme::cue_color();
        return at_rest(Ink { lit: cue, unlit, from: phase }, "cue".into(), cue);
    }
    let loading = matches!(slot.source, SlotSource::File { pcm: None, .. });
    let state = if loading { "\u{2026}" } else if slot.once { "once" } else { "" };
    at_rest(Ink { lit: theme::quiet_val(), unlit, from: 0.0 }, state.into(), theme::normal_val())
}

/// What every circle of a frame is drawn against, worked out once for it.
struct Ctx<'a> {
    nav: &'a NavState,
    views: &'a Views,
    /// Each circle's chain and place in it.
    chains: Vec<Option<(usize, usize)>>,
    /// The circle deck A's leads into.
    up_next: Option<usize>,
}

/// Circle `index`, its ring's top left at `at`, at `size`.
fn circle(buf: &mut Buffer, (at, size): ((u16, u16), usize), index: usize, ctx: &Ctx, mark: Mark, hits: &mut HitMap) {
    let (nav, views) = (ctx.nav, ctx.views);
    let pg = &nav.playground;
    let song = song(nav);
    let look = pg.look(pg.slots[index].id, views);
    let mut face = face(pg, index, look, views, song);
    let idle = look.playing.is_none() && look.waiting.is_none() && !look.cued;
    if idle && ctx.up_next == Some(index) {
        face.lines[2] = "up next".into();
    }
    let (w, h) = SIZES[size];
    draw_ring(buf, at, size, &face.ink);
    let bold = Style::default().fg(face.ink.lit);
    if h <= 3 {
        words_in(buf, at, size, 1, &face.small, bold);
    } else {
        let mid = h / 2;
        if h >= 7 {
            words_in(buf, at, size, mid - 2, &pg.slots[index].name, Style::default().fg(face.name));
        }
        let [top, main, state] = &face.lines;
        words_in(buf, at, size, mid - 1, top, theme::muted());
        words_in(buf, at, size, mid, main, bold);
        words_in(buf, at, size, mid + 1, state, theme::muted());
    }
    let ring = Rect::new(at.0, at.1, w, h);
    hits.add(ring.intersection(buf.area), Target::Playground(Spot::Circle(index)));
    fx::circle_marks(buf, ring, index, nav);
    let chain = ctx.chains.get(index).copied().flatten();
    if let Some(place) = chain {
        set::chain_mark(buf, at, place, index, hits);
    }
    // The port its wire leaves by: a drag from it links, as `L`. The
    // port's cell and the one above and below take the press — a bigger
    // mark to hit than one cell, and the rest of the column left to the
    // wires that run there.
    let linked = pg.slots[index].link.is_some();
    let (port, port_style) = match chain.filter(|_| linked) {
        Some((c, _)) => ('\u{25CF}', Style::default().fg(theme::track_color(c - 1))),
        None => ('\u{25CB}', Style::default().fg(theme::quiet_val())),
    };
    put_char(buf, ring.right(), at.1 + h / 2, port, port_style);
    let port_rows = Rect::new(ring.right(), (at.1 + h / 2).saturating_sub(1).max(at.1), 1, 3.min(h));
    hits.add(port_rows.intersection(buf.area), Target::Playground(Spot::Port(index)));
    let label = Rect::new(at.0, at.1 + h, w, 1);
    name_row(buf, label, &pg.slots[index].name, face.name, mark);
    // The name picks the circle without launching it, as h/j/k/l do.
    hits.add(label.intersection(buf.area), Target::Playground(Spot::Name(index)));
    // The cue mark beside the name: the headphones, as `e`.
    let mark = (label.right(), label.y);
    let cue = if look.cued { theme::cue_color() } else { theme::quiet_val() };
    put_char(buf, mark.0, mark.1, '\u{25D6}', Style::default().fg(cue));
    hits.add(Rect::new(mark.0, mark.1, 1, 1).intersection(buf.area), Target::Playground(Spot::CircleCue(index)));
}

/// A circle's name under its ring, the cursor's lit.
fn name_row(buf: &mut Buffer, area: Rect, name: &str, fg: ratatui::style::Color, mark: Mark) {
    let style = match mark {
        Mark::Here => Style::default().fg(theme::bright_val()).bg(theme::selection_bg()).add_modifier(Modifier::BOLD),
        Mark::Held => Style::default().fg(fg).add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        Mark::None => Style::default().fg(fg),
    };
    let text = phosphor_app::state::elide_right(name, usize::from(area.width));
    let pad = format!("{text:^width$}", width = usize::from(area.width));
    put_str(buf, area.x, area.y, &pad, style);
}

/// The circle after the last: `a` adds one.
fn add_circle(buf: &mut Buffer, at: (u16, u16), size: usize, mark: Mark, hits: &mut HitMap) {
    let (w, h) = SIZES[size];
    let unlit = theme::glow().knob_unlit;
    draw_ring(buf, at, size, &Ink { lit: unlit, unlit, from: 0.0 });
    words_in(buf, at, size, h / 2, "+", theme::key_hint());
    let label = Rect::new(at.0, at.1 + h, w, 1);
    name_row(buf, label, "a adds", theme::quiet_val(), mark);
    hits.add(Rect::new(at.0, at.1, w, h + 1).intersection(buf.area), Target::Playground(Spot::Add));
}

/// The add list over the circles: a file, or one of the song's clips.
fn add_list(buf: &mut Buffer, over: Rect, rows: &[phosphor_app::playground::add::AddRow], at: usize, hits: &mut HitMap) {
    let width = over.width.min(44);
    let height = (rows.len() as u16 + 2).min(over.height);
    if height < 3 {
        return;
    }
    let area = Rect::new(over.x + (over.width - width) / 2, over.y, width, height);
    let bg = Style::default().bg(theme::overlay_bg());
    for y in area.y..area.bottom() {
        put_str(buf, area.x, y, &" ".repeat(usize::from(width)), bg);
    }
    hits.add(area, Target::Cover);
    put_str(buf, area.x + 1, area.y, "add a circle \u{b7} enter adds \u{b7} esc", theme::muted().bg(theme::overlay_bg()));
    let shown = usize::from(height - 2);
    let first = at.saturating_sub(shown.saturating_sub(1));
    for (n, row) in rows.iter().enumerate().skip(first).take(shown) {
        let y = area.y + 1 + (n - first) as u16;
        let style = if n == at {
            Style::default().fg(theme::bright_val()).bg(theme::selection_bg()).add_modifier(Modifier::BOLD)
        } else {
            theme::normal().bg(theme::overlay_bg())
        };
        let text = phosphor_app::state::elide_right(&row.words(), usize::from(width - 2));
        put_str(buf, area.x + 1, y, &format!("{text:<w$}", w = usize::from(width - 2)), style);
        hits.add(Rect::new(area.x, y, width, 1), Target::Playground(Spot::AddRow(n)));
    }
}

/// The hint bar's line about a place on the screen.
pub(super) fn tip(spot: Spot, nav: &NavState) -> Option<String> {
    let d = "\u{b7}";
    let pg = &nav.playground;
    let name = |i: usize| pg.slots.get(i).map_or_else(String::new, |s| phosphor_app::state::elide_right(&s.name, 20));
    Some(match spot {
        Spot::Circle(i) => format!("{} {d} click launches {d} key enter {d} drag its name moves it", name(i)),
        Spot::Name(i) => format!("{} {d} click picks it {d} drag moves it {d} key v", name(i)),
        Spot::Link(i) => format!("{}'s link {d} click edits it {d} key t", name(i)),
        Spot::Port(i) => format!("{} {d} drag to a circle links it {d} key L", name(i)),
        Spot::Canvas => format!("drag a name to move its circle {d} wheel scrolls {d} key v"),
        Spot::Strip => format!("the recording's start {d} click puts beat one {d} h/l"),
        Spot::Rec => format!("recording the set {d} click stops it {d} key b"),
        Spot::CircleCue(i) => format!("{} {d} click cues it {d} key e", name(i)),
        Spot::Add => format!("add {d} a file or a song clip {d} key a"),
        Spot::DeckCue(deck) => format!("deck {} cue {d} click toggles {d} key {}", deck.letter(), deck_key(deck)),
        Spot::DeckStop(deck) => format!("deck {} {d} click stops it {d} X stops both", deck.letter()),
        Spot::Crossfader => format!("crossfader {d} drag or click {d} keys h/l H/L"),
        Spot::Mix => format!("mix A to B over {} bars {d} key m", pg.mix_bars),
        Spot::Quantum => format!("launch on the next {} {d} click changes {d} key q", pg.quantum.label()),
        Spot::MixLength => format!("mix length {d} click changes {d} keys [ ]"),
        Spot::CueRoute => format!("where the cue goes {d} click sets it {d} key spc g"),
        Spot::AddRow(_) => format!("click picks {d} dbl-click adds {d} key enter"),
        Spot::Fx | Spot::FxSlot(_) => return fx::tip(spot, nav),
    })
}

/// The key that cues a deck.
pub(crate) fn deck_key(deck: phosphor_app::playground::decks::Deck) -> char {
    match deck {
        phosphor_app::playground::decks::Deck::A => '1',
        phosphor_app::playground::decks::Deck::B => '2',
    }
}
