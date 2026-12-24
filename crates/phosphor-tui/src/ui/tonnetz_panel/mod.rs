//! The Tonnetz's panel: the lattice, the chord on it, and where each key
//! goes from here.
//!
//! The lattice takes the most room (see [`lattice`]). Beside it are the
//! knobs, the chord in big letters with its numeral from the start chord,
//! the move just made, and the voicing on a small keyboard — the voices
//! that moved lit in the accent, the ones held still a shade darker, the
//! bass in the left hand's colour. Under the lattice, the key map: every
//! key of the octave, its move, and the chord it plays from here.
//!
//! Everything live comes from the engine through the track's handle — the
//! walk in one word, the keys in six — read once a frame, nothing locked.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use phosphor_core::chord_vocab::by_suffix;
use phosphor_core::midi_fx::tonnetz::lattice::Triad;
use phosphor_core::midi_fx::tonnetz::walk::{key_between, Move, Walk};
use phosphor_core::midi_fx::tonnetz::{
    MIN_RANGE, TONNETZ_BASS_PARAM, TONNETZ_HIGH_PARAM, TONNETZ_LOW_PARAM, TONNETZ_SEVENTHS_PARAM,
    TONNETZ_SPLIT_PARAM, TONNETZ_START_PARAM, TONNETZ_TRAIL_PARAM,
};
use phosphor_core::midi_fx::HandKeys;

use super::hit::{HitMap, Target};
use super::keyboard::{KeyPaint, Shape};
use super::midi_fx_panel::{knob_column, put};
use crate::state::{MidiFxInstance, MidiFxType, NavState, TrackState};
use crate::theme;

mod lattice;

/// How wide the side column is in the wide layout.
const SIDE_W: u16 = 34;

/// How wide the panel must be for the side column to stand beside the
/// lattice with room for both.
const WIDE_W: u16 = 90;

/// The rows the key map under the lattice takes.
const MAP_H: u16 = 3;

/// What the engine last said, and the knobs it is read against.
struct Live {
    walk: Walk,
    sounding: bool,
    keys: HandKeys,
    home: Triad,
    sevenths: bool,
    bass: bool,
    split: u8,
    trail: usize,
}

impl Live {
    fn read(track: &TrackState, slot: usize, instance: &MidiFxInstance) -> Self {
        let param = |i: usize| instance.params.get(i).copied().unwrap_or(0.0).round().max(0.0) as u8;
        let home = Triad::from_index(param(TONNETZ_START_PARAM).min(23));
        let (word, keys) = track.handle.as_ref().map_or((0, HandKeys::default()), |h| {
            (h.walk.load(std::sync::atomic::Ordering::Relaxed), h.hand_keys.load(slot))
        });
        // No engine — or a bypassed device — and the panel shows where the
        // walk would start.
        let told = Walk::from_bits(word).filter(|_| !instance.bypass);
        let keys = if told.is_some() { keys } else { HandKeys::default() };
        let (walk, sounding) = told.unwrap_or((Walk::at(home), false));
        Self {
            walk,
            sounding,
            keys,
            home,
            sevenths: param(TONNETZ_SEVENTHS_PARAM) > 0,
            bass: param(TONNETZ_BASS_PARAM) > 0,
            split: param(TONNETZ_SPLIT_PARAM),
            trail: usize::from(param(TONNETZ_TRAIL_PARAM)),
        }
    }

    fn trail(&self) -> &[Triad] {
        let t = self.walk.trail();
        &t[..t.len().min(self.trail)]
    }

    /// The chord's name as the vocabulary writes it: the triad, its
    /// seventh when the knob adds one, over the bass when there is one.
    fn name(&self) -> String {
        let bass = self.bass.then(|| (0..128u8).find(|&n| self.keys.chord & 1 << n != 0)).flatten();
        chord_name(self.walk.chord, self.sevenths, bass.map(|b| b % 12))
    }

    /// The move keys down now: the pitch classes above the split.
    fn moves_down(&self) -> u16 {
        let above = self.keys.pressed & !((1u128 << self.split.min(127)) - 1);
        (0..128u8).filter(|&n| above & 1 << n != 0).fold(0, |m, n| m | 1 << (n % 12))
    }
}

