//! The Tonnetz's panel: the lattice, the chord on it, and where each key
//! goes from here.
//!
//! The lattice takes the most room (see [`lattice`]): around the chord for
//! the keyboard's modes, the grid itself for the pads. Beside it are the
//! knobs, the chord in big letters with its numeral from the start chord,
//! the move just made, and the voicing on a small keyboard — the voices
//! that moved lit in the accent, the ones held still a shade darker, the
//! bass in the left hand's colour. Under the lattice (see [`strips`]): in
//! the layers, a ribbon of the keyboard's layers with the one in play lit
//! and the keys the keyboard covers bracketed; then that layer's twelve
//! keys, each with its move and the chord it plays from here. On the pads
//! (see [`pads`]) a keyboard as wide as the panel runs under everything,
//! the notes sounding lit and named. On the grid (see [`grid`]) the
//! lattice is the keyboard's own patch, a row an octave, and under it the
//! octaves' ribbon and the twelve chords of the octave last played.
//!
//! Everything live comes from the engine through the track's handle — the
//! walk in one word, the keys in eight — read once a frame, nothing locked.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use phosphor_core::chord_vocab::{by_suffix, identify_mask};
use phosphor_core::midi_fx::tonnetz::colour::Colour;
use phosphor_core::midi_fx::tonnetz::lattice::Triad;
use phosphor_core::midi_fx::tonnetz::layers::{key_to, key_words, Layer};
use phosphor_core::midi_fx::tonnetz::pads::Grid;
use phosphor_core::midi_fx::tonnetz::walk::{key_between, Move, Walk};
use phosphor_core::midi_fx::tonnetz::{
    grid::{chord_of, octave, HOME_OCTAVE},
    Mode, Played, MIN_RANGE, TONNETZ_BASS_PARAM, TONNETZ_CHORD_PARAM, TONNETZ_FIRST_PARAM, TONNETZ_HIGH_PARAM,
    TONNETZ_KEYS_PARAM, TONNETZ_LOW_PARAM, TONNETZ_MODE_PARAM, TONNETZ_PADS_PARAM, TONNETZ_PARAMS,
    TONNETZ_REPEAT_PARAM, TONNETZ_SPLIT_PARAM, TONNETZ_START_PARAM, TONNETZ_TRAIL_PARAM,
};
use phosphor_core::midi_fx::HandKeys;

use super::hit::{HitMap, Target};
use super::keyboard::{KeyPaint, Shape};
use super::midi_fx_panel::{knob_column, put};
use crate::state::{MidiFxInstance, MidiFxType, NavState, TrackState};
use crate::theme;

mod grid;
mod lattice;
mod pads;
mod strips;

/// How wide the side column is in the wide layout.
const SIDE_W: u16 = 34;

/// How wide the panel must be for the side column to stand beside the
/// lattice with room for both.
const WIDE_W: u16 = 90;

/// What the engine last said, and the knobs it is read against.
struct Live {
    mode: Mode,
    walk: Walk,
    sounding: bool,
    keys: HandKeys,
    played: Played,
    home: Triad,
    /// The chord knob.
    knob: Colour,
    bass: bool,
    split: u8,
    trail: usize,
    grid: Grid,
    first: u8,
    /// The grid's keys knob on stack.
    stack: bool,
    /// The repeat knob on stay: a key struck again plays what it played.
    stay: bool,
    /// The range the chords are voiced in.
    low: u8,
    high: u8,
}

