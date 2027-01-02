//! The live lanes: while the song plays, the box beside the piano roll is a
//! road running away from the player, a lane for each track that plays in
//! the bar ahead, and their notes come down it toward the hit line at the
//! bottom, landing on it as they sound. A sounding note glows in the
//! accent and swells for a moment as it lands; the lane's label under the
//! line lights while it sounds, and fades once it stops.
//!
//! Lanes are tracks, not pitches — the roll beside it already shows the
//! open clip by pitch — so the road shows the whole song's playing at a
//! glance: the open clip's track always, the track the keys play while
//! they are held, then the nearest tracks with notes in the bar ahead, up
//! to five.
//!
//! It only draws. No key changes, no click lands on it; stopped, the box is
//! the note inspector again, and while playing its line along the bottom
//! still says what the roll's cursor is on.
//!
//! Smooth on any terminal: a note's ends move an eighth of a row at a time
//! in block characters, the lanes' slanted edges an eighth of a column, all
//! in theme colours, and a frame's work is bounded by the box's cells and
//! the notes in the window (see [`gather`]).

use super::*;
use ratatui::buffer::Buffer;

mod gather;
mod geometry;
mod picture;

use gather::{LaneNote, Lanes, Window};
use geometry::Road;

/// How long a lane's label stays lit after its note begins, at least —
/// so a sixteenth hat still reads as a flash — and how long it takes to
/// fade once the note and that hold are over. In milliseconds.
const HOLD_MS: f32 = 150.0;
const FADE_MS: f32 = 70.0;

/// How long a note swells, a column wider each side, as it lands.
const SWELL_MS: f32 = 100.0;

/// How long the lanes stay up after the last held key comes up while the
/// song is stopped, so a phrase played into the keys does not flick the
/// box back and forth between its views at every gap.
const LIVE_LINGER: std::time::Duration = std::time::Duration::from_millis(1500);

/// How many steps a note's colour fades through from the hit line to the
/// far end of the road.
const FADE_STEPS: usize = 8;

/// The fewest rows of road worth drawing; under it the box stays the
/// inspector.
const MIN_ROAD: u16 = 4;

/// The lower eighths of a cell, one to seven, and the left ones.
const LOWER: [char; 8] = [' ', '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}'];
const LEFT: [char; 8] = [' ', '\u{258F}', '\u{258E}', '\u{258D}', '\u{258C}', '\u{258B}', '\u{258A}', '\u{2589}'];

/// Whether keys are held now, or were within [`LIVE_LINGER`] — kept by the
/// keys themselves in the app's state, not by the drawing.
pub(crate) fn keys_recently_held(nav: &NavState) -> bool {
    nav.live_keys.recently_held(LIVE_LINGER)
}

/// Whether the box shows the lanes rather than the inspector: while the
/// song plays, and while the player plays into the keys — with motion on.
/// Off, the box stays the inspector, the screen as it always was.
pub(super) fn showing(nav: &NavState, snap: &TransportSnapshot, area: Rect) -> bool {
    nav.motion.level.on() && area.height >= MIN_ROAD + 2 && area.width >= 10 && (snap.playing || keys_recently_held(nav))
}

/// How lit a lane's label is, 0 to 100: full while one of its notes sounds
/// and for [`HOLD_MS`] after it began, fading over [`FADE_MS`] after that.
fn label_level(notes: &[LaneNote], lane: usize) -> u16 {
    notes
        .iter()
        .filter(|n| n.lane == lane && n.from <= 0)
        .map(|n| {
            if n.to > 0 {
                return 100;
            }
            let over = n.since_ms - n.length_ms.max(HOLD_MS);
            if over < 0.0 { 100 } else { (100.0 * (1.0 - over / FADE_MS)).max(0.0) as u16 }
        })
        .max()
        .unwrap_or(0)
}

/// How far in from each side of its lane a note's block stands, as a share
/// of the lane's width.
const NOTE_INSET: f64 = 0.18;

/// A note's colour in `lane` at depth `t` (0 at the hit line, 1 at the far
/// end): its track's, fading with distance as a road's far end does — or
/// faded right down for a lane not heard.
fn faded(lane: gather::Lane, t: f64) -> Color {
    let tc = theme::track_color(lane.colour_index);
    if lane.heard { theme::dim_color(tc, 100 - (t.clamp(0.0, 1.0) * 35.0).round() as u16) } else { theme::dim_color(tc, 30) }
}

/// The two tones the lanes alternate in, a little off the ground.
fn lane_fill(lane: usize) -> Color {
    theme::blend(theme::bg_val(), theme::normal_val(), if lane.is_multiple_of(2) { 13 } else { 7 })
}

