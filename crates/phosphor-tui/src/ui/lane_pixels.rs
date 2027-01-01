//! A lane's clips in full resolution, for a window: an audio clip's
//! waveform a pixel column at a time, a clip's notes as small bars where
//! they really start and stop, and a fade's curve as a line — each read
//! through the same walks the braille dots are drawn from
//! ([`super::lanes::wave_reach`], [`super::lanes::miniature`],
//! [`super::fade_marks::curve_points`]), so the two pictures can never
//! disagree. The clip's number, its edge, the seams and the playhead are
//! symbols, drawn over the picture as the terminal draws them.

use super::fade_marks::{curve_points, Fades};
use super::lanes::{miniature, wave_reach};
use super::*;
use crate::pixels::{self, Ink, Pen, Shape, Takes};
use ratatui::buffer::Buffer;

/// A clip drawn on the lane, as the lane drew it: its place in the
/// track's clips, its ink, its fades, and the columns its tint covers —
/// the picture stays inside them.
pub(super) type Drawn = (usize, Color, Fades, (usize, usize));

/// How far in from the body's top and bottom the pictures keep.
const PAD: f32 = 0.08;

/// The pictures of `clips` and the curves of `faded` over the lane's body
/// rows `body`, once the lane has drawn its cells into `buf`.
/// The light trailing the playhead across the clip it is playing, as a
/// window draws it: a smooth sweep from a beat behind up to the playhead
/// where it really is, swelling on each beat, over the grounds the cells
/// had before the terminal's stepped trail warmed them.
pub(super) struct Trail {
    pub grounds: Vec<(u16, u16, Color)>,
    /// From a beat behind to the playhead, in cells from the lane's left.
    span: (f32, f32),
    /// The clip's cells.
    clip: (usize, usize),
    /// 0.65 to 1: brightest on the beat, easing off before the next.
    pulse: f32,
}

impl Trail {
    pub fn new(view: &LaneWindow, snap: &TransportSnapshot, clip: (usize, usize), w: usize) -> Self {
        let at = snap.position_ticks;
        let span = (view.place(at - super::motion::sparks::TRAIL_TICKS, w) as f32, view.place(at, w) as f32);
        let beat = phosphor_core::transport::Transport::PPQ;
        let phase = at.rem_euclid(beat) as f32 / beat as f32;
        Self { grounds: Vec::new(), span, clip, pulse: 0.65 + 0.35 * (1.0 - phase).powi(2) }
    }
}

#[allow(clippy::too_many_arguments)] // one lane's pictures and where they go
pub(super) fn add(buf: &Buffer, body: Rect, view: &LaneWindow, track: &TrackState, clips: &[Drawn], faded: &[Fades], map: &TempoMap, trail: Option<&Trail>) {
    pixels::add(buf, body, Takes::Braille, |pen| {
        let place = Place { left: f32::from(body.x), top: f32::from(body.y), w: usize::from(body.width), rows: usize::from(body.height) };
        for &(x, y, ground) in trail.map_or(&[][..], |t| &t.grounds) {
            pen.ground(x, y, ground);
        }
        for &(ci, ink, fades, (a, b)) in clips {
            let clip = &track.clips[ci];
            // A looped clip's repeats are dimmer than its first time round.
            let repeats = clip.loop_ticks.filter(|&p| p > 0).map(|p| clip.start_tick + p);
            let echo = theme::dim_color(ink, 55);
            let cells = (place.left + a as f32, place.left + b as f32);
            match &clip.audio {
                Some(audio) => wave(pen, &place, view, clip, audio, map, &fades, (ink, echo), repeats, cells),
                None => notes(pen, &place, view, clip, (ink, echo), repeats, cells),
            }
        }
        for fades in faded {
            curves(pen, &place, view, fades);
        }
        if let Some(t) = trail {
            let from = place.left + t.span.0.max(t.clip.0 as f32);
            let to = place.left + t.span.1.min(t.clip.1 as f32);
            if to > from {
                let accent = super::motion::sparks::glow_colour();
                let at = [from, place.top, to, place.top + place.rows as f32];
                let right = Ink::faded(accent, (120.0 * t.pulse) as u8);
                pen.shape(Shape::Sweep { at, left: Ink::faded(accent, 0), right });
            }
        }
    });
}

/// One audio clip's waveform and fade curves over `rect`, as the lanes
/// draw them: the audio panel's close look at the clip under the cursor.
#[allow(clippy::too_many_arguments)] // one clip's picture and where it goes
pub(super) fn audio_clip(
    buf: &Buffer,
    rect: Rect,
    view: &LaneWindow,
    clip: &Clip,
    audio: &phosphor_app::state::AudioClip,
    map: &TempoMap,
    fades: &Fades,
    ink: Color,
) {
    pixels::add(buf, rect, Takes::Braille, |pen| {
        let place = Place { left: f32::from(rect.x), top: f32::from(rect.y), w: usize::from(rect.width), rows: usize::from(rect.height) };
        let cells = (place.left, place.left + place.w as f32);
        wave(pen, &place, view, clip, audio, map, fades, (ink, ink), None, cells);
        curves(pen, &place, view, fades);
    });
}