impl Live {
    fn read(track: &TrackState, slot: usize, instance: &MidiFxInstance) -> Self {
        let param = |i: usize| {
            instance.params.get(i).copied().unwrap_or(TONNETZ_PARAMS[i].default).round().max(0.0) as u8
        };
        let mode = crate::state::tonnetz_mode(&instance.params);
        let home = Triad::from_index(param(TONNETZ_START_PARAM).min(23));
        let (word, keys) = track.handle.as_ref().map_or((0, HandKeys::default()), |h| {
            (h.walk.load(std::sync::atomic::Ordering::Relaxed), h.hand_keys.load(slot))
        });
        // No engine — or a bypassed device — and the panel shows where the
        // walk would start.
        let told = Walk::from_bits(word).filter(|_| !instance.bypass);
        let keys = if told.is_some() { keys } else { HandKeys::default() };
        let mut played = Played::from_word(if told.is_some() { word } else { 0 });
        if told.is_none() {
            // Resting: the start's corner.
            played.corner = home.root;
        }
        let (walk, sounding) = told.unwrap_or((Walk::at(home), false));
        Self {
            mode,
            walk,
            sounding,
            keys,
            played,
            home,
            knob: Colour::from_knob(param(TONNETZ_CHORD_PARAM)),
            bass: param(TONNETZ_BASS_PARAM) > 0,
            split: param(TONNETZ_SPLIT_PARAM),
            trail: usize::from(param(TONNETZ_TRAIL_PARAM)),
            grid: Grid::from_index(param(TONNETZ_PADS_PARAM)),
            first: param(TONNETZ_FIRST_PARAM),
            stack: param(TONNETZ_KEYS_PARAM) > 0,
            stay: param(TONNETZ_REPEAT_PARAM) > 0,
            low: param(TONNETZ_LOW_PARAM),
            high: param(TONNETZ_HIGH_PARAM),
        }
    }

    /// The grid's keys sounding: every key down in stack; in one, those
    /// playing the chord in force — the newest, and any that play the same
    /// chord elsewhere.
    fn grid_lit(&self) -> u128 {
        let mut keys = self.keys.pressed;
        let mut lit = 0u128;
        while keys != 0 {
            let k = keys.trailing_zeros() as u8;
            keys &= keys - 1;
            if self.stack || chord_of(k, self.home) == self.walk.chord {
                lit |= 1 << k;
            }
        }
        lit
    }

    /// What a grid key sounding is playing, named: in one, the chord the
    /// engine says it struck; in a stack, the key's own chord — both in the
    /// chord knob's colour.
    fn grid_chord(&self, key: u8) -> String {
        let triad = if self.stack { chord_of(key, self.home) } else { self.walk.chord };
        self.named(triad, Colour::Plain)
    }

    /// The colour a chord landing with `landing` sounds in: a key's own,
    /// or the chord knob's under the voicing key's toggle.
    fn colour(&self, landing: Colour) -> Colour {
        landing.over(self.knob, self.played.flip)
    }

    /// `triad` named as it sounds landing with `landing`.
    fn named(&self, triad: Triad, landing: Colour) -> String {
        self.named_if(true, triad, landing, None)
    }

    /// `triad` over `bass`, named as it sounds landing with `landing` —
    /// or, not `coloured`, as the bare triad.
    fn named_if(&self, coloured: bool, triad: Triad, landing: Colour, bass: Option<u8>) -> String {
        let colour = if coloured { self.colour(landing) } else { Colour::Plain };
        chord_name(triad, colour, self.home, bass)
    }

    /// The triangle the chord's seventh comes from, lit beside it while
    /// the chord holds all three of its notes — a maj7, a m7, a ninth.
    fn partner(&self) -> Option<Triad> {
        let chord = self.walk.chord;
        let (tones, n) = self.colour(self.played.colour).tones(chord, self.home);
        let held = tones[..n].iter().fold(0u16, |m, &pc| m | 1 << pc);
        let partner = chord.seventh_partner();
        (held & partner.mask() == partner.mask()).then_some(partner)
    }

    /// The octave the grid keeps in view: the highest key sounding, or
    /// held, or the row the engine says was played last.
    fn grid_focus(&self) -> i32 {
        let top = |set: u128| (set != 0).then(|| octave(127 - set.leading_zeros() as u8));
        top(self.grid_lit())
            .or_else(|| top(self.keys.pressed))
            .unwrap_or(HOME_OCTAVE + i32::from(self.played.octaves))
    }

    fn trail(&self) -> &[Triad] {
        let t = self.walk.trail();
        &t[..t.len().min(self.trail)]
    }

    /// The layer in play: the one the last key was on, in the layers; the
    /// single moves, the only ones, in the simple layout.
    fn layer(&self) -> Option<Layer> {
        match self.mode {
            Mode::Simple => Some(Layer::Single),
            Mode::Layers => Some(self.played.layer),
            Mode::Pads | Mode::Grid => None,
        }
    }

    /// The pitch classes sounding.
    fn sounding_pcs(&self) -> u16 {
        if !self.sounding && self.mode == Mode::Pads {
            return 0;
        }
        pcs_of(self.keys.chord)
    }

