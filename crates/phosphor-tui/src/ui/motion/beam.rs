//! Lines of light, for a window: the roll's playhead and the beams that
//! rise from the live lanes' hit line while their notes sound, drawn as
//! lit glass rods rather than a stroke of colour — a soft halo, a body in
//! the line's colour, a thin core nearly white, and a highlight travelling
//! up it while the song plays.
//!
//! How they move is worked out in `phosphor_app::motion::light`, from the
//! song's position and the frame's clock; here is only the drawing. A
//! light theme gets the body and the core alone, fainter: light spread
//! over paper reads as a smudge.

use ratatui::style::Color;

use phosphor_app::motion::Level;
use phosphor_app::state::NavState;
use phosphor_core::transport::TransportSnapshot;

use crate::pixels::{Ink, Pen, Shape};
use crate::theme;

/// What lights the frame's lines: the motion setting, where the travelling
/// highlight is, how far the beat's pulse lifts the light, and whether the
/// ground is a light one.
#[derive(Debug, Clone, Copy)]
pub(in crate::ui) struct Lighting {
    pub level: Level,
    pub shimmer: Option<f32>,
    pub pulse: f32,
    pub paper: bool,
}

impl Lighting {
    /// The frame's lighting. Only a playing song moves it: stopped, the
    /// highlight and the pulse are gone and every frame is the last one,
    /// so the window rests.
    pub(in crate::ui) fn of(nav: &NavState, snap: &TransportSnapshot) -> Self {
        let level = nav.motion.level;
        if !snap.playing || !level.on() {
            return Self { level, ..Self::still() };
        }
        let paper = theme::light_ground();
        let at = snap.position_ticks;
        let beat = nav.tempo.beat_at(at);
        let ms = ((nav.tempo.seconds_at(at) - nav.tempo.seconds_at(beat.start)) * 1000.0) as f32;
        let downbeat = nav.tempo.bar_start(nav.tempo.bar_at(at)) == beat.start;
        Self { level, shimmer: level.shimmer(nav.motion.now_ms), pulse: level.pulse(ms, downbeat), paper }
    }

    /// No motion at all: a line drawn as a rod, nothing lighting or moving
    /// it.
    pub(in crate::ui) fn still() -> Self {
        Self { level: Level::Off, shimmer: None, pulse: 0.0, paper: theme::light_ground() }
    }
}

/// A line of light, in cells: its foot and its top — a beam up a road in
/// perspective leans toward the road's middle and narrows — its width at
/// each, its colour, how bright it is (0 to 1), and whether it fades to
/// nothing toward its top, as a beam does, or stays lit, as the playhead.
#[derive(Debug, Clone, Copy)]
pub(in crate::ui) struct Beam {
    pub foot: (f32, f32),
    pub top: (f32, f32),
    pub width: [f32; 2],
    pub colour: Color,
    pub bright: f32,
    pub fades: bool,
}

/// How far toward white a line's core is: the hot middle of a lit rod.
const CORE_WHITE: u16 = 60;

/// `colour` a share `pct` of the way to white: a highlight on any ground.
pub(in crate::ui) fn whiter(colour: Color, pct: u16) -> Color {
    theme::blend(colour, Color::Rgb(255, 255, 255), pct)
}

fn alpha(a: f32) -> u8 {
    (a.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The slanted body `beam` has `times` its width, shaded by `shade` —
/// top to foot, or middle to sides when `round`.
fn rod(pen: &mut Pen, beam: &Beam, times: f32, shade: [Ink; 2], round: bool) {
    let (ht, hf) = (beam.width[1] * times / 2.0, beam.width[0] * times / 2.0);
    pen.shape(Shape::Slant {
        y: [beam.top.1, beam.foot.1],
        top: [beam.top.0 - ht, beam.top.0 + ht],
        bottom: [beam.foot.0 - hf, beam.foot.0 + hf],
        shade,
        round,
    });
}

/// `beam` as a lit rod.
pub(in crate::ui) fn draw(pen: &mut Pen, beam: &Beam, light: &Lighting) {
    let b = beam.bright * (1.0 + light.pulse);
    if b <= 0.0 || beam.foot.1 <= beam.top.1 {
        return;
    }
    let faint = if light.paper { 0.55 } else { 1.0 };
    // The core is hot on a dark ground and deep ink on paper, where a
    // whiter middle would read as a hollow line.
    let core = if light.paper { theme::lighten(beam.colour, 60) } else { whiter(beam.colour, CORE_WHITE) };
    let c = beam.colour;
    let ink = |colour: Color, a: f32| Ink::faded(colour, alpha(a));
    if beam.fades {
        // Lit at its foot and gone at its top, in layers that narrow: on a
        // dark ground a halo in two widening steps first.
        if !light.paper {
            rod(pen, beam, 5.0, [ink(c, 0.0), ink(c, 0.1 * b)], false);
            rod(pen, beam, 2.6, [ink(c, 0.0), ink(c, 0.2 * b)], false);
        }
        rod(pen, beam, 1.0, [ink(c, 0.0), ink(c, 0.85 * b * faint)], false);
        rod(pen, beam, 0.3, [ink(core, 0.0), ink(core, b * faint)], false);
    } else {
        // Lit all the way: a solid line on whole pixels, giving off the
        // glow a line does, then rounded — deeper at its sides — with a
        // white-hot core. Its soft light is laid by its caller, under what
        // it crosses.
        let hairs = beam.width[0] * 8.0;
        pen.shape(Shape::Line { at: [beam.foot.0, beam.top.1, beam.foot.0, beam.foot.1], width: hairs, ink: ink(c, b * faint) });
        rod(pen, beam, 1.0, [ink(c, 0.0), ink(theme::dim_color(c, 55), 0.6)], true);
        rod(pen, beam, 0.35, [ink(core, b * faint), ink(core, 0.0)], true);
    }
    if let Some(phase) = light.shimmer.filter(|_| !light.paper) {
        // The highlight travelling up, dimming as it nears the top of a
        // beam that fades there.
        let (x, y) = (beam.foot.0 + (beam.top.0 - beam.foot.0) * phase, beam.foot.1 + (beam.top.1 - beam.foot.1) * phase);
        let left = if beam.fades { 1.0 - phase } else { 1.0 };
        let reach = (beam.foot.1 - beam.top.1) * 0.05;
        let ink = Ink::faded(whiter(beam.colour, 70), alpha(0.45 * b * left));
        pen.shape(Shape::Glow { at: [x, y - reach, x, y + reach], soft: 4.0, ink });
    }
}

/// A pool of light on the floor where a beam or a line meets what it
/// lights, `bright` 0 to 1 and `w` cells across at `(x, y)`; a glint on a
/// light theme.
pub(in crate::ui) fn floor(pen: &mut Pen, (x, y): (f32, f32), w: f32, colour: Color, bright: f32, light: &Lighting) {
    if bright <= 0.0 {
        return;
    }
    let (strength, soft) = if light.paper { (0.2, 2.5) } else { (0.45, 6.0) };
    let ink = Ink::faded(colour, alpha(strength * bright));
    pen.shape(Shape::Glow { at: [x - w / 2.0, y - 0.08, x + w / 2.0, y + 0.08], soft, ink });
}
