//! The live lanes in full resolution, for a window: the road as smooth
//! lanes running away to a far end that fades into the ground, the notes
//! coming down it as lit bars with a bright core and a lit front edge, a
//! beam of light rising up a lane while its note sounds and dimming after,
//! a flare as each note lands, and the hit line pulsing gently on the
//! beat.
//!
//! Drawn from the very road, notes and lit levels the cells were drawn
//! from — the same [`Road`], the same depth and height maps, only not
//! rounded to a cell — so the picture is always what the terminal shows,
//! smoother. The lane labels under the line stay words.

use super::*;
use crate::pixels::{self, Ink, Pen, Shape, Takes};
use crate::ui::motion::beam::{self, Beam, Lighting};
use phosphor_app::motion::light::ease_out;

/// What the lanes drew this frame, for their picture.
pub(super) struct Scene<'a> {
    /// The lanes' box: the road from its top, the hit line under it.
    pub area: Rect,
    pub road: Road,
    pub rows: u16,
    pub lanes: &'a Lanes,
    pub notes: &'a [LaneNote],
    pub window: Window,
    /// How lit each lane's label and hit line are, 0 to 100.
    pub levels: &'a [u16],
    pub light: Lighting,
}

/// How much of the road's far end a note fades in over, rather than
/// popping into view there.
const FADE_IN: f64 = 0.12;

/// A lane's beam at its foot, as a share of the lane's width there.
const BEAM_WIDTH: f64 = 0.2;

/// The road, its notes and its beams over the lanes' cells, and the hit
/// line; nothing at all outside a window.
pub(super) fn add(buf: &Buffer, s: &Scene) {
    let pic = Rect { height: s.rows + 1, ..s.area };
    pixels::add(buf, pic, Takes::Ink, |pen| {
        let bg = theme::bg_val();
        for y in pic.top()..pic.bottom() {
            for x in pic.left()..pic.right() {
                pen.ground(x, y, bg);
            }
        }
        road(pen, s);
        let lights = lane_lights(s);
        for (lane, &lit) in lights.iter().enumerate().take(s.lanes.count) {
            lane_beam(pen, s, lane, lit);
        }
        notes(pen, s);
        hit_line(pen, s);
    });
    // The window's glow brightest on the hit line under a lane that sounds.
    let hit_y = s.area.y + s.rows;
    for (lane, _) in s.levels.iter().enumerate().filter(|(_, &l)| l >= 50) {
        let (l, r) = s.road.lane(lane, 0.0);
        let x = (l.round() as u16).max(s.area.x);
        let w = (r.round() as u16).min(s.area.right()).saturating_sub(x);
        pixels::light(Rect::new(x, hit_y, w, 1), pixels::FOCUS);
    }
}

/// The height above the hit line, in rows, a moment `ahead` ticks off is
/// drawn at, and the depth there.
fn place(s: &Scene, ahead: i64) -> (f64, f64) {
    let rows = f64::from(s.rows);
    let h = geometry::height_of(ahead, s.window.ahead, rows);
    (h, geometry::depth_at(h / rows))
}

/// The row `h` rows above the hit line, in cells from the screen's top.
fn y_of(s: &Scene, h: f64) -> f32 {
    (f64::from(s.area.y + s.rows) - h) as f32
}

fn pair((a, b): (f64, f64)) -> [f32; 2] {
    [a as f32, b as f32]
}

/// The lanes in their two tones, near to far, fading toward the ground at
/// the far end, with a faint rail along the road's two edges.
fn road(pen: &mut Pen, s: &Scene) {
    let (top, bottom) = (s.area.y as f32, y_of(s, 0.0));
    let bg = theme::bg_val();
    for lane in 0..s.lanes.count {
        let near = lane_fill(lane);
        let shade = [Ink::solid(theme::blend(bg, near, 45)), Ink::solid(near)];
        pen.shape(Shape::Slant { y: [top, bottom], top: pair(s.road.lane(lane, 1.0)), bottom: pair(s.road.lane(lane, 0.0)), shade, round: false });
    }
    let rail = Ink::faded(theme::normal_val(), 40);
    let (far, near) = (s.road.edges(1.0), s.road.edges(0.0));
    for (a, b) in [(far.0, near.0), (far.1, near.1)] {
        pen.shape(Shape::Line { at: [a as f32, top, b as f32, bottom], width: 1.0, ink: rail });
    }
}