/// A triad's name, with its seventh, over a bass.
fn chord_name(triad: Triad, seventh: bool, bass: Option<u8>) -> String {
    let suffix = match (triad.minor, seventh) {
        (false, false) => "",
        (true, false) => "m",
        (false, true) => "maj7",
        (true, true) => "m7",
    };
    let quality = by_suffix(suffix).unwrap_or(0);
    phosphor_app::chords::Chord::spelled(triad.root, quality, bass).name()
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
    let hover = hits.hovered().and_then(|(_, t)| match t {
        Target::Triangle(i) => Some(Triad::from_index(i)),
        _ => None,
    });
    let name = live.name();
    let scene = lattice::Scene {
        chord: live.walk.chord,
        trail: live.trail(),
        partner: live.sevenths.then(|| live.walk.chord.seventh_partner()),
        home: live.home,
        hover,
        sounding: live.sounding,
        tc,
        name: &name,
    };
    if wide {
        let side = Rect { width: SIDE_W, ..body };
        let right = Rect { x: body.x + SIDE_W + 1, width: body.width - SIDE_W - 1, ..body };
        let map_h = if right.height >= 12 { MAP_H } else { 0 };
        let grid = Rect { height: right.height - map_h, ..right };
        lattice::draw(frame.buffer_mut(), grid, &scene, hits);
        if map_h > 0 {
            key_map(frame, Rect { y: grid.bottom(), height: map_h, ..right }, &live);
        }
        draw_side(frame, side, nav, instance, &live, tc, hits);
    } else {
        // Narrow: the knobs keep a column, since they are what is being
        // edited, and the lattice takes the rest; the move just made runs
        // along the bottom.
        let knobs_w = 22.min(body.width / 2);
        let status_h = u16::from(body.height >= 6);
        let grid = Rect { width: body.width - knobs_w - 1, height: body.height - status_h, ..body };
        lattice::draw(frame.buffer_mut(), grid, &scene, hits);
        let knobs = Rect { x: grid.right() + 1, width: knobs_w, height: grid.height, ..body };
        knob_column(frame, knobs, nav, instance, tc, hits);
        if status_h > 0 {
            put(frame, Rect { y: body.bottom() - 1, height: 1, ..body }, 0, status(&live));
        }
    }
}

/// The top line: the device and its state, and — narrow, where the chord
/// has no letters of its own — the chord.
fn title(instance: &MidiFxInstance, live: &Live, wide: bool, fed: Option<&str>) -> Line<'static> {
    let mut spans = vec![Span::styled(" tonnetz ", theme::amber_bright().add_modifier(Modifier::BOLD))];
    spans.push(Span::styled("walk ", theme::bright()));
    if instance.bypass {
        spans.push(Span::styled("\u{00b7} bypassed ", theme::dim()));
    }
    if let Some(before) = fed {
        spans.push(Span::styled(format!("\u{00b7} {before} before me \u{00b7} its notes walk me"), theme::amber()));
    } else if wide {
        spans.push(Span::styled("\u{00b7} midi \u{00b7} plays live and on playback", theme::dim()));
    } else {
        spans.push(Span::styled("\u{00b7} ", theme::dim()));
        spans.push(Span::styled(live.name(), Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD)));
        spans.push(Span::styled(format!("  {}", numeral_words(live)), theme::muted()));
    }
    Line::from(spans)
}

/// The chord's numeral from the start chord, or that it is home.
fn numeral_words(live: &Live) -> String {
    let start = chord_name(live.home, false, None);
    if live.walk.chord == live.home {
        format!("home \u{00b7} start {start}")
    } else {
        format!("{} of {start}", live.walk.chord.numeral(live.home))
    }
}

/// The move just made, in words: which key, from what to what, and how
/// many voices it moved.
fn status(live: &Live) -> Line<'static> {
    let accent = Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD);
    let Some(&before) = live.walk.trail().first() else {
        return Line::from(vec![
            Span::styled(" home ", accent),
            Span::styled("\u{00b7} keys above the split walk", theme::muted()),
        ]);
    };
    let from = chord_name(before, false, None);
    let to = chord_name(live.walk.chord, false, None);
    let mv = key_between(before, live.walk.chord).map_or("jump", |k| Move::of_key(k).words());
    let moved = live.keys.fitted.count_ones();
    let voices = match moved {
        0 => "all held".to_string(),
        n => format!("{n} moved"),
    };
    Line::from(vec![
        Span::styled(format!(" {mv} "), accent),
        Span::styled("\u{00b7} ", theme::dim()),
        Span::styled(format!("{from}\u{2192}{to}"), theme::bright()),
        Span::styled(format!(" \u{00b7} {voices}"), theme::muted()),
    ])
}

