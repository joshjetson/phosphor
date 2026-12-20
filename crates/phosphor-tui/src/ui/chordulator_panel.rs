//! The chordulator's panel: the chord the left hand is holding, drawn on a
//! keyboard.
//!
//! The left hand's keys light in the track's colour, the chord tones it did
//! not play a shade darker, the notes the right hand was fitted onto in the
//! accent, and a dot under every key actually down — filled when the key
//! sounds as pressed, hollow when the fit moved it. The split is marked over
//! the keys, a box beside them says how the right hand is being fitted, and
//! under them the song's chord track runs through the section the playhead
//! is in, the chord it is under lit.
//!
//! Everything live comes from the engine through the track's handle — the
//! chord in one word, the keys in six (see
//! [`phosphor_core::midi_fx::HandKeysCell`]) — read once a frame, nothing
//! locked.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use phosphor_core::midi_fx::{HandKeys, Heard, CHORDULATOR_FIT_PARAM, CHORDULATOR_SPLIT_PARAM};
use phosphor_midi::note::{note_name, pitch_class_spelled};

use super::hit::{Control, HitMap, KeyRoom, Target};
use super::keyboard::{self, KeyPaint, Marks, Shape};
use crate::state::{MidiFxInstance, MidiFxType, NavState, TrackState};
use crate::theme;

/// The lowest and highest keys the keyboard can scroll over: a full piano.
const LOWEST: u8 = 21;
const HIGHEST: u8 = 108;

/// The knob column's width in the wide layout.
const KNOBS_W: u16 = 36;

/// How wide the panel must be for the knobs to stand beside the keyboard
/// rather than under it.
const WIDE_W: u16 = 88;

/// How many rows the grand keyboard takes at most, and the fewest that
/// still read as one.
const KEYS_MAX: u16 = 8;
const KEYS_MIN: u16 = 3;

/// What the engine last said the hands are doing.
struct Live {
    /// The chord, and whether the left hand has let go of it.
    chord: Option<(Heard, bool)>,
    keys: HandKeys,
    /// The chord tones the left hand did not play, placed in the octave
    /// above its lowest key.
    extended: u128,
    split: u8,
    /// Whether the chord's notes are spelled with flats — the signature of
    /// the key its scale implies, so Fm7 reads A♭, not G♯.
    flats: bool,
}

impl Live {
    fn read(track: &TrackState, split: u8) -> Self {
        let (bits, keys) = track.handle.as_ref().map_or((0, HandKeys::default()), |h| {
            (h.left_hand.load(std::sync::atomic::Ordering::Relaxed), h.hand_keys.load())
        });
        let chord = Heard::from_bits(bits);
        let extended = chord.map_or(0, |(heard, _)| extensions(heard.tones, keys.chord));
        let flats = chord.is_some_and(|(h, _)| phosphor_app::chords::scale_uses_flats(h.scale, h.root, h.quality));
        Self { chord, keys, extended, split, flats }
    }

    /// A pitch class's name in the chord's spelling.
    fn pitch(&self, pitch_class: u8) -> &'static str {
        pitch_class_spelled(pitch_class, self.flats)
    }

    /// A key's name with its octave, in the chord's spelling.
    fn key(&self, note: u8) -> String {
        format!("{}{}", self.pitch(note % 12), phosphor_midi::note::octave_of(note))
    }

    /// The right hand's keys down: the ones at or above the split.
    fn right_pressed(&self) -> u128 {
        self.keys.pressed & !below(self.split)
    }
}

/// Every key below `split`, as a set.
fn below(split: u8) -> u128 {
    if split >= 128 { u128::MAX } else { (1u128 << split) - 1 }
}

/// The keys of a set, lowest first. A scan of all 128 keys, a few times a
/// frame: a fixed cost, and off the audio thread.
fn notes(set: u128) -> impl Iterator<Item = u8> {
    (0..128u8).filter(move |n| set & 1 << n != 0)
}

/// The chord tones `voicing` leaves out, each placed at its first key above
/// the voicing's lowest: where a hand would add it.
fn extensions(tones: u16, voicing: u128) -> u128 {
    let Some(bass) = notes(voicing).next() else { return 0 };
    let held = notes(voicing).fold(0u16, |m, n| m | 1 << (n % 12));
    (bass..bass.saturating_add(12).min(127))
        .filter(|n| tones & !held & 1 << (n % 12) != 0)
        .fold(0, |set, n| set | 1 << n)
}

