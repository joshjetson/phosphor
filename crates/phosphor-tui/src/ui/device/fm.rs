//! The DX7's pictures. An FM voice has no filter to draw: what shapes its
//! tone is which operators modulate which — the algorithm — and how each
//! operator's envelope moves its level. So where a subtractive instrument
//! draws its filter the DX7 draws its algorithm, and where it draws an
//! envelope the DX7 draws all six of its operators' envelopes: the
//! carriers' are the loudness, the modulators' the brightness.

use phosphor_app::device::sections::Picture;
use phosphor_dsp::dx7;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::inst_pictures::Sound;
use crate::theme::{self, blend};
use crate::ui::kit::pictures as pic;
use crate::ui::kit::plot::{sample, Dots};

/// Draw `kind` of a DX7 voice.
pub(super) fn draw(buf: &mut Buffer, area: Rect, sound: Sound, kind: Picture, ink: Color, hot: bool) {
    let p = sound.params;
    match kind {
        Picture::FilterEnv | Picture::AmpEnv => envelopes(buf, area, p, ink, hot),
        Picture::Filter => {
            let a = dx7::algorithm_picture(dx7::algorithm_of(p));
            pic::algorithm(buf, area, a.carriers, a.modulates, a.feedback, None, ink);
        }
        Picture::Lfo => {
            let lfo = dx7::lfo_picture(p);
            let span = lfo.hold + lfo.fade + (3.0 / lfo.hz.max(0.05)).min(4.0);
            pic::wave(buf, area, &|x| lfo.level(x * span), if hot { theme::glow().accent } else { ink }, None);
        }
        // An FM voice has no wavetable and no plain oscillator: no page of
        // the DX7's asks for either.
        Picture::Table | Picture::Osc(_) => {}
    }
}

/// The six operators' envelopes on one time axis, held then let go: the
/// carriers in the instrument's colour, the modulators dimmer behind them.
fn envelopes(buf: &mut Buffer, area: Rect, params: &[f32], ink: Color, hot: bool) {
    if area.width < 4 || area.height == 0 {
        return;
    }
    let total = (0..6).map(|op| dx7::op_env_span(params, op)).fold(0.1f64, f64::max);
    // The key held for most of the drawing, so the sustains read, and let
    // go with room for the slowest release to be seen falling.
    let gate = total * 0.6;
    let span = gate + total * 0.4;
    let carriers = dx7::algorithm_picture(dx7::algorithm_of(params)).carriers;
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    let lit = if hot { theme::glow().accent } else { ink };
    for op in (0..6).filter(|&op| !carriers[op]).chain((0..6).filter(|&op| carriers[op])) {
        let ys = sample(dots.dw(), dots.dh(), &|x| Some(dx7::op_env_level(params, op, gate, x * span) * 0.92));
        let (style, strength) = if carriers[op] {
            (Style::default().fg(lit), 2)
        } else {
            (Style::default().fg(blend(theme::bg_val(), ink, 45)), 1)
        };
        dots.curve(&ys, style, strength);
    }
    dots.blit(buf, area.x, area.y);
    // In a window: the same six curves, smooth, the carriers' bodies shaded.
    crate::pixels::add(buf, area, crate::pixels::Takes::Plot, |pen| {
        use crate::pixels::Ink;
        use crate::ui::kit::pictures::smooth;
        smooth::plain_ground(pen, area);
        let at = smooth::span(area);
        for op in (0..6).filter(|&op| !carriers[op]).chain((0..6).filter(|&op| carriers[op])) {
            let level = |x: f64| Some(dx7::op_env_level(params, op, gate, x * span) * 0.92);
            if carriers[op] {
                pen.curve(at, 2.0, Ink::solid(lit), Some(smooth::body(lit, 45)), &level);
            } else {
                pen.curve(at, 1.5, Ink::solid(blend(theme::bg_val(), ink, 45)), None, &level);
            }
        }
    });
}

/// A DX7 picture's title words.
#[must_use]
pub(super) fn caption(sound: Sound, kind: Picture) -> String {
    match kind {
        Picture::FilterEnv | Picture::AmpEnv => "OPERATORS  carriers bright".into(),
        Picture::Filter => format!("ALGORITHM {}", dx7::algorithm_of(sound.params) + 1),
        Picture::Lfo => format!("LFO  {:.1} Hz", dx7::lfo_picture(sound.params).hz),
        Picture::Table | Picture::Osc(_) => String::new(),
    }
}