    /// The chord's name as the vocabulary writes it: the triad in its
    /// colour, over the bass when there is one. On the pads, whatever the
    /// pads sound, named if it is a chord and spelt out if not.
    fn name(&self) -> String {
        let lowest = (0..128u8).find(|&n| self.keys.chord & 1 << n != 0);
        if self.mode == Mode::Pads && self.sounding {
            let pcs = self.sounding_pcs();
            let bass = lowest.map_or(0, |b| b % 12);
            // Named over its bass only when the bass knob puts one there:
            // the voicing's inversions are the voice leading's business.
            return match identify_mask(pcs, bass) {
                Some((root, quality)) => {
                    let over = (self.bass && bass != root).then_some(bass);
                    phosphor_app::chords::Chord::spelled(root, quality, over).symbol()
                }
                None => (0..12u8).filter(|pc| pcs & 1 << pc != 0).map(lattice_name).collect::<Vec<_>>().join(" "),
            };
        }
        let bass = if self.bass || self.bass_key_down() { lowest } else { None };
        chord_name(self.walk.chord, self.colour(self.played.colour), self.home, bass.map(|b| b % 12))
    }

    /// Whether a key of the layers' bass octaves is down.
    fn bass_key_down(&self) -> bool {
        let (_, top) = Layer::Bass.span();
        self.mode == Mode::Layers && self.keys.pressed & ((1u128 << (top + 1)) - 1) != 0
    }
}

/// A note's name, flat or sharp the way its key signature writes it.
fn lattice_name(pc: u8) -> &'static str {
    phosphor_midi::note::pitch_class_spelled(pc, phosphor_app::chords::flat_by_default(pc, None))
}

/// The pitch classes of a set of keys.
fn pcs_of(keys: u128) -> u16 {
    (0..128u8).filter(|&n| keys & 1 << n != 0).fold(0, |m, n| m | 1 << (n % 12))
}

/// A triad's name in a colour — "in key" in `home`'s key — over a bass,
/// in lead-sheet marks.
pub(super) fn chord_name(triad: Triad, colour: Colour, home: Triad, bass: Option<u8>) -> String {
    let quality = by_suffix(colour.suffix(triad, home)).unwrap_or(0);
    let bass = bass.filter(|&b| b != triad.root);
    phosphor_app::chords::Chord::spelled(triad.root, quality, bass).symbol()
}

/// The start chord's name: the triad the start knob names.
fn start_name(live: &Live) -> String {
    chord_name(live.home, Colour::Plain, live.home, None)
}