/// The colours the keys are painted in, by what they mean.
struct Inks {
    chord: Color,
    extended: Color,
    fitted: Color,
    moved: Color,
}

impl Inks {
    fn new(tc: Color) -> Self {
        let bg = theme::bg_val();
        let accent = theme::glow().accent;
        Self {
            chord: tc,
            extended: theme::blend(bg, tc, 55),
            fitted: accent,
            moved: theme::key_moved(),
        }
    }

    fn paint(&self, live: &Live, note: u8) -> KeyPaint {
        let bit = 1u128 << note;
        if live.keys.fitted & bit != 0 {
            KeyPaint::lit(self.fitted)
        } else if live.keys.chord & bit != 0 {
            KeyPaint::lit(self.chord)
        } else if live.extended & bit != 0 {
            KeyPaint::lit(self.extended)
        } else if live.right_pressed() & bit != 0 {
            KeyPaint::lit(self.moved)
        } else {
            KeyPaint::plain(note)
        }
    }
}

pub(super) fn render(
    frame: &mut Frame,
    area: Rect,
    nav: &NavState,
    track: &TrackState,
    instance: &MidiFxInstance,
    hits: &mut HitMap,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let split = instance
        .params
        .get(CHORDULATOR_SPLIT_PARAM)
        .map_or(60, |v| v.round().clamp(0.0, 127.0) as u8);
    let live = Live::read(track, split);
    let tc = theme::track_color(track.color_index);
    let inks = Inks::new(tc);
    let knobs = MidiFxType::Chordulator.params().len() as u16;
    let body = Rect { y: area.y + 1, height: area.height - 1, ..area };
    // One answer for the whole panel: the wide layout names the chord on a
    // line of its own, the narrow one in the title.
    let wide = area.width >= WIDE_W && body.height >= knobs + 2;

    put(frame, area, 0, title(instance, &live, wide));
    if wide {
        let left = Rect { width: KNOBS_W, ..body };
        let right = Rect { x: body.x + KNOBS_W + 2, width: body.width - KNOBS_W - 2, ..body };
        let used = draw_knobs(frame, left, nav, instance, tc, hits);
        draw_fit(frame, Rect { y: left.y + used + 1, height: left.height.saturating_sub(used + 1), ..left }, instance, &live);
        draw_hands(frame, right, nav, &live, &inks, tc, hits);
    } else {
        // Narrow: the knobs keep their rows, since they are what is being
        // edited; the keyboard takes what is left above them.
        let keys_h = body.height.saturating_sub(knobs);
        let keys = Rect { height: keys_h, ..body };
        draw_small_keyboard(frame, keys, &live, &inks, hits);
        let knob_area = Rect { y: body.y + keys_h, height: body.height - keys_h, ..body };
        draw_knobs(frame, knob_area, nav, instance, tc, hits);
    }
}

/// What a key of the chordulator's keyboard is to a click: a note played
/// into it, as from the keyboard it listens to.
fn chord_key(note: u8) -> Target {
    Target::PianoKey(KeyRoom::Chords, note)
}

/// One line at row `dy` of `area`, cut to its width.
fn put(frame: &mut Frame, area: Rect, dy: u16, line: Line<'static>) {
    if dy < area.height {
        let line = super::fit_line(line, usize::from(area.width));
        frame.render_widget(Paragraph::new(line), Rect { y: area.y + dy, height: 1, ..area });
    }
}

/// The top line: the device, its state, and — narrow, where the chord has
/// no line of its own — the chord.
fn title(instance: &MidiFxInstance, live: &Live, wide: bool) -> Line<'static> {
    let mut spans = vec![Span::styled(" chordulator ", theme::amber_bright().add_modifier(Modifier::BOLD))];
    if instance.bypass {
        spans.push(Span::styled("\u{00b7} bypassed ", theme::dim()));
    }
    if wide {
        spans.push(Span::styled("\u{00b7} midi \u{00b7} plays live and on playback", theme::dim()));
    } else {
        match live.chord {
            Some((heard, lifted)) => {
                spans.push(Span::styled(phosphor_app::chords::heard_name(&heard), theme::bright().add_modifier(Modifier::BOLD)));
                spans.push(Span::styled(if lifted { " held" } else { "" }, theme::dim()));
            }
            None => spans.push(Span::styled("\u{00b7} no chord yet", theme::dim())),
        }
    }
    Line::from(spans)
}