/// Where a clip's picture goes, in cells: a lane's body, the roll's
/// overview strip, the audio panel's waveform.
pub(super) struct Place {
    pub left: f32,
    pub top: f32,
    pub w: usize,
    pub rows: usize,
}

impl Place {
    fn x(&self, view: &LaneWindow, tick: i64) -> f32 {
        self.left + view.place(tick, self.w) as f32
    }
}

#[allow(clippy::too_many_arguments)] // one clip's waveform and its looks
fn wave(
    pen: &mut Pen,
    at: &Place,
    view: &LaneWindow,
    clip: &Clip,
    audio: &phosphor_app::state::AudioClip,
    map: &TempoMap,
    fades: &Fades,
    (ink, echo): (Color, Color),
    repeats: Option<i64>,
    (a, b): (f32, f32),
) {
    let per = pixels::columns_per_cell();
    let columns = at.w * per;
    let end = clip.start_tick + clip.length_ticks;
    let column_of = |x: f32| ((x - at.left) * per as f32).round() as usize;
    let first = (view.place(clip.start_tick, columns).floor().max(0.0) as usize).max(column_of(a)).min(columns);
    let last = (view.place(end, columns).ceil().max(0.0) as usize).min(column_of(b)).min(columns);
    // The first time round, then the repeats: each its own run of columns.
    let split = repeats.map_or(last, |t| (view.place(t, columns).round().max(0.0) as usize).clamp(first, last));
    let (top, bottom) = (at.top + PAD, at.top + at.rows as f32 - PAD);
    for (from, to, colour) in [(first, split, ink), (split, last, echo)] {
        if from >= to {
            continue;
        }
        let mut reach = vec![(0.5f32, 0.5f32); to - from];
        wave_reach(view, clip, audio, map, fades, columns, from..to, |column, loudest, taper| {
            // A take whose pyramid is still being made is a thread.
            let r = loudest.unwrap_or(1e-3) * taper * 0.5;
            reach[column - from] = (0.5 - r, 0.5 + r);
        });
        let span = [at.left + from as f32 / per as f32, top, at.left + to as f32 / per as f32, bottom];
        pen.wave(span, Ink::solid(colour), reach);
    }
    // The line the waveform is drawn about, faint, the clip's length.
    let mid = (top + bottom) / 2.0;
    let (x0, x1) = (at.x(view, clip.start_tick).max(a), at.x(view, end).min(b));
    pen.shape(Shape::Line { at: [x0, mid, x1, mid], width: 1.0, ink: Ink::faded(ink, 90) });
}

pub(super) fn notes(pen: &mut Pen, at: &Place, view: &LaneWindow, clip: &Clip, (ink, echo): (Color, Color), repeats: Option<i64>, (a, b): (f32, f32)) {
    miniature(clip, at.rows, |start, stop, dot_row| {
        let (x0, x1) = (at.x(view, clip.start_tick + start).max(a), at.x(view, clip.start_tick + stop).min(b));
        if x1 <= x0 {
            return;
        }
        let y0 = at.top + dot_row as f32 / 4.0;
        let colour = if repeats.is_some_and(|r| clip.start_tick + start >= r) { echo } else { ink };
        pen.shape(Shape::Box { at: [x0, y0, x1, y0 + 0.25], inset: 0.5, round: 0.75, hollow: 0.0, ink: Ink::solid(colour) });
    });
}

/// A fade's curve from the bottom corner to the top, in the accent the
/// braille curve is drawn in: a line through its points, four a cell.
fn curves(pen: &mut Pen, at: &Place, view: &LaneWindow, fades: &Fades) {
    const PER: usize = 4;
    let levels = (at.rows * 4).saturating_sub(1) as f32;
    let ink = Ink::solid(theme::glow().playhead);
    let mut last: Option<(usize, usize, f32, f32)> = None;
    curve_points(view, fades, at.w * PER, |curve, column, gain| {
        let x = at.left + (column as f32 + 0.5) / PER as f32;
        let y = at.top + ((1.0 - gain) * levels + 0.5) / 4.0;
        if let Some((_, _, px, py)) = last.filter(|&(c, col, ..)| c == curve && col + 1 == column) {
            pen.shape(Shape::Line { at: [px, py, x, y], width: 1.5, ink });
        }
        last = Some((curve, column, x, y));
    });
}