pub(super) fn render(
    frame: &mut Frame,
    area: Rect,
    nav: &NavState,
    track: &TrackState,
    slot: usize,
    hits: &mut HitMap,
) {
    let Some(instance) = track.midi_fx.get(slot) else { return };
    if area.width == 0 || area.height == 0 {
        return;
    }
    let live = Live::read(track, slot, instance);
    let tc = theme::track_color(track.color_index);
    let wide = area.width >= WIDE_W && area.height >= 14;
    // A device in front that makes chords turns each of its notes into a
    // move: allowed — a chord device's keys can walk — but said, so the
    // walk running off is never a mystery.
    let fed = track.midi_fx[..slot]
        .iter()
        .find(|s| !s.bypass && matches!(s.fx_type, MidiFxType::Chord | MidiFxType::Chordulator))
        .map(|s| s.fx_type.label());
    put(frame, area, 0, title(instance, &live, wide, fed));
    let body = Rect { y: area.y + 1, height: area.height - 1, ..area };
    let hovered = hits.hovered().map(|(_, t)| t);
    let hover = hovered.and_then(|t| match t {
        Target::Triangle(i) => Some(Triad::from_index(i)),
        Target::PadTriangle(notes) => pads::pad_triad(&live, notes),
        _ => None,
    });
    let name = live.name();
    let marks = strips::marks(&live);
    let steps = match live.layer() {
        Some(Layer::TwoStep | Layer::Named) => 7.0,
        _ => 4.5,
    };
    let scene = lattice::Scene {
        chord: live.walk.chord,
        trail: live.trail(),
        partner: live.partner(),
        home: live.home,
        base: live.colour(Colour::Plain),
        hover,
        sounding: live.sounding,
        tc,
        name: &name,
        marks: &marks,
        steps,
    };
    let pads = (live.mode == Mode::Pads).then(|| pads::PadScene::of(&live));
    let keys = grid::GridScene {
        start: live.home,
        chord: live.walk.chord,
        sounding: live.sounding,
        pressed: live.keys.pressed,
        lit: live.grid_lit(),
        base: live.colour(Colour::Plain),
        hover: hovered.and_then(|t| if let Target::GridKey(k) = t { Some(k) } else { None }),
        focus: live.grid_focus(),
        tc,
    };
    let draw = |frame: &mut Frame, grid: Rect, hits: &mut HitMap| match (&pads, live.mode) {
        (Some(p), _) => pads::draw_grid(frame.buffer_mut(), grid, &scene, p, hits),
        (None, Mode::Grid) => grid::draw(frame.buffer_mut(), grid, &keys, hits),
        (None, _) => lattice::draw(frame.buffer_mut(), grid, &scene, hits),
    };
    // On the pads, the notes sounding on a keyboard the panel's width
    // under everything, so a chord found on the pads can be learnt.
    let pad_keys = pads.as_ref().map_or(0, |p| pads::keys_height(body.height, p.rows));
    let keys_area = Rect { y: body.bottom() - pad_keys, height: pad_keys, ..body };
    let body = Rect { height: body.height - pad_keys, ..body };
    if pad_keys > 0 {
        pads::draw_keys(frame, keys_area, &live, tc);
    }
    if wide {
        let side = Rect { width: SIDE_W, ..body };
        let right = Rect { x: body.x + SIDE_W + 1, width: body.width - SIDE_W - 1, ..body };
        let under = if pad_keys > 0 { 0 } else { strips::height(&live, right.height) };
        let grid = Rect { height: right.height - under, ..right };
        draw(frame, grid, hits);
        strips::draw(frame, Rect { y: grid.bottom(), height: under, ..right }, &live, tc, hits);
        draw_side(frame, side, nav, instance, &live, tc, hits);
    } else {
        // Narrow: the knobs keep a column, since they are what is being
        // edited, and the lattice takes the rest; the layer ribbon, where
        // there are layers, and the move just made run along the bottom.
        let knobs_w = 22.min(body.width / 2);
        let status_h = u16::from(body.height >= 6 && pad_keys == 0);
        let ribbon_h = u16::from(body.height >= 10 && matches!(live.mode, Mode::Layers | Mode::Grid));
        let grid = Rect { width: body.width - knobs_w - 1, height: body.height - status_h - ribbon_h, ..body };
        draw(frame, grid, hits);
        let knobs = Rect { x: grid.right() + 1, width: knobs_w, height: grid.height, ..body };
        knob_column(frame, knobs, nav, instance, tc, hits);
        if ribbon_h > 0 {
            strips::ribbon(frame, Rect { y: grid.bottom(), height: 1, ..body }, &live);
        }
        if status_h > 0 {
            // The pads, with no room for their keyboard, name the notes.
            let line = if live.mode == Mode::Pads { pads::notes_line(&live, "", "three pads that touch") } else { status(&live) };
            put(frame, Rect { y: body.bottom() - 1, height: 1, ..body }, 0, line);
        }
    }
}

/// The top line: the device and its mode, what a key struck again does,
/// and what the mode's keys do — narrow, where the chord has no letters
/// of its own, the chord first and the repeat after it.
fn title(instance: &MidiFxInstance, live: &Live, wide: bool, fed: Option<&str>) -> Line<'static> {
    let mut spans = vec![Span::styled(" tonnetz ", theme::amber_bright().add_modifier(Modifier::BOLD))];
    let mode = instance.fx_type.value_text(TONNETZ_MODE_PARAM, live.mode as u8 as f32);
    spans.push(Span::styled(format!("{mode} "), theme::bright()));
    if instance.bypass {
        spans.push(Span::styled("\u{00b7} bypassed ", theme::dim()));
    }
    // The repeat knob sits low in a long column: said here as well — but
    // not on the grid, whose keys never move.
    let repeat = (live.mode != Mode::Grid)
        .then(|| Span::styled(format!("\u{00b7} repeat {} ", if live.stay { "stay" } else { "walk" }), theme::muted()));
    if let Some(before) = fed {
        spans.extend(repeat);
        spans.push(Span::styled(format!("\u{00b7} {before} before me \u{00b7} its notes walk me"), theme::amber()));
    } else if wide {
        spans.extend(repeat);
        spans.push(Span::styled(format!("\u{00b7} {}", mode_words(live.mode)), theme::dim()));
    } else {
        spans.push(Span::styled("\u{00b7} ", theme::dim()));
        spans.push(Span::styled(live.name(), Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD)));
        spans.push(Span::styled(format!("  {} ", numeral_words(live)), theme::muted()));
        spans.extend(repeat);
    }
    Line::from(spans)
}