/// The knob list: name, a fader and the value in words. Returns the rows
/// used.
fn draw_knobs(frame: &mut Frame, area: Rect, nav: &NavState, instance: &MidiFxInstance, tc: Color, hits: &mut HitMap) -> u16 {
    let fx = MidiFxType::Chordulator;
    let (cursor, locked) = (nav.clip_view.fx.band, nav.clip_view.fx.locked);
    let value_w = 7u16;
    let name_w = 9u16;
    let rail = area.width.saturating_sub(name_w + value_w + 2);
    let mut row = 0;
    for (i, info) in fx.params().iter().enumerate() {
        if row >= area.height {
            break;
        }
        let here = i == cursor;
        let value = instance.params.get(i).copied().unwrap_or(info.default);
        let style = match (here, locked) {
            (true, true) => theme::amber_bright().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            (true, false) => theme::amber_bright().add_modifier(Modifier::BOLD),
            _ => theme::normal(),
        };
        let y = area.y + row;
        hits.add(Rect { y, height: 1, ..area }, Target::Control(Control::Fx(i)));
        let words = fx.value_text(i, value);
        put(frame, Rect { y, height: 1, ..area }, 0, Line::from(vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, style),
            Span::styled(format!("{:<w$}", info.name, w = usize::from(name_w - 3)), style),
        ]));
        if rail >= 4 {
            let pos = (value - info.min) / (info.max - info.min).max(f32::EPSILON);
            let fg = if here { theme::glow().accent } else { tc };
            super::kit::meter::fader(frame.buffer_mut(), area.x + name_w, y, rail, pos, fg, theme::bg_val());
        }
        let vx = area.x + area.width.saturating_sub(value_w);
        put(frame, Rect { x: vx, y, width: value_w.min(area.width), height: 1 }, 0,
            Line::from(Span::styled(format!("{words:>w$}", w = usize::from(value_w) - 1), style)));
        row += 1;
    }
    row
}

/// The "how it fits" box: what the right hand is fitted to, and what the
/// keys down right now turned into.
fn draw_fit(frame: &mut Frame, area: Rect, instance: &MidiFxInstance, live: &Live) {
    let split = MidiFxType::Chordulator.value_text(CHORDULATOR_SPLIT_PARAM, f32::from(live.split));
    let fit_chords = instance.params.get(CHORDULATOR_FIT_PARAM).is_some_and(|v| *v >= 0.5);
    let mut lines = vec![
        Line::from(Span::styled(format!(" chords below {split} \u{00b7} melody fits above"), theme::amber())),
        Line::from(""),
        Line::from(Span::styled(" how it fits", theme::bright().add_modifier(Modifier::BOLD))),
    ];
    match live.chord {
        None => {
            lines.push(Line::from(Span::styled(" no chord yet: the right hand", theme::dim())));
            lines.push(Line::from(Span::styled(" plays as it comes", theme::dim())));
        }
        Some((heard, _)) => {
            let mask = if fit_chords { heard.tones } else { heard.scale };
            let names: Vec<&str> = (0..12u8)
                .map(|k| (heard.root + k) % 12)
                .filter(|pc| mask & 1 << pc != 0)
                .map(|pc| live.pitch(pc))
                .collect();
            let what = if fit_chords { " to the chord" } else { " to its scale" };
            lines.push(Line::from(vec![
                Span::styled(what, theme::normal()),
                Span::styled(format!("  {}", names.join(" ")), theme::bright()),
            ]));
            let pressed: Vec<String> = notes(live.right_pressed()).map(|n| live.key(n)).collect();
            let sounds: Vec<String> = notes(live.keys.fitted).map(|n| live.key(n)).collect();
            if pressed.is_empty() {
                lines.push(Line::from(Span::styled(" play above the split to see", theme::dim())));
                lines.push(Line::from(Span::styled(" where each note lands", theme::dim())));
            } else {
                lines.push(Line::from(vec![
                    Span::styled(" you played ", theme::normal()),
                    Span::styled(pressed.join(" "), theme::bright()),
                ]));
                lines.push(Line::from(vec![
                    Span::styled(" it sounds  ", Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD)),
                    Span::styled(sounds.join(" "), Style::default().fg(theme::glow().accent).add_modifier(Modifier::BOLD)),
                ]));
            }
            lines.push(Line::from(Span::styled(" nearest note that fits,", theme::dim())));
            lines.push(Line::from(Span::styled(" down when it is a tie", theme::dim())));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(" enter lock \u{00b7} b bypass \u{00b7} esc back", theme::dim())));
    for (dy, line) in lines.into_iter().enumerate() {
        put(frame, area, dy as u16, line);
    }
}

