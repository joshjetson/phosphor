//! The beat lights and the big position: where in the bar the song is, at a
//! glance and from across the room.
//!
//! One light a beat, the downbeat in the theme's beat colour and the others
//! in its highlight. The light on the beat being played is brightest at the
//! moment it lands and dims across the beat; the ones behind it fade like
//! a phosphor trail. A compound meter (6/8, 9/8, 12/8) is counted the way a
//! player counts it, in dotted quarters — two, three or four lights — and a
//! bar of more than eight beats shows its beat as a number instead.

use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::pixels::{Ink, Shape, Takes};

use super::super::kit::led::{led, led_width};
use super::super::kit::put_char as put;
use crate::theme::{self, blend, lighten};

/// The most lights a bar is drawn with.
const MOST_LIGHTS: u8 = 8;

/// Where the song is in the bar, as the lights count it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pulse {
    /// How many lights the bar has, and which is lit (from zero).
    pub lights: u8,
    pub lit: u8,
    /// How far through the lit one the song is, 0..1.
    pub frac: f32,
}

/// The pulse at `tick`; `None` for a bar too long for lights.
#[must_use]
pub(super) fn pulse(map: &TempoMap, tick: i64) -> Option<Pulse> {
    let at = map.position(tick);
    let sig = at.sig;
    let beat_ticks = sig.beat_ticks().max(1);
    // Dotted quarters in a compound meter: three of its beats to a light.
    let per = if sig.den >= 8 && sig.num > 3 && sig.num.is_multiple_of(3) { 3 } else { 1 };
    let lights = sig.num / per;
    if lights > MOST_LIGHTS {
        return None;
    }
    let beat = at.beat.max(0) as u8;
    let into = i64::from(beat % per) * beat_ticks + at.tick_in_beat;
    Some(Pulse {
        lights,
        lit: (beat / per).min(lights.saturating_sub(1)),
        frac: (into as f32 / (i64::from(per) * beat_ticks) as f32).clamp(0.0, 1.0),
    })
}

/// How wide the lights are drawn: `cell` columns a light, one between.
#[must_use]
pub(super) fn lights_width(lights: u8, cell: u16) -> u16 {
    (u16::from(lights) * (cell + 1)).saturating_sub(1)
}

/// The lights, two rows tall when `rows` is 2 (a light is a square), one
/// otherwise. `playing` false leaves the lit one at rest.
pub(super) fn draw_lights(buf: &mut Buffer, x: u16, y: u16, rows: u16, cell: u16, p: Pulse, playing: bool) {
    let bg = theme::bg_val();
    for i in 0..p.lights {
        let c = light_colour(i, p, playing);
        let lx = x + u16::from(i) * (cell + 1);
        let style = Style::default().fg(c).bg(bg);
        for dx in 0..cell {
            if rows >= 2 {
                put(buf, lx + dx, y, '\u{2584}', style);
                put(buf, lx + dx, y + 1, '\u{2580}', style);
            } else {
                put(buf, lx + dx, y, '\u{2588}', style);
            }
        }
    }
    // In a window, each light a rounded lamp over the very cells the blocks
    // drew, in their colour; the one the beat is on glows brightest there.
    let (top, bottom) = if rows >= 2 { (f32::from(y) + 0.5, f32::from(y) + 1.5) } else { (f32::from(y), f32::from(y) + 1.0) };
    let area = Rect::new(x, y, lights_width(p.lights, cell), rows.max(1));
    crate::pixels::add(buf, area, Takes::Ink, |pen| {
        for i in 0..p.lights {
            let lx = f32::from(x + u16::from(i) * (cell + 1));
            let at = [lx, top, lx + f32::from(cell), bottom];
            pen.shape(Shape::Box { at, inset: 0.5, round: 2.0, hollow: 0.0, ink: Ink::solid(light_colour(i, p, playing)) });
        }
    });
    if playing {
        let lit = Rect::new(x + u16::from(p.lit) * (cell + 1), y, cell, rows.max(1));
        crate::pixels::light(lit, crate::pixels::HOT);
    }
}

/// Light `i`'s colour: the one the beat is on full at the hit and dimming
/// across the beat, the ones behind it fading like a phosphor trail, the
/// rest a step off the ground; at rest, the lit one a glimmer.
fn light_colour(i: u8, p: Pulse, playing: bool) -> Color {
    let bg = theme::bg_val();
    let on = if i == 0 { theme::glow().beat } else { theme::highlight_val() };
    if !playing {
        if i == p.lit { blend(bg, on, 35) } else { lighten(bg, 9) }
    } else if i == p.lit {
        // Full on the hit, down to a little over half by the next.
        blend(on, blend(bg, on, 55), (p.frac * 100.0) as u16)
    } else if i < p.lit {
        blend(bg, on, 40u16.saturating_sub(15 * u16::from(p.lit - i - 1)).max(12))
    } else {
        lighten(bg, 9)
    }
}