/// What the keys do in a mode, for the title: which keys name a chord
/// wherever you are and which move from where you are.
fn mode_words(mode: Mode) -> &'static str {
    match mode {
        Mode::Simple => "low keys name a chord, high keys move from it",
        Mode::Layers => "C2 names a chord, C3\u{2013}C6 move from it",
        Mode::Pads => "touch pads on the lattice to build chords",
        Mode::Grid => "every key plays one fixed chord",
    }
}

/// The chord's numeral from the start chord, or that it is home.
fn numeral_words(live: &Live) -> String {
    let start = start_name(live);
    if live.walk.chord == live.home {
        format!("home \u{00b7} start {start}")
    } else {
        format!("{} of {start}", live.walk.chord.numeral(live.home))
    }
}

/// The move just made, in words: which key, from what to what, and how
/// many voices it moved — or, before any, what the keys do.
fn status(live: &Live) -> Line<'static> {
    let accent = Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD);
    if live.mode == Mode::Grid {
        return grid_status(live, accent);
    }
    let Some(&before) = live.walk.trail().first() else {
        // The line above, or the title, already says the walk is home.
        let hint = match live.mode {
            Mode::Simple => " keys above the split walk",
            Mode::Layers => " C2 picks, C3 up walks",
            Mode::Pads => " hold three pads that touch",
            Mode::Grid => " each key a chord",
        };
        return Line::from(Span::styled(hint, theme::muted()));
    };
    let from = live.named(before, Colour::Plain);
    let to = live.named(live.walk.chord, live.played.colour);
    let words = match live.layer() {
        Some(layer) if live.mode == Mode::Layers => {
            key_to(layer, before, live.walk.chord, live.home).map(|k| key_words(layer, k, before).1)
        }
        Some(_) => key_between(before, live.walk.chord).map(|k| Move::of_key(k).words()),
        None => None,
    };
    let moved = live.keys.fitted.count_ones();
    let voices = match moved {
        0 => "all held".to_string(),
        n => format!("{n} moved"),
    };
    Line::from(vec![
        Span::styled(format!(" {} ", words.unwrap_or("jump")), accent),
        Span::styled("\u{00b7} ", theme::dim()),
        Span::styled(format!("{from}\u{2192}{to}"), theme::bright()),
        Span::styled(format!(" \u{00b7} {voices}"), theme::muted()),
    ])
}

/// The grid's line: each key sounding and its chord — with the keys held
/// behind it, in one — or, at rest, where the start chord is.
fn grid_status(live: &Live, accent: Style) -> Line<'static> {
    let lit = live.grid_lit();
    let start = start_name(live);
    if lit == 0 {
        let (head, rest) = if live.sounding {
            (format!(" {} ", live.name()), "\u{00b7} latched \u{00b7} x stops it".to_string())
        } else {
            (" grid ".to_string(), format!("\u{00b7} F4 plays {start}, the start"))
        };
        return Line::from(vec![Span::styled(head, accent), Span::styled(rest, theme::muted())]);
    }
    let names: Vec<String> = (0..128u8)
        .filter(|&k| lit & 1 << k != 0)
        // "key C7: Gm" — a bare "C7 Gm" reads as two chords.
        .map(|k| format!("key {}: {}", phosphor_app::format::note_name(k), live.grid_chord(k)))
        .collect();
    let behind = (live.keys.pressed & !lit).count_ones();
    let rest = match behind {
        0 => String::new(),
        n => format!(" \u{00b7} {n} held behind"),
    };
    Line::from(vec![Span::styled(format!(" {} ", names.join(" + ")), accent), Span::styled(rest, theme::muted())])
}