/// The keys of interest — the chord, its extensions, the keys down, the
/// fitted notes and the split — as the span a window must keep in sight.
fn action_span(live: &Live) -> (u8, u8) {
    let set = live.keys.chord | live.keys.pressed | live.keys.fitted | live.extended;
    let from = notes(set).next().unwrap_or(live.split.saturating_sub(12)).min(live.split.saturating_sub(1));
    let to = notes(set).last().unwrap_or(live.split.saturating_add(12)).max(live.split);
    (from, to)
}

/// The wide right-hand side: the chord in words, the split, the keyboard,
/// the dots, the key, the chord lane.
fn draw_hands(frame: &mut Frame, area: Rect, nav: &NavState, live: &Live, inks: &Inks, tc: Color, hits: &mut HitMap) {
    let mut y = 0u16;
    // The chord, in words.
    match live.chord {
        Some((heard, lifted)) => {
            let name = phosphor_app::chords::heard_name(&heard);
            put(frame, area, y, Line::from(vec![
                Span::styled(format!(" {name}"), Style::default().fg(tc).add_modifier(Modifier::BOLD)),
                Span::styled(if lifted { "  held \u{2014} the hand is up, hold keeps it" } else { "" }, theme::dim()),
            ]));
            let voicing: Vec<String> = notes(live.keys.chord).map(|n| live.key(n)).collect();
            let added: Vec<&str> = notes(live.extended).map(|n| live.pitch(n % 12)).collect();
            let mut spans = vec![
                Span::styled(" left hand ", theme::muted()),
                Span::styled(voicing.join(" \u{00b7} "), Style::default().fg(tc)),
            ];
            if !added.is_empty() {
                spans.push(Span::styled(format!("   + {}", added.join(" ")), Style::default().fg(inks.extended)));
            }
            put(frame, area, y + 1, Line::from(spans));
        }
        None => {
            put(frame, area, y, Line::from(Span::styled(" no chord yet", theme::normal().add_modifier(Modifier::BOLD))));
            put(frame, area, y + 1, Line::from(Span::styled(
                " play a chord below the split; the right hand fits it",
                theme::dim(),
            )));
        }
    }
    y += 3;

    let lane_h = if nav.chords.is_empty() { 0 } else { 4 };
    let spare = area.height.saturating_sub(y + 1 + 1 + 2 + lane_h);
    let rows = spare.min(KEYS_MAX);
    if rows < KEYS_MIN {
        // Too short for the grand keyboard: the band, as narrow panes draw.
        draw_small_keyboard(frame, Rect { y: area.y + y, height: area.height - y, ..area }, live, inks, hits);
        return;
    }
    let shape = Shape::grand(usize::from(rows));
    let width = usize::from(area.width);
    let (from, to) = action_span(live);
    let lo = shape.window_lo(LOWEST, HIGHEST, width, from, to);

    put(frame, area, y, split_marks(shape, lo, live.split, width, tc));
    y += 1;
    shape.register(lo, HIGHEST, Rect { y: area.y + y, height: rows, ..area }, hits, chord_key);
    for line in shape.draw(lo, HIGHEST, width, |n| inks.paint(live, n)) {
        put(frame, area, y, line);
        y += 1;
    }
    put(frame, area, y, press_dots(shape, lo, live, width, false));
    y += 2;
    put(frame, area, y, legend(inks, width));
    y += 2;
    if lane_h > 0 {
        draw_lane(frame, Rect { y: area.y + y, height: area.height.saturating_sub(y), ..area }, nav, tc);
    }
}