/// How bright each lane's beam is and how much its newest note flares: the
/// brightest of its notes the playhead has reached, or full while the keys
/// play it; nothing for a lane not heard. One pass over the frame's notes.
fn lane_lights(s: &Scene) -> [(f32, f32); gather::MAX_LANES] {
    let level = s.light.level;
    let mut out = std::array::from_fn(|i| {
        let lane = s.lanes.list[i];
        (if lane.live && lane.heard { level.beam(0.0) } else { 0.0 }, 0.0)
    });
    for n in s.notes.iter().filter(|n| n.from <= 0 && s.lanes.list[n.lane].heard) {
        let after = if n.to > 0 { -1.0 } else { n.since_ms - n.length_ms };
        let lit: &mut (f32, f32) = &mut out[n.lane];
        lit.0 = lit.0.max(level.beam(after));
        lit.1 = lit.1.max(level.flare(n.since_ms));
    }
    out
}

/// The beam up lane `lane` while its note sounds, `bright` and its newest
/// note flaring `flare`: rising from the hit line toward the far end,
/// narrowing with the road, and sinking back down as it dims once the note
/// stops; a pool of light where it stands on the line. Under the notes, so
/// a note's edges are never washed out.
fn lane_beam(pen: &mut Pen, s: &Scene, lane: usize, (bright, flare): (f32, f32)) {
    if bright <= 0.0 {
        return;
    }
    let colour = theme::lane_glow();
    let reach = 0.35 + 0.65 * f64::from(ease_out(bright));
    let top_t = geometry::depth_at(reach);
    let centre = |t: f64| {
        let (l, r) = s.road.lane(lane, t);
        ((l + r) / 2.0, (r - l) * BEAM_WIDTH)
    };
    let ((fx, fw), (tx, tw)) = (centre(0.0), centre(top_t));
    let foot_y = y_of(s, 0.0);
    let beam = Beam {
        foot: (fx as f32, foot_y),
        top: (tx as f32, y_of(s, reach * f64::from(s.rows))),
        width: [fw as f32, tw as f32],
        colour,
        bright: bright * 0.5,
        fades: true,
    };
    beam::draw(pen, &beam, &s.light);
    let (l, r) = s.road.lane(lane, 0.0);
    let pool = bright * 0.6 + flare * s.light.level.flare_gain();
    beam::floor(pen, (fx as f32, foot_y), ((r - l) * 0.55) as f32, colour, pool, &s.light);
}