/// The walk so far in chord names, oldest first, ending at the chord now —
/// as much of its end as fits `width`.
fn path_words(live: &Live, width: usize) -> Line<'static> {
    let trail = live.trail();
    if trail.is_empty() {
        return Line::default();
    }
    let mut names: Vec<String> = trail.iter().rev().map(|&t| live.named(t, Colour::Plain)).collect();
    names.push(live.named(live.walk.chord, live.played.colour));
    let mut text = names.join(" \u{203A} ");
    // Cut from the front, where the oldest steps are.
    while text.chars().count() + 3 > width && names.len() > 1 {
        names.remove(0);
        text = format!("\u{2026} {}", names.join(" \u{203A} "));
    }
    Line::from(Span::styled(format!("  {text}"), theme::muted()))
}

/// The panel's own keys, for the side column's last line.
fn keys_words(live: &Live) -> &'static str {
    match live.mode {
        Mode::Pads => " g home \u{00b7} G set \u{00b7} x stop \u{00b7} r learn",
        Mode::Grid => "  g home \u{00b7} G centre here \u{00b7} x stop",
        _ => "  g home \u{00b7} G start here \u{00b7} x stop",
    }
}

/// The wide layout's side column: the knobs, the chord big, its numeral,
/// the move, the voicing, the panel's keys.
fn draw_side(frame: &mut Frame, area: Rect, nav: &NavState, instance: &MidiFxInstance, live: &Live, tc: Color, hits: &mut HitMap) {
    let count = instance.fx_type.params().len() as u16;
    let knobs_h = count.min(area.height.saturating_sub(8)).max(3.min(area.height));
    let used = knob_column(frame, Rect { height: knobs_h, ..area }, nav, instance, tc, hits);
    let mut y = used + 1;
    let accent = theme::glow().accent;
    let name = live.name();
    if y + 2 <= area.height {
        let ink = if live.sounding { accent } else { theme::dim_color(accent, 60) };
        super::kit::led::led(frame.buffer_mut(), area.x + 2, area.y + y, &name, ink);
        let led_w = super::kit::led::led_width(&name);
        // The grid's word for the row played last is not an octave shift.
        let shift = if live.mode == Mode::Grid { 0 } else { live.played.octaves };
        let held = match (live.sounding, shift) {
            (false, _) => "resting".to_string(),
            (true, 0) => "sounding".to_string(),
            (true, o) => format!("sounding {o:+} oct"),
        };
        put(frame, Rect { x: area.x + 4 + led_w, y: area.y + y + 1, width: area.width.saturating_sub(4 + led_w), height: 1 }, 0,
            Line::from(Span::styled(held, theme::muted())));
        y += 2;
    }
    put(frame, area, y, Line::from(Span::styled(format!("  {}", numeral_words(live)), theme::muted())));
    put(frame, area, y + 1, status(live));
    put(frame, area, y + 2, path_words(live, usize::from(area.width)));
    y += 4;
    let (mut low, mut high) = (live.low, live.high);
    let chord = live.keys.chord;
    if live.mode == Mode::Grid {
        // The keys set the grid's register, not the range: the keyboard
        // shows the chord where it is, or the middle at rest.
        let top = 127 - chord.leading_zeros().min(127) as u8;
        (low, high) = if chord == 0 { (60, 79) } else { (chord.trailing_zeros() as u8, top) };
    } else if high < low.saturating_add(MIN_RANGE) {
        put(frame, area, y, Line::from(Span::styled("  range needs 1\u{00bd} octaves \u{00b7} raise high", theme::amber())));
        y += 1;
    }
    // The pads show the notes on the wide keyboard under the panel.
    let keys_h = if live.mode == Mode::Pads { 0 } else { area.height.saturating_sub(y + 2).min(4) };
    if keys_h >= 2 {
        voicing_keys(frame, Rect { y: area.y + y, height: keys_h, ..area }, live, (low, high), tc);
        y += keys_h + 1;
    }
    put(frame, area, y, Line::from(Span::styled(keys_words(live), theme::dim())));
}