/// The lanes, filling `area`, with the roll's cursor note on the bottom row
/// when there is room for it.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, summary: Option<&str>) {
    let window = Window::of(&nav.tempo, snap.position_ticks);
    let lanes = gather::lanes(nav, snap, window, nav.live_keys.bits() != 0);
    if lanes.count == 0 {
        return;
    }
    let strip = u16::from(area.height >= MIN_ROAD + 8 && summary.is_some());
    let road_rows = area.height - 2 - strip;
    let road = Road {
        centre: f64::from(area.x) + f64::from(area.width) / 2.0,
        near_width: f64::from(area.width),
        lanes: lanes.count,
    };
    let hit_y = area.y + road_rows;
    gather::with_notes(nav, snap, &lanes, window, |notes| {
        let buf = frame.buffer_mut();
        draw_road(buf, area, road, road_rows);
        draw_blocks(buf, area, road, road_rows, &lanes, notes, window);
        let levels: [u16; gather::MAX_LANES] = std::array::from_fn(|i| {
            let lane = lanes.list[i];
            if i >= lanes.count || !lane.heard {
                0
            } else if lane.live {
                100
            } else {
                label_level(notes, i)
            }
        });
        draw_hit_line(buf, area, road, hit_y, &levels[..lanes.count]);
        draw_labels(buf, area, road, hit_y + 1, &lanes, &levels[..lanes.count]);
        if crate::pixels::on() {
            let light = super::motion::beam::Lighting::of(nav, snap);
            let scene = picture::Scene { area, road, rows: road_rows, lanes: &lanes, notes, window, levels: &levels[..lanes.count], light };
            picture::add(buf, &scene);
        }
    });
    if let Some(text) = summary.filter(|_| strip == 1) {
        let y = area.bottom() - 1;
        let style = theme::quiet();
        for (i, c) in text.chars().take(usize::from(area.width)).enumerate() {
            super::kit::put_char(frame.buffer_mut(), area.x + i as u16, y, c, style);
        }
    }
}

/// The road's lanes in their two tones, their slanted edges drawn to an
/// eighth of a column: a cell an edge crosses is a left block in the
/// colour on its left over the colour on its right.
fn draw_road(buf: &mut Buffer, area: Rect, road: Road, rows: u16) {
    let bg = theme::bg_val();
    for row in 0..rows {
        let y = area.y + rows - 1 - row;
        let t = geometry::depth_at((f64::from(row) + 0.5) / f64::from(rows));
        let (left, right) = road.edges(t);
        // The colour at column position `x`.
        let at = |x: f64| -> Color {
            if x < left || x >= right {
                return bg;
            }
            let each = (right - left) / road.lanes as f64;
            lane_fill((((x - left) / each) as usize).min(road.lanes - 1))
        };
        for cx in area.x..area.right() {
            let x = f64::from(cx);
            // The one edge in this cell, if any: the road's or a lane's.
            let each = (right - left) / road.lanes as f64;
            let edge = (0..=road.lanes).map(|i| left + each * i as f64).find(|&e| e > x && e < x + 1.0);
            let cell = &mut buf[(cx, y)];
            match edge {
                Some(e) => {
                    let eighths = ((e - x) * 8.0).round() as usize;
                    let (l, r) = (at(x + (e - x) / 2.0), at(e + (x + 1.0 - e) / 2.0));
                    match eighths {
                        0 => cell.set_char(' ').set_bg(r),
                        8 => cell.set_char(' ').set_bg(l),
                        n => cell.set_char(LEFT[n]).set_fg(l).set_bg(r),
                    };
                }
                None => {
                    cell.set_char(' ').set_bg(at(x + 0.5));
                }
            }
        }
    }
}

