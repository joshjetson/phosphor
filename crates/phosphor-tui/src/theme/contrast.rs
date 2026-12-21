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
        ("knob_lit", g.knob_lit), ("brace_end", g.brace_end), ("cursor_note", g.cursor_note),
        ("selected_note", g.selected_note),
    ].map(|(role, c)| (role.to_string(), c, p.bg, MARK)));
    all.push(("words on amber".into(), g.amber_ink, p.amber, TEXT));
    all.push(("a chance note held".into(), g.selected_note, g.selected_note_bg, MARK));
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

/// The colours the screen makes from the roles, measured in the
/// high-contrast themes: the glyph on a lit key, a faded label, the cursor
/// note on the piano roll's rows.
#[test]
fn high_contrast_derived_inks_read() {
    use super::{dim_color, key_ink, piano_black_bg, piano_white_bg, set_theme};
    let mut failures = Vec::new();
    for (index, name) in THEME_NAMES.iter().enumerate() {
        if !HIGH_CONTRAST.contains(name) {
            continue;
        }
        set_theme(index);
        let p = palette_at(index);
        let g = p.glow;
        let ink = key_ink();
        let mut check = |what: String, a: Color, b: Color, need: f64| {
            let ratio = contrast(a, b);
            if ratio < need {
                failures.push(format!("{name}: {what} {ratio:.2}:1 (needs {need})"));
            }
        };
        // A lit key is any of these, and its glyph is written in the ink.
        let lit = [("accent", g.accent), ("left_hand", g.left_hand), ("meter_lo", g.meter_lo),
                   ("off_beat", g.off_beat), ("beat", g.beat)];
        for (role, key) in lit {
            check(format!("ink on a lit {role} key"), ink, key, TEXT);
        }
        for (i, &tc) in p.track_colors.iter().enumerate() {
            check(format!("ink on a track {i} key"), ink, tc, TEXT);
            // A label faded to rest — a lane's name — still reads as a mark.
            check(format!("track {i} faded to 65%"), dim_color(tc, 65), p.bg, MARK);
        }
        for (rows, ground) in [("white-key", piano_white_bg()), ("black-key", piano_black_bg())] {
            check(format!("cursor note on a {rows} row"), g.cursor_note, ground, MARK);
        }
    }
    set_theme(0);
    assert!(failures.is_empty(), "a derived colour falls short:\n{}", failures.join("\n"));
}

/// On a light ground the black-key rows of the piano roll are still the
/// darker ones, as they are on a dark ground.
#[test]
fn black_key_rows_are_the_darker_on_every_ground() {
    use super::{piano_black_bg, piano_white_bg, set_theme};
    for (index, name) in THEME_NAMES.iter().enumerate() {
        set_theme(index);
        let (black, white) = (luminance(piano_black_bg()), luminance(piano_white_bg()));
        assert!(black < white, "{name}: black-key rows are not the darker");
    }
    set_theme(0);
}

/// Walking every theme, as the tests do, leaves the saved choice in the
/// config.json of whoever runs them exactly as it was.
#[test]
fn walking_the_themes_leaves_the_saved_theme_alone() {
    let saved = || phosphor_app::config::read("theme");
    let before = saved();
    for index in 0..THEME_COUNT {
        super::set_theme(index);
    }
    super::next_theme();
    super::set_theme(0);
    assert_eq!(saved(), before, "walking the themes rewrote the saved theme");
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
