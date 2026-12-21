//! WCAG contrast, measured: the arithmetic the theme tests share, and the
//! accessibility check every theme is measured by.
//!
//! The high-contrast themes are held to AA: 4.5:1 for every colour that
//! writes words, 3:1 for every mark. The others are measured too, and what
//! they fall short on is printed (`cargo test -- --nocapture`), not failed:
//! they are the looks players chose, and they keep them.

use super::{blend, palette_at, tc_b, tc_g, tc_r, Palette, THEME_COUNT, THEME_NAMES};
use ratatui::style::Color;

/// WCAG relative luminance.
fn luminance(c: Color) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.039_28 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(tc_r(c)) + 0.7152 * lin(tc_g(c)) + 0.0722 * lin(tc_b(c))
}

/// The WCAG contrast ratio of two colours, 1 to 21.
pub(super) fn contrast(a: Color, b: Color) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The themes made to be read first.
const HIGH_CONTRAST: [&str; 3] = ["Koehler", "Contrast Dark", "Contrast Light"];

const TEXT: f64 = 4.5;
const MARK: f64 = 3.0;

/// Every pairing in a theme that has to read, with the ratio it needs:
/// (what, ink, ground, needed).
fn pairings(p: &Palette) -> Vec<(String, Color, Color, f64)> {
    let g = p.glow;
    let mut all: Vec<(String, Color, Color, f64)> = [
        ("dim", p.dim), ("muted", p.muted), ("quiet", p.quiet), ("normal", p.normal),
        ("bright", p.bright), ("highlight", p.highlight), ("amber", p.amber),
        ("amber_bright", p.amber_bright), ("rec_active", p.rec_active),
        // `● rec` is written in it while nothing records.
        ("rec_dim", p.rec_dim), ("accent", g.accent),
        ("left_hand", g.left_hand), ("off_beat", g.off_beat), ("playhead", g.playhead),
        ("solo", g.solo), ("brace", g.brace),
    ]
    .into_iter()
    .map(|(role, c)| (role.to_string(), c, p.bg, TEXT))
    .collect();
    all.extend(p.track_colors.iter().enumerate().map(|(i, &c)| (format!("track {i}"), c, p.bg, TEXT)));
    all.extend([
        ("border", p.border), ("beat", g.beat), ("meter_lo", g.meter_lo),
        ("meter_mid", g.meter_mid), ("meter_hot", g.meter_hot), ("clip", g.clip), ("peak", g.peak),
        ("knob_lit", g.knob_lit),
    ].map(|(role, c)| (role.to_string(), c, p.bg, MARK)));
    // Words on the grounds that are not the background: a resting button,
    // a focused one, and a selection.
    all.push(("button".into(), p.btn_default_fg, p.btn_default_bg, TEXT));
    all.push(("focused button".into(), p.normal, p.btn_focused_bg, TEXT));
    all.push(("text on a selection".into(), p.normal, blend(p.bg, p.amber, 30), TEXT));
    all
}

/// The high-contrast themes meet AA everywhere; every theme's shortfalls
/// are printed for the record.
#[test]
fn high_contrast_themes_meet_wcag_aa() {
    let mut failures = Vec::new();
    for (index, name) in THEME_NAMES.iter().enumerate().take(THEME_COUNT) {
        let short: Vec<String> = pairings(palette_at(index))
            .into_iter()
            .filter_map(|(what, ink, ground, need)| {
                let ratio = contrast(ink, ground);
                (ratio < need).then(|| format!("{what} {ratio:.2}:1 (needs {need})"))
            })
            .collect();
        println!("{name}: {}", if short.is_empty() { "meets AA".to_string() } else { short.join(", ") });
        if HIGH_CONTRAST.contains(name) && !short.is_empty() {
            failures.push(format!("{name}: {}", short.join(", ")));
        }
    }
    assert!(failures.is_empty(), "a high-contrast theme falls short of AA:\n{}", failures.join("\n"));
}

/// Words get stronger up the ladder in every high-contrast theme — a label
/// at rest never outshines one that is on.
#[test]
fn high_contrast_greys_climb() {
    for (index, name) in THEME_NAMES.iter().enumerate() {
        if !HIGH_CONTRAST.contains(name) {
            continue;
        }
        let p = palette_at(index);
        let ladder = [p.dim, p.muted, p.quiet, p.normal, p.bright, p.highlight].map(|c| contrast(c, p.bg));
        assert!(ladder.windows(2).all(|w| w[0] < w[1]), "{name}: the greys do not climb: {ladder:?}");
    }
}