/// The notes coming down their lanes. Each is a block as long as the note,
/// inset in its lane, its ends drawn to an eighth of a row; a sounding one
/// glows and, as it lands, swells a column each side.
fn draw_blocks(buf: &mut Buffer, area: Rect, road: Road, rows: u16, lanes: &Lanes, notes: &[LaneNote], window: Window) {
    let glow = theme::lane_glow();
    let rows_f = f64::from(rows);
    // Each lane's colour at eight depths, fainter with distance as a road's
    // far end is — or faded right down for a lane not heard. Worked out
    // once a frame, so a note's rows look a colour up rather than fade one.
    let fades: [[Color; FADE_STEPS]; gather::MAX_LANES] = std::array::from_fn(|i| {
        let lane = lanes.list[i];
        std::array::from_fn(|step| faded(lane, step as f64 / (FADE_STEPS - 1) as f64))
    });
    // The sounding notes last, so they lie over the ones still coming.
    for sounding_pass in [false, true] {
        for n in notes.iter().filter(|n| n.sounding() == sounding_pass) {
            let lane = lanes.list[n.lane];
            let low = geometry::height_of(n.from, window.ahead, rows_f);
            let high = geometry::height_of(n.to, window.ahead, rows_f);
            if high <= low {
                continue;
            }
            let swell = i32::from(lanes.swells && sounding_pass && lane.heard && n.since_ms < SWELL_MS);
            let first = low.floor() as u16;
            let last = (high.ceil() as u16).min(rows);
            for row in first..last {
                let y = area.y + rows - 1 - row;
                let t = geometry::depth_at((f64::from(row) + 0.5) / rows_f);
                let colour = if sounding_pass && lane.heard {
                    glow
                } else {
                    fades[n.lane][((t * (FADE_STEPS - 1) as f64).round() as usize).min(FADE_STEPS - 1)]
                };
                let (l, r) = road.lane(n.lane, t);
                let inset = (r - l) * NOTE_INSET;
                let (road_l, road_r) = road.edges(t);
                let x0 = ((l + inset).round() as i32 - swell).max(road_l.floor() as i32).max(i32::from(area.x));
                let x1 = ((r - inset).round() as i32 + swell).min(road_r.ceil() as i32).min(i32::from(area.right()));
                let x1 = x1.max(x0 + 1).min(i32::from(area.right()));
                let ground = lane_fill(n.lane);
                let lo = (low - f64::from(row)).max(0.0);
                let hi = (high - f64::from(row)).min(1.0);
                let (ch, fg, bg) = cell_glyph(lo, hi, colour, ground);
                for x in x0..x1 {
                    buf[(x as u16, y)].set_char(ch).set_fg(fg).set_bg(bg);
                }
            }
        }
    }
}

/// How a cell shows a block covering the share `lo..hi` of its height,
/// from the bottom: the character, its ink and its ground. A block's top
/// end is a lower eighth in the block's colour; its bottom end, which only
/// an upper block could draw, is a lower eighth in the ground's colour over
/// the block's.
fn cell_glyph(lo: f64, hi: f64, block: Color, ground: Color) -> (char, Color, Color) {
    let eighth = |v: f64| (v * 8.0).round() as usize;
    match (eighth(lo), eighth(hi)) {
        (0, 8) => (' ', block, block),
        (0, h) => (LOWER[h.max(1)], block, ground),
        (l, 8) => (LOWER[l.min(7)], ground, block),
        // A note shorter than a row, inside one: drawn from its top down to
        // the cell's floor, the nearest a cell comes.
        (_, h) => (LOWER[h.clamp(1, 7)], block, ground),
    }
}

/// The hit line: a rule across the road's near end, lit in the accent
/// under each lane as its label is.
fn draw_hit_line(buf: &mut Buffer, area: Rect, road: Road, y: u16, levels: &[u16]) {
    let glow = theme::lane_glow();
    let rule = theme::normal_val();
    for (lane, &level) in levels.iter().enumerate() {
        let (l, r) = road.lane(lane, 0.0);
        let colour = if level > 0 { theme::blend(rule, glow, level) } else { rule };
        let style = Style::default().fg(colour).bg(theme::bg_val());
        let style = if level > 0 { style.add_modifier(Modifier::BOLD) } else { style };
        for x in (l.round() as u16).max(area.x)..(r.round() as u16).min(area.right()) {
            super::kit::put_char(buf, x, y, if level > 0 { '\u{2501}' } else { '\u{2500}' }, style);
        }
    }
}

/// The lane labels under the hit line: a chip each, lit in the accent as
/// the lane's notes sound and fading after.
fn draw_labels(buf: &mut Buffer, area: Rect, road: Road, y: u16, lanes: &Lanes, levels: &[u16]) {
    let glow = theme::lane_glow();
    let rest = theme::blend(theme::bg_val(), theme::normal_val(), 10);
    for (i, (lane, &level)) in lanes.as_slice().iter().zip(levels).enumerate() {
        let (l, r) = road.lane(i, 0.0);
        let (x0, x1) = ((l.round() as u16).max(area.x), (r.round() as u16).min(area.right()));
        // A gap of the ground between chips.
        let x1 = if x1 > x0 + 2 { x1 - 1 } else { x1 };
        let chip = if level > 0 { theme::blend(rest, glow, level) } else { rest };
        let ink = if lane.heard { theme::ink_on(chip) } else { theme::dim_color_val() };
        let width = usize::from(x1.saturating_sub(x0));
        let letters = (lane.label.iter().rposition(|&c| c != ' ').map_or(0, |i| i + 1)).min(width);
        let pad = ((width - letters) / 2) as u16;
        let style = Style::default().fg(ink).bg(chip);
        let style = if level >= 50 { style.add_modifier(Modifier::BOLD) } else { style };
        for x in x0..x1 {
            super::kit::put_char(buf, x, y, ' ', style);
        }
        for (k, &c) in lane.label[..letters].iter().enumerate() {
            super::kit::put_char(buf, x0 + pad + k as u16, y, c, style);
        }
    }
}

#[cfg(test)]
mod tests;