/// The voicing on a small keyboard over the range.
fn voicing_keys(frame: &mut Frame, area: Rect, live: &Live, (low, high): (u8, u8), tc: Color) {
    // The band's dark rest, not ivory: a lit key must stand out from the
    // white keys around it in every theme (see the contrast test).
    let shape = Shape::band(usize::from(area.height));
    let chord = live.keys.chord;
    let lowest = (0..128u8).find(|&n| chord & 1 << n != 0);
    let top = (0..128u8).rev().find(|&n| chord & 1 << n != 0).unwrap_or(high);
    let width = usize::from(area.width);
    // An 88's keys, stretched for a grid chord struck above C8 or under A0
    // so every note sounding has a key to light.
    let (floor, ceiling) = (lowest.map_or(21, |n| n.min(21)), top.max(108));
    let lo = shape.window_lo(floor, ceiling, width, lowest.unwrap_or(low).min(low), top.max(high));
    for (dy, line) in shape.draw(lo, ceiling, width, voice_paint(live, tc)).into_iter().enumerate() {
        put(frame, area, dy as u16, line);
    }
}

/// How a key of a keyboard showing the voicing is painted: the bass, when
/// the bass knob puts one under the chord, in the left hand's colour; the
/// notes that moved in the accent; the ones held still in the track's
/// colour.
fn voice_paint(live: &Live, tc: Color) -> impl Fn(u8) -> KeyPaint + '_ {
    let chord = live.keys.chord;
    let lowest = (0..128u8).find(|&n| chord & 1 << n != 0);
    let bass = if live.bass { lowest } else { None };
    move |n: u8| {
        let bit = 1u128 << n;
        if Some(n) == bass {
            KeyPaint::lit(theme::glow().left_hand)
        } else if chord & bit != 0 && live.keys.fitted & bit != 0 {
            KeyPaint::lit(theme::glow().accent)
        } else if chord & bit != 0 {
            KeyPaint::lit(tc)
        } else {
            KeyPaint::plain(n)
        }
    }
}

/// The open Tonnetz's live state, for the hint bar.
fn open_live(nav: &NavState) -> Option<Live> {
    let slot = nav.clip_view.fx.midi_slot?;
    let track = nav.current_track()?;
    Some(Live::read(track, slot, track.midi_fx.get(slot)?))
}

/// The hint bar's line about a triangle under the pointer: its chord, the
/// key that reaches it from here, and that a click plays it.
pub(crate) fn tip(nav: &NavState, index: u8) -> Option<String> {
    let d = "\u{00b7}";
    let live = open_live(nav)?;
    let to = Triad::from_index(index);
    let layer = live.layer().unwrap_or(Layer::Single);
    // Not the key that strikes the chord again on stay: it goes nowhere.
    let again = strips::layer_pcs(&live, live.keys.again, layer);
    let reach = (0..12u8)
        .filter(|k| again & 1 << k == 0)
        .find(|&k| layer.key_at(k).lands(live.walk.chord, live.home).is_some_and(|(t, _)| t == to))
        .map(|k| (k, key_words(layer, k, live.walk.chord).1));
    // Named as the key that reaches it would play it, in its own colour.
    let landing = reach
        .and_then(|(k, _)| layer.key_at(k).lands(live.walk.chord, live.home))
        .map_or(Colour::Plain, |(_, colour)| colour);
    let name = live.named(to, landing);
    Some(match reach {
        Some((0, _)) if to == live.walk.chord => format!("{name} {d} here {d} click strikes it again {d} key C"),
        Some((k, words)) => format!("{name} {d} click plays it {d} key {} ({words})", lattice_name(k)),
        None if live.mode == Mode::Simple => format!("{name} {d} click jumps there {d} or hold it under the split"),
        None => format!("{name} {d} click jumps there {d} or play it in C2"),
    })
}

/// The hint bar's line about a triangle of the grid: its chord, what it is
/// in the start chord's key, and the key that plays it.
pub(crate) fn grid_tip(nav: &NavState, key: u8) -> Option<String> {
    let live = open_live(nav)?;
    let d = "\u{00b7}";
    let triad = chord_of(key, live.home);
    let start = start_name(&live);
    let name = live.named(triad, Colour::Plain);
    let at = phosphor_app::format::note_name(key);
    Some(format!("{name} {d} {} of {start} {d} key {at} {d} click plays it", triad.numeral(live.home)))
}

/// The hint bar's line about a triangle of the pad grid: its chord, and
/// that a click plays its three pads.
pub(crate) fn pad_tip(nav: &NavState, notes: [u8; 3]) -> Option<String> {
    let live = open_live(nav)?;
    let triad = pads::pad_triad(&live, notes)?;
    let d = "\u{00b7}";
    Some(format!("{} {d} click plays its three pads", live.named(triad, Colour::Plain)))
}