/// The position as the big display reads it: bar, beat and sixteenth —
/// `17.3.2` — in the song's own bars and beats.
#[must_use]
pub(in crate::ui) fn position_text(map: &TempoMap, tick: i64) -> String {
    let mut out = String::new();
    write_position(&mut out, map, tick);
    out
}

/// [`position_text`], written into `out`.
pub(in crate::ui) fn write_position(out: &mut impl std::fmt::Write, map: &TempoMap, tick: i64) {
    let at = map.position(tick);
    let sixteenth = at.tick_in_beat / (Transport::PPQ / 4).max(1);
    let _ = write!(out, "{}.{}.{}", at.bar + 1, at.beat + 1, sixteenth + 1);
}

/// The big display, two rows tall: the position, or a count-in counting
/// down in the record colour. Returns the width used.
pub(super) fn draw_display(buf: &mut Buffer, x: u16, y: u16, text: &str, counting: bool) -> u16 {
    let fg = if counting { theme::rec_active_val() } else { theme::highlight_val() };
    led(buf, x, y, text, fg)
}

/// How wide [`draw_display`] draws `text`.
#[must_use]
pub(super) fn display_width(text: &str) -> u16 {
    led_width(text)
}

/// The play state, as one word: what a glance at the top of the screen
/// most needs to know. `outside` is a punch armed with the playhead out of
/// its range — the pre-roll, or past the out — playing, not recording.
pub(super) fn state_word(playing: bool, recording: bool, counting: bool, struggling: bool, outside: bool) -> (&'static str, Style) {
    let bold = |c: Color| Style::default().fg(c).bg(theme::bg_val()).add_modifier(Modifier::BOLD);
    if struggling {
        // The audio thread missing its deadlines: playback is running slower
        // than the song with every number still right. Never hidden.
        ("\u{26A0}audio", bold(theme::rec_active_val()))
    } else if counting {
        ("\u{25CF} COUNT", bold(theme::rec_active_val()))
    } else if recording && playing && outside {
        ("\u{25B6} PUNCH", bold(theme::amber_val()))
    } else if recording {
        ("\u{25CF} REC", bold(theme::rec_active_val()))
    } else if playing {
        ("\u{25B6} PLAY", bold(theme::glow().meter_lo))
    } else {
        ("\u{25A0} STOP", Style::default().fg(theme::normal_val()).bg(theme::bg_val()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::tempo_map::{MeterPoint, Signature, TempoMap};

    const PPQ: i64 = Transport::PPQ;

    fn map(num: u8, den: u8) -> TempoMap {
        let sig = Signature::new(num, den).unwrap();
        TempoMap::new(TempoMap::default().tempos().to_vec(), vec![MeterPoint { tick: 0, sig }])
    }

    /// Four lights in 4/4; the third lit halfway through the third beat.
    #[test]
    fn four_four_is_four_lights() {
        let p = pulse(&map(4, 4), 2 * PPQ + PPQ / 2).unwrap();
        assert_eq!((p.lights, p.lit), (4, 2));
        assert!((p.frac - 0.5).abs() < 1e-6);
    }

    /// A 6/8 is felt in two: two lights, the second lit from the fourth
    /// eighth on; a 7/8 counts its seven; thirteen beats are a number.
    #[test]
    fn compound_meters_count_in_dotted_quarters() {
        let six = map(6, 8);
        let p = pulse(&six, 3 * PPQ / 2).unwrap();
        assert_eq!((p.lights, p.lit), (2, 1));
        assert_eq!(pulse(&map(7, 8), 0).unwrap().lights, 7);
        assert_eq!(pulse(&map(12, 8), 0).unwrap().lights, 4);
        assert!(pulse(&map(13, 16), 0).is_none());
    }

    /// The display reads bar, beat and sixteenth from one.
    #[test]
    fn the_display_reads_bar_beat_sixteenth() {
        let m = map(4, 4);
        assert_eq!(position_text(&m, 0), "1.1.1");
        assert_eq!(position_text(&m, 16 * PPQ + 2 * PPQ + PPQ / 4), "5.3.2");
    }

    /// Lights fit their width, and drawing past the edge clips.
    #[test]
    fn the_lights_fit_their_width() {
        assert_eq!(lights_width(4, 2), 11);
        assert_eq!(lights_width(0, 2), 0);
        let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 5, 1));
        draw_lights(&mut buf, 0, 0, 2, 2, Pulse { lights: 8, lit: 3, frac: 0.2 }, true);
    }
}