/// The notes coming down their lanes, the sounding ones last so they lie
/// over those still coming: each a bar as wide as its lane less an inset,
/// shaded as a rod — darker at its sides, its colour, a near-white core —
/// lit along its front edge, and fading in at the road's far end.
fn notes(pen: &mut Pen, s: &Scene) {
    let glow = theme::lane_glow();
    for sounding_pass in [false, true] {
        for n in s.notes.iter().filter(|n| n.sounding() == sounding_pass) {
            let (lo, t_lo) = place(s, n.from);
            let (hi, t_hi) = place(s, n.to);
            if hi <= lo {
                continue;
            }
            let lane = s.lanes.list[n.lane];
            let lit = sounding_pass && lane.heard;
            // The terminal's colours, its fade with distance unstepped.
            let at = |t: f64| if lit { glow } else { faded(lane, t) };
            let flare = if lit && s.lanes.swells { s.light.level.flare(n.since_ms) } else { 0.0 };
            let bar = Bar { y: [y_of(s, hi), y_of(s, lo)], t: [t_hi, t_lo], lane: n.lane, swell: f64::from(flare) * 0.35 };
            // Faded in over the far end of the road: the note as seen at
            // its middle.
            let seen = (((1.0 - (t_hi + t_lo) / 2.0) / FADE_IN).clamp(0.0, 1.0)) as f32;
            let colour = at((t_hi + t_lo) / 2.0);
            let sheen = if s.light.paper { 0.35 } else { 0.55 };
            bar.slant(pen, s, 0.0, [beam::whiter(colour, 12), theme::dim_color(colour, 70)], [seen, seen], true);
            bar.slant(pen, s, 0.3, [beam::whiter(colour, 45), colour], [sheen * seen, 0.0], true);
            // Deeper toward the far end, down a long note's length.
            let depth = |t: f64| (t * 0.45) as f32 * seen;
            bar.slant(pen, s, 0.0, [theme::bg_val(); 2], [depth(t_hi), depth(t_lo)], false);
            if flare > 0.0 {
                let gain = flare * s.light.level.flare_gain();
                // A touch whiter, never washing the note out.
                bar.slant(pen, s, 0.0, [Color::Rgb(255, 255, 255); 2], [gain * 0.6, gain * 0.2], true);
            }
            // The front edge, the face toward the player, caught by the light.
            let (l, r) = bar.edges(s, t_lo, 0.05);
            let front = Ink::faded(beam::whiter(colour, 50), (150.0 * seen) as u8);
            pen.shape(Shape::Line { at: [l as f32, bar.y[1], r as f32, bar.y[1]], width: 1.0, ink: front });
        }
    }
}

/// A note's bar: its top and bottom rows and the depths there, its lane,
/// and how many columns it swells each side as it lands.
struct Bar {
    y: [f32; 2],
    t: [f64; 2],
    lane: usize,
    swell: f64,
}

impl Bar {
    /// The bar's sides at depth `t`, in from its lane's by the terminal's
    /// inset and a further share `more` of what is left.
    fn edges(&self, s: &Scene, t: f64, more: f64) -> (f64, f64) {
        let (l, r) = s.road.lane(self.lane, t);
        let inset = (r - l) * NOTE_INSET;
        let (l, r) = (l + inset - self.swell, r - inset + self.swell);
        let cut = (r - l) * more;
        (l + cut, r - cut)
    }

    /// The bar `more` in from its sides, shaded from the first colour to
    /// the second at those alphas (0 to 1): top to bottom, or middle to
    /// sides when `round`.
    fn slant(&self, pen: &mut Pen, s: &Scene, more: f64, colours: [Color; 2], alpha: [f32; 2], round: bool) {
        let ink = |c: Color, a: f32| Ink::faded(c, (a.clamp(0.0, 1.0) * 255.0) as u8);
        pen.shape(Shape::Slant {
            y: self.y,
            top: pair(self.edges(s, self.t[0], more)),
            bottom: pair(self.edges(s, self.t[1], more)),
            shade: [ink(colours[0], alpha[0]), ink(colours[1], alpha[1])],
            round,
        });
    }
}

/// The hit line across the road's near end, lit under each lane as its
/// label is, and lifted a little on each beat.
fn hit_line(pen: &mut Pen, s: &Scene) {
    let (glow, rule) = (theme::lane_glow(), theme::normal_val());
    // Just under the road, so the notes land right on it.
    let y = y_of(s, 0.0) + 0.06;
    // Toward the ink: brighter on a dark ground, deeper on paper, and less
    // there.
    let lift = (s.light.pulse * 255.0 * if s.light.paper { 0.3 } else { 0.8 }) as u8;
    for (lane, &level) in s.levels.iter().enumerate() {
        let (l, r) = s.road.lane(lane, 0.0);
        let colour = if level > 0 { theme::blend(rule, glow, level) } else { rule };
        let colour = theme::lighten(colour, lift);
        let width = if level > 0 { 2.0 + f32::from(level) / 100.0 } else { 1.5 };
        pen.shape(Shape::Line { at: [l as f32 + 0.1, y, r as f32 - 0.1, y], width, ink: Ink::solid(colour) });
    }
}