/// The walk so far in chord names, oldest first, ending at the chord now —
/// as much of its end as fits `width`.
fn path_words(live: &Live, width: usize) -> Line<'static> {
    let trail = live.trail();
    if trail.is_empty() {
        return Line::default();
    }
    let mut names: Vec<String> = trail.iter().rev().map(|&t| chord_name(t, false, None)).collect();
    names.push(chord_name(live.walk.chord, false, None));
    let mut text = names.join(" \u{203A} ");
    // Cut from the front, where the oldest steps are.
    while text.chars().count() + 3 > width && names.len() > 1 {
        names.remove(0);
        text = format!("\u{2026} {}", names.join(" \u{203A} "));
    }
    Line::from(Span::styled(format!("  {text}"), theme::muted()))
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
        let held = if live.sounding { "sounding" } else { "resting" };
        put(frame, Rect { x: area.x + 4 + led_w, y: area.y + y + 1, width: area.width.saturating_sub(4 + led_w), height: 1 }, 0,
            Line::from(Span::styled(held, theme::muted())));
        y += 2;
    }
    put(frame, area, y, Line::from(Span::styled(format!("  {}", numeral_words(live)), theme::muted())));
    put(frame, area, y + 1, status(live));
    put(frame, area, y + 2, path_words(live, usize::from(area.width)));
    y += 4;
    let low = instance.params.get(TONNETZ_LOW_PARAM).copied().unwrap_or(53.0) as u8;
    let high = instance.params.get(TONNETZ_HIGH_PARAM).copied().unwrap_or(77.0) as u8;
    if high < low.saturating_add(MIN_RANGE) {
        put(frame, area, y, Line::from(Span::styled("  range needs 1\u{00bd} octaves \u{00b7} raise high", theme::amber())));
        y += 1;
    }
    let keys_h = area.height.saturating_sub(y + 2).min(4);
    if keys_h >= 2 {
        voicing_keys(frame, Rect { y: area.y + y, height: keys_h, ..area }, live, (low, high), tc);
        y += keys_h + 1;
    }
    put(frame, area, y, Line::from(Span::styled("  g home \u{00b7} G start here \u{00b7} x stop", theme::dim())));
}

/// The voicing on a small keyboard over the range.
fn voicing_keys(frame: &mut Frame, area: Rect, live: &Live, (low, high): (u8, u8), tc: Color) {
    // The band's dark rest, not ivory: a lit key must stand out from the
    // white keys around it in every theme (see the contrast test).
    let shape = Shape::band(usize::from(area.height));
    let chord = live.keys.chord;
    let lowest = (0..128u8).find(|&n| chord & 1 << n != 0);
    let bass = if live.bass { lowest } else { None };
    let top = (0..128u8).rev().find(|&n| chord & 1 << n != 0).unwrap_or(high);
    let width = usize::from(area.width);
    let lo = shape.window_lo(21, 108, width, lowest.unwrap_or(low).min(low), top.max(high));
    let paint = |n: u8| {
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
    };
    for (dy, line) in shape.draw(lo, 108, width, paint).into_iter().enumerate() {
        put(frame, area, dy as u16, line);
    }
}

/// Under the lattice: each key of the octave, its move, and the chord it
/// plays from here — the keys down now lit.
///
/// Each key is a chip in the tint its triangle has on the lattice — warm
/// for the flips, cool for the slides — so the strip is the lattice's
/// legend; a key down is lit in the accent.
fn key_map(frame: &mut Frame, area: Rect, live: &Live) {
    let col_w = (usize::from(area.width).saturating_sub(1) / 12).clamp(4, 9);
    let down = live.moves_down();
    let mut rows: [Vec<Span>; 3] = [vec![Span::raw(" ")], vec![Span::raw(" ")], vec![Span::raw(" ")]];
    for key in 0..12u8 {
        let mv = Move::of_key(key);
        let to = mv.apply(live.walk.chord);
        let name = phosphor_midi::note::pitch_class_spelled(key, phosphor_app::chords::flat_by_default(key, None));
        let field = if down & 1 << key != 0 {
            theme::glow().accent
        } else {
            match mv {
                Move::Stay => theme::lattice_rest(true),
                Move::P | Move::L | Move::R => theme::lattice_reach(true),
                _ => theme::lattice_reach(false),
            }
        };
        let ink = Style::default().fg(theme::ink_on(field)).bg(field);
        let chip = |text: &str| format!(" {text:<w$}", w = col_w - 2);
        rows[0].push(Span::styled(chip(name), ink.add_modifier(Modifier::BOLD)));
        rows[1].push(Span::styled(chip(mv.tag()), ink));
        rows[2].push(Span::styled(chip(&chord_name(to, false, None)), ink));
        for row in &mut rows {
            row.push(Span::raw(" "));
        }
    }
    for (dy, row) in rows.into_iter().enumerate() {
        put(frame, area, dy as u16, Line::from(row));
    }
}

/// The hint bar's line about a triangle under the pointer: its chord, the
/// key that reaches it from here, and that a click plays it.
pub(crate) fn tip(nav: &NavState, index: u8) -> Option<String> {
    let d = "\u{00b7}";
    let slot = nav.clip_view.fx.midi_slot?;
    let track = nav.current_track()?;
    let live = Live::read(track, slot, track.midi_fx.get(slot)?);
    let to = Triad::from_index(index);
    let name = chord_name(to, false, None);
    Some(match key_between(live.walk.chord, to) {
        Some(0) => format!("{name} {d} here {d} click strikes it again {d} key C"),
        Some(k) => {
            let key = phosphor_midi::note::pitch_class_spelled(k, phosphor_app::chords::flat_by_default(k, None));
            format!("{name} {d} click plays it {d} key {key} ({})", Move::of_key(k).words())
        }
        None => format!("{name} {d} click jumps there {d} or hold it under the split"),
    })
}