/// The keyboard in a pane too small for the grand one: the band's narrow
/// keys at whatever height there is, the split's key marked with a caret
/// on the dot row when a row is left for it.
fn draw_small_keyboard(frame: &mut Frame, area: Rect, live: &Live, inks: &Inks, hits: &mut HitMap) {
    if area.height < 2 {
        return;
    }
    let rows = usize::from(area.height - 1).min(keyboard::ROWS);
    let shape = Shape { ivory: true, ..Shape::band(rows) };
    let width = usize::from(area.width);
    let (from, to) = action_span(live);
    let lo = shape.window_lo(LOWEST, HIGHEST, width, from, to);
    shape.register(lo, HIGHEST, area, hits, chord_key);
    for (dy, line) in shape.draw(lo, HIGHEST, width, |n| inks.paint(live, n)).into_iter().enumerate() {
        put(frame, area, dy as u16, line);
    }
    put(frame, area, rows as u16, press_dots(shape, lo, live, width, true));
}

/// The row over the keys: where the chords end and the melody starts.
fn split_marks(shape: Shape, lo: u8, split: u8, width: usize, tc: Color) -> Line<'static> {
    let name = note_name(split);
    let accent = theme::glow().accent;
    let mut row = Marks::new(width);
    if split < lo {
        row.text(keyboard::MARGIN, &format!("\u{25C2} split {name} \u{00b7} melody fitted \u{25B8}"), Style::default().fg(accent));
        return row.line();
    }
    let at = shape.column_of(lo, split);
    if at >= width {
        row.text(keyboard::MARGIN, &format!("\u{25C2} chords \u{00b7} split {name} \u{25B8}"), Style::default().fg(tc));
        return row.line();
    }
    let chords = "\u{25C2} chords";
    if at > keyboard::MARGIN + chords.chars().count() + 2 {
        row.text(keyboard::MARGIN, chords, Style::default().fg(tc));
    }
    let mark = format!("\u{25BC} split {name}");
    row.text(at, &mark, Style::default().fg(accent).add_modifier(Modifier::BOLD));
    row.text(at + mark.chars().count() + 3, "melody, fitted \u{25B8}", Style::default().fg(accent));
    row.line()
}

/// The row under the keys: a dot under every key down — filled when it
/// sounds as pressed, hollow when the fit moved it — and, where there is no
/// row over the keys to mark it, a caret under the split.
fn press_dots(shape: Shape, lo: u8, live: &Live, width: usize, mark_split: bool) -> Line<'static> {
    let mut row = Marks::new(width);
    if mark_split && live.split >= lo {
        row.put(shape.column_of(lo, live.split), '\u{25B2}', Style::default().fg(theme::glow().accent));
    }
    let moved = live.right_pressed() & !live.keys.fitted;
    for n in notes(live.keys.pressed).filter(|&n| n >= lo) {
        let (dot, style) = if moved & 1 << n != 0 {
            ('\u{25E6}', theme::normal())
        } else {
            ('\u{25CF}', theme::bright())
        };
        row.put(shape.column_of(lo, n), dot, style);
    }
    row.line()
}

/// What the colours mean, once, under the keys — in fewer words where the
/// width is short.
fn legend(inks: &Inks, width: usize) -> Line<'static> {
    let words = if width >= 92 {
        [" left hand   ", " chord tone added   ", " sounding, fitted   ", " pressed, moved   ", " keys down"]
    } else {
        [" left  ", " added  ", " fitted  ", " moved  ", " down"]
    };
    let swatch = |c: Color| Span::styled("\u{2588}\u{2588}", Style::default().fg(c));
    Line::from(vec![
        Span::raw(" "),
        swatch(inks.chord),
        Span::styled(words[0], theme::muted()),
        swatch(inks.extended),
        Span::styled(words[1], theme::muted()),
        swatch(inks.fitted),
        Span::styled(words[2], theme::muted()),
        swatch(inks.moved),
        Span::styled(words[3], theme::muted()),
        Span::styled("\u{25CF}\u{25E6}", theme::bright()),
        Span::styled(words[4], theme::muted()),
    ])
}

