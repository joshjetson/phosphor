//! Contrast as WCAG measures it, and the one move the derived colours make
//! with it: setting a colour's contrast against a ground while keeping its
//! hue.
//!
//! Every theme is held to the same three tiers (see `contrast.rs`): words
//! at [`TEXT`], marks a player has to see at [`MARK`], and decoration —
//! grid dots, the unlit part of a ring — at [`FAINT`], still told apart
//! from the ground.

use super::{tc_b, tc_g, tc_r};
use ratatui::style::Color;
use std::sync::OnceLock;

/// WCAG AA for words: 4.5:1.
pub(crate) const TEXT: f64 = 4.5;
/// WCAG AA for a mark that carries meaning — a border, a meter, a note.
/// Only the tests ask for it: no colour is derived at this tier.
#[cfg(test)]
pub(crate) const MARK: f64 = 3.0;
/// Decoration: subtle, but never lost in the ground. The wingman's soft
/// key is derived at this tier (`theme::wingman_tone`).
pub(crate) const FAINT: f64 = 1.5;

/// Every sRGB channel value in linear light, worked out once: the colours
/// derived here are drawn every frame, and a lookup is all they need.
fn linear_table() -> &'static [f64; 256] {
    static TABLE: OnceLock<[f64; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let v = i as f64 / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
    })
}

/// An sRGB channel in linear light.
fn linear(v: u8) -> f64 { linear_table()[usize::from(v)] }

/// Back to an sRGB channel: the nearest one at or above `v` in linear light
/// when rounding up, at or below it when rounding down. A binary search of
/// the table, since it climbs.
fn encode(v: f64, up: bool) -> u8 {
    let table = linear_table();
    let above = table.partition_point(|&l| l < v);
    let i = if up { above } else { table.partition_point(|&l| l <= v).saturating_sub(1) };
    i.min(255) as u8
}

/// WCAG relative luminance.
pub(crate) fn luminance(c: Color) -> f64 {
    0.2126 * linear(tc_r(c)) + 0.7152 * linear(tc_g(c)) + 0.0722 * linear(tc_b(c))
}

/// The WCAG contrast ratio of two colours, 1 to 21.
pub(crate) fn contrast(a: Color, b: Color) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// `c` with its contrast against `ground` set to `ratio`, on the side of
/// the ground it is already on: a colour lighter than the ground is scaled
/// toward black to fade and toward white to stand out, and the other way
/// round for one darker than it. The scaling is in linear light, so the hue
/// stays where it was. Rounded away from the ground, so the result never
/// reads under `ratio`.
pub(crate) fn at_contrast(c: Color, ground: Color, ratio: f64) -> Color {
    let (lc, lg) = (luminance(c), luminance(ground));
    let lighter = lc >= lg;
    let target = if lighter { ratio * (lg + 0.05) - 0.05 } else { (lg + 0.05) / ratio - 0.05 }.clamp(0.0, 1.0);
    let channel = |v: u8| {
        let v = linear(v);
        let moved = if target <= lc {
            if lc > 0.0 { v * target / lc } else { 0.0 }
        } else {
            1.0 - (1.0 - v) * (1.0 - target) / (1.0 - lc)
        };
        encode(moved, lighter)
    };
    Color::Rgb(channel(tc_r(c)), channel(tc_g(c)), channel(tc_b(c)))
}

/// `c`, darker than a light `ground`, brightened until it reads at `ratio`
/// on it — every channel scaled up together in linear light, so a deep
/// orange-red becomes a vivid one rather than the pink that lifting it
/// toward white would give. A channel that reaches full stops there, and
/// a colour already that faint is left as it is.
pub(crate) fn brightened_to(c: Color, ground: Color, ratio: f64) -> Color {
    let (lc, lg) = (luminance(c), luminance(ground));
    let target = ((lg + 0.05) / ratio - 0.05).clamp(0.0, 1.0);
    if lc <= 0.0 || target <= lc {
        return c;
    }
    let gain = target / lc;
    let channel = |v: u8| encode((linear(v) * gain).min(1.0), false);
    Color::Rgb(channel(tc_r(c)), channel(tc_g(c)), channel(tc_b(c)))
}

/// The contrast a colour reading `full` against its ground is faded to at
/// `pct` percent. Two stretches, both climbing, so neighbouring percentages
/// never meet: from 52.5% up the words stretch runs from AA at its foot to
/// `full` at 100%; under it the quiet stretch is 1 + pct/15, which reaches
/// AA where the words begin. A colour that never reached AA fades evenly
/// from 1:1 to what it has.
pub(crate) fn faded_contrast(pct: u16, full: f64) -> f64 {
    const WORDS_FROM: f64 = 52.5;
    let pct = f64::from(pct.min(100));
    if full <= TEXT {
        1.0 + (full - 1.0) * pct / 100.0
    } else if pct < WORDS_FROM {
        1.0 + pct / 15.0
    } else {
        TEXT + (full - TEXT) * (pct - WORDS_FROM) / (100.0 - WORDS_FROM)
    }
}

/// `faded`, a fade of `c`, unless it reads under `floor` on `ground`; then
/// `c` itself set to `floor`, so the fade stops on the floor with the hue
/// it started from.
pub(crate) fn no_fainter(c: Color, faded: Color, ground: Color, floor: f64) -> Color {
    if contrast(faded, ground) >= floor { faded } else { at_contrast(c, ground, floor) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The move lands on the ratio asked, from either side of the ground,
    /// fading or lifting, and keeps the colour's hue.
    #[test]
    fn at_contrast_lands_on_the_ratio() {
        let grounds = [Color::Rgb(11, 29, 40), Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255), Color::Rgb(46, 52, 64)];
        let inks = [Color::Rgb(56, 148, 142), Color::Rgb(255, 176, 0), Color::Rgb(40, 40, 40), Color::Rgb(200, 60, 60)];
        for ground in grounds {
            for ink in inks {
                for ratio in [1.5, 3.0, 4.5] {
                    let moved = at_contrast(ink, ground, ratio);
                    let got = contrast(moved, ground);
                    let end = if luminance(ink) >= luminance(ground) { Color::Rgb(255, 255, 255) } else { Color::Rgb(0, 0, 0) };
                    if ratio < contrast(end, ground) {
                        assert!(got >= ratio - 1e-9 && got < ratio + 0.25, "{ink:?} on {ground:?} to {ratio}: {got:.3}");
                    }
                }
            }
        }
        // A teal faded stays teal: green and blue above red.
        let Color::Rgb(r, g, b) = at_contrast(Color::Rgb(56, 148, 142), Color::Rgb(11, 29, 40), 3.0) else { unreachable!() };
        assert!(g > r && b > r, "teal lost its hue: {r},{g},{b}");
    }
}