/// The chord track through the section the playhead is in — or, in a song
/// without sections, the chords around the playhead — each a tile with its
/// bar under it, the one the playhead is under lit.
fn draw_lane(frame: &mut Frame, area: Rect, nav: &NavState, tc: Color) {
    let lane = chord_lane(nav, usize::from(area.width) / TILE_W);
    if lane.tiles.is_empty() || area.height < 3 {
        return;
    }
    put(frame, area, 0, Line::from(Span::styled(format!(" {}", lane.title), theme::muted())));
    let mut names = vec![Span::raw(" ")];
    let mut bars = vec![Span::raw(" ")];
    for tile in &lane.tiles {
        let style = if tile.current {
            Style::default().fg(theme::bg_val()).bg(tc).add_modifier(Modifier::BOLD)
        } else if tile.past {
            Style::default().fg(theme::normal_val()).bg(theme::lighten(theme::bg_val(), 6))
        } else {
            Style::default().fg(theme::quiet_val()).bg(theme::lighten(theme::bg_val(), 3))
        };
        let name = phosphor_app::state::elide_right(&tile.name, TILE_W - 2);
        names.push(Span::styled(format!(" {name:<w$}", w = TILE_W - 2), style));
        names.push(Span::raw(" "));
        bars.push(Span::styled(format!(" bar {:<w$}", tile.bar, w = TILE_W - 5), theme::dim()));
    }
    put(frame, area, 1, Line::from(names));
    put(frame, area, 2, Line::from(bars));
}

/// How wide one chord tile is, the gap after it included.
const TILE_W: usize = 12;

struct Tile {
    name: String,
    bar: i64,
    current: bool,
    past: bool,
}

struct Lane {
    title: String,
    tiles: Vec<Tile>,
}

/// The chords the lane shows, at most `fit` of them.
fn chord_lane(nav: &NavState, fit: usize) -> Lane {
    let here = nav.playhead_ticks;
    let map = &nav.tempo;
    let points = nav.chords.points();
    let current = nav.chords.in_force(here).map(|p| p.tick);
    let section = map.section_at(here).and_then(|i| nav.section_span(i).map(|span| (i, span)));
    let (title, mut window): (String, Vec<usize>) = match section {
        Some((i, (start, end))) => (
            format!("this {}", crate::state::arrange::section_label(map, i)),
            (0..points.len()).filter(|&k| points[k].tick >= start && points[k].tick < end).collect(),
        ),
        None => ("the chord track".to_string(), (0..points.len()).collect()),
    };
    // Too many to show: keep the playhead's chord in sight, a few behind it.
    if window.len() > fit {
        let at = window.iter().position(|&k| Some(points[k].tick) == current).unwrap_or(0);
        let start = at.saturating_sub(fit / 3).min(window.len() - fit);
        window = window[start..start + fit].to_vec();
    }
    let tiles = window
        .into_iter()
        .map(|k| {
            let p = &points[k];
            Tile { name: p.name(), bar: map.bar_at(p.tick) + 1, current: Some(p.tick) == current, past: current.is_some_and(|c| p.tick < c) }
        })
        .collect();
    Lane { title, tiles }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lone C names C major: the E and G the hand did not play are the
    /// chord tones it adds, placed in the octave above the C.
    #[test]
    fn a_lone_key_adds_its_triad() {
        let voicing = 1u128 << 48; // C3
        let tones = 1 << 0 | 1 << 4 | 1 << 7;
        let added: Vec<u8> = notes(extensions(tones, voicing)).collect();
        assert_eq!(added, vec![52, 55], "E3 and G3");
        assert_eq!(extensions(tones, 0), 0, "no voicing, nothing added");
    }

    /// The split's own key is the right hand's; everything below it the
    /// left's.
    #[test]
    fn the_split_key_belongs_to_the_right_hand() {
        assert_eq!(below(60) & 1 << 60, 0);
        assert_ne!(below(60) & 1 << 59, 0);
        assert_eq!(below(0), 0);
    }
}
