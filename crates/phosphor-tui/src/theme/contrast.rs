//! The accessibility check every theme is held to: WCAG AA, measured.
//!
//! In all fifteen themes every colour that writes words reads at 4.5:1 on
//! what it is drawn on, every mark a player has to see — a border, a meter,
//! a note, a track's colour — at 3:1, and decoration — grid dots, the unlit
//! part of a knob ring — at 1.5:1, told apart from the ground. The
//! arithmetic is `legible.rs`'s, the same the derived colours are made
//! with.

use super::legible::{contrast, luminance, FAINT, MARK, TEXT};
use super::{palette_at, set_theme, Palette, THEME_COUNT, THEME_NAMES};
use ratatui::style::Color;

/// Every pairing in the active theme that has to read, with the ratio it
/// needs: (what, ink, ground, needed). The derived grounds — the overlay,
/// a selection, a cursor row, a clip's fill — are the active theme's, so
/// the caller sets the theme first.
fn pairings(p: &Palette) -> Vec<(String, Color, Color, f64)> {
    use super::{
        btn_style, clip_tint, col_highlight_bg, col_row_bg, dim_color, grid_dot, grid_major, grid_minor, key_ink,
        overlay_bg, piano_black_bg, piano_cursor_bg, piano_white_bg, selection_bg, selection_cursor_bg,
        solo_focused_bg, transport_hi_bg,
    };
    let g = p.glow;
    let mut all: Vec<(String, Color, Color, f64)> = Vec::new();
    let mut add = |what: String, ink: Color, ground: Color, need: f64| all.push((what, ink, ground, need));

    // Words on the background, and on the overlay a card or menu is drawn
    // on. `rec_dim` writes the idle `● rec`.
    let words = [
        ("dim", p.dim), ("muted", p.muted), ("quiet", p.quiet), ("normal", p.normal), ("bright", p.bright),
        ("highlight", p.highlight), ("amber", p.amber), ("amber_bright", p.amber_bright),
        ("rec_active", p.rec_active), ("rec_dim", p.rec_dim), ("accent", g.accent), ("left_hand", g.left_hand),
        ("off_beat", g.off_beat), ("playhead", g.playhead), ("solo", g.solo), ("brace", g.brace),
    ];
    let tracks = p.track_colors.iter().enumerate().map(|(i, &c)| (format!("track {i}"), c));
    for (role, c) in words.into_iter().map(|(r, c)| (r.to_string(), c)).chain(tracks) {
        add(role.clone(), c, p.bg, TEXT);
        add(format!("{role} on the overlay"), c, overlay_bg(), TEXT);
    }
    // Marks on the background.
    for (role, c) in [
        ("border", p.border), ("beat", g.beat), ("meter_lo", g.meter_lo), ("meter_mid", g.meter_mid),
        ("meter_hot", g.meter_hot), ("clip", g.clip), ("peak", g.peak), ("knob_lit", g.knob_lit),
        ("brace_end", g.brace_end), ("cursor_note", g.cursor_note), ("selected_note", g.selected_note),
    ] {
        add(role.to_string(), c, p.bg, MARK);
    }
    // Words on the grounds that are not the background.
    add("words on amber".into(), g.amber_ink, p.amber, TEXT);
    add("a resting button".into(), p.btn_default_fg, p.btn_default_bg, TEXT);
    add("a focused button".into(), p.normal, p.btn_focused_bg, TEXT);
    add("a lit solo".into(), g.solo, solo_focused_bg(), TEXT);
    for (ground, bg) in [("a selection", selection_bg()), ("the selection under the cursor", selection_cursor_bg())] {
        add(format!("normal on {ground}"), p.normal, bg, TEXT);
        add(format!("bright on {ground}"), p.bright, bg, TEXT);
    }
    for (ground, bg) in [("the cursor row", piano_cursor_bg()), ("the cursor column", col_highlight_bg()),
                         ("the cursor cell", col_row_bg()), ("the transport's lit field", transport_hi_bg())] {
        add(format!("normal on {ground}"), p.normal, bg, TEXT);
    }
    add("the cursor's key name".into(), p.amber_bright, piano_cursor_bg(), TEXT);
    // A clip's label on its own fill, and the focused clip's.
    for (i, &tc) in p.track_colors.iter().enumerate() {
        add(format!("track {i}'s clip label"), tc, clip_tint(tc, 13), TEXT);
        add(format!("the focused clip label on track {i}"), p.amber_bright, clip_tint(tc, 26), TEXT);
        // An active track button, at rest and focused.
        let on = btn_style(true, false, tc);
        add(format!("track {i}'s lit button"), on.fg.unwrap_or(tc), on.bg.unwrap_or(p.bg), TEXT);
        let on = btn_style(true, true, tc);
        add(format!("track {i}'s lit focused button"), on.fg.unwrap_or(tc), on.bg.unwrap_or(p.bg), TEXT);
        // Its notes inside a selection.
        add(format!("track {i}'s notes in a selection"), tc, selection_cursor_bg(), MARK);
    }
    // The glyph on a lit key: any of these, and any track colour.
    let ink = key_ink();
    for (role, key) in [("accent", g.accent), ("left_hand", g.left_hand), ("meter_lo", g.meter_lo),
                        ("off_beat", g.off_beat), ("beat", g.beat)] {
        add(format!("ink on a lit {role} key"), ink, key, TEXT);
    }
    for (i, &tc) in p.track_colors.iter().enumerate() {
        add(format!("ink on a track {i} key"), ink, tc, TEXT);
    }
    // The Tonnetz. Words on every field the lattice paints — the key and
    // move on a reached triangle, the chord's name, a note at a corner —
    // and the trail's path, every step, oldest too, a mark on the quiet
    // tiling it crosses. The rest of the panel: the chord's big letters
    // resting, and the voicing's lit keys among the ivory.
    use super::{ink_on, lattice_chord, lattice_partner, lattice_reach, lattice_rest, lattice_step, lattice_trail, lighten};
    let mut fields = vec![
        ("rest up", lattice_rest(true)),
        ("rest down", lattice_rest(false)),
        ("a flip, down", lattice_reach(true)),
        ("a flip, up", lighten(lattice_reach(true), 6)),
        ("a slide, down", lattice_reach(false)),
        ("a slide, up", lighten(lattice_reach(false), 6)),
        ("the chord sounding", lattice_chord(true)),
        ("the chord resting", lattice_chord(false)),
        ("the seventh's partner", lattice_partner()),
        ("a triangle pointed at", lighten(lattice_rest(true), 14)),
    ];
    let len = phosphor_core::midi_fx::tonnetz::walk::MAX_TRAIL;
    for (i, &tc) in p.track_colors.iter().enumerate() {
        for age in 0..len {
            fields.push(("a trail step", lighten(lattice_step(tc, age, len), 6)));
            fields.push(("a trail step", lattice_step(tc, age, len)));
            for (field, ground) in [("rest up", lattice_rest(true)), ("rest down", lattice_rest(false))] {
                add(format!("tonnetz path step {age} of track {i} on {field}"), lattice_trail(tc, age, len), ground, MARK);
            }
        }
    }
    for (field, ground) in fields {
        add(format!("tonnetz words on {field}"), ink_on(ground), ground, TEXT);
    }
    for (field, ground) in [("rest up", lattice_rest(true)), ("rest down", lattice_rest(false))] {
        add(format!("a tonnetz note on {field}"), p.normal, ground, TEXT);
        add(format!("a tonnetz near note on {field}"), p.bright, ground, TEXT);
    }
    add("the tonnetz chord's big letters resting".into(), super::dim_color(g.accent, 60), p.bg, MARK);
    add("a tonnetz voicing key moved among the white keys".into(), g.accent, super::piano_white_bg(), MARK);
    add("the tonnetz bass key among the white keys".into(), g.left_hand, super::piano_white_bg(), MARK);
    // A key the wingman lights on the roll, on either row, and its name.
    for (rows, ground) in [("white-key", piano_white_bg()), ("black-key", piano_black_bg())] {
        add(format!("a wingman key on a {rows} row"), super::wingman_key(), ground, MARK);
    }
    add("a wingman key's name".into(), ink_on(super::wingman_key()), super::wingman_key(), TEXT);
    // Its soft keys — the chord's notes an octave away — seen on both rows,
    // on the panel keyboard's ivory and beside a bright key, in every
    // theme: Paper and Manila once fell to about 1.1:1.
    let tone = super::wingman_tone();
    for (on, ground) in
        [("white-key row", piano_white_bg()), ("black-key row", piano_black_bg()), ("ivory key", super::key_ivory()), ("bright wingman key", super::wingman_key())]
    {
        add(format!("a wingman soft key against a {on}"), tone, ground, FAINT);
    }
    add("a wingman soft key's name".into(), ink_on(tone), tone, TEXT);
    for (i, &tc) in p.track_colors.iter().enumerate() {
        add(format!("a tonnetz voicing key held in track {i}'s colour"), tc, super::piano_white_bg(), MARK);
    }
    // The grand keyboard's octave names — on its ivory (the chordulator's,
    // the practice room's), on the dark rest the Tonnetz pads' keyboard
    // keeps so its lit keys stand out, and on a lit key.
    let ivory = super::key_ivory();
    add("an octave's name on an ivory key".into(), super::key_label_on(ivory), ivory, MARK);
    let rest = super::piano_white_bg();
    add("an octave's name on a resting key".into(), super::key_label_on(rest), rest, MARK);
    add("an octave's name on a lit key".into(), super::key_label_on(g.accent), g.accent, MARK);
    // Marks on their own grounds.
    // (The note under the edit cursor is a solid block in `cursor_note`, so
    // it is measured on the rows below, not on the amber it covers.)
    add("a chance note held".into(), g.selected_note, g.selected_note_bg, MARK);
    for (rows, ground) in [("white-key", piano_white_bg()), ("black-key", piano_black_bg())] {
        add(format!("cursor note on a {rows} row"), g.cursor_note, ground, MARK);
        // The grid is decoration, but never lost.
        for (line, c) in [("bar line", grid_major()), ("beat line", grid_minor()), ("grid dot", grid_dot())] {
            add(format!("{line} on a {rows} row"), c, ground, FAINT);
        }
    }
    add("the unlit knob travel".into(), g.knob_unlit, p.bg, FAINT);
    // The deliberate fades, at their tiers: a label at rest (a lane's name,
    // a device, a strip's letter) is still words; a muted track's name is a
    // quieter 3:1; a muted track's spine is decoration.
    for (i, &tc) in p.track_colors.iter().enumerate() {
        for pct in [55, 60, 65, 70, 75, 80, 85, 90] {
            add(format!("track {i} faded to {pct}%"), dim_color(tc, pct), p.bg, TEXT);
        }
        for pct in [30, 35, 40, 45] {
            add(format!("track {i} faded to {pct}%"), dim_color(tc, pct), p.bg, MARK);
        }
        add(format!("track {i} faded to 15%"), dim_color(tc, 15), p.bg, FAINT);
        add(format!("track {i}'s ghost notes"), dim_color(tc, 20), p.bg, FAINT);
        // A muted track's clip label, on that clip's halved fill.
        add(format!("track {i}'s muted clip label"), dim_color(tc, 40), clip_tint(tc, 6), MARK);
    }
    all
}

/// Every theme meets AA everywhere a player reads.
#[test]
fn every_theme_meets_wcag_aa() {
    let mut failures = Vec::new();
    for (index, name) in THEME_NAMES.iter().enumerate().take(THEME_COUNT) {
        set_theme(index);
        for (what, ink, ground, need) in pairings(palette_at(index)) {
            let ratio = contrast(ink, ground);
            if ratio < need {
                failures.push(format!("{name}: {what} {ratio:.2}:1 (needs {need})"));
            }
        }
    }
    set_theme(0);
    assert!(failures.is_empty(), "a theme falls short of AA:\n{}", failures.join("\n"));
}

/// On a light ground the black-key rows of the piano roll are still the
/// darker ones, as they are on a dark ground.
#[test]
fn black_key_rows_are_the_darker_on_every_ground() {
    use super::{piano_black_bg, piano_white_bg};
    for (index, name) in THEME_NAMES.iter().enumerate() {
        set_theme(index);
        let (black, white) = (luminance(piano_black_bg()), luminance(piano_white_bg()));
        assert!(black < white, "{name}: black-key rows are not the darker");
    }
    set_theme(0);
}

/// A fade is a scale, not a clamp: every percentage the screen uses, and
/// the velocity steps a piano roll draws its notes at, reads stronger than
/// the one below it, in every theme and for every track colour — so a
/// soft note never looks the same as a louder one, nor a lane's edge as
/// its ink.
#[test]
fn neighbouring_fades_stay_apart() {
    use super::dim_color;
    // Every percentage drawn, and apart from them the piano roll's velocity
    // brightness (45 + velocity × 55 / 127) in steps of eight velocities.
    let drawn: Vec<u16> = vec![15, 20, 30, 35, 40, 45, 55, 60, 65, 70, 75, 80, 85, 90, 100];
    let velocity: Vec<u16> = (0..=127u16).step_by(8).chain([127]).map(|v| 45 + v * 55 / 127).collect();
    let mut failures = Vec::new();
    for (index, name) in THEME_NAMES.iter().enumerate() {
        set_theme(index);
        let p = palette_at(index);
        for (i, &tc) in p.track_colors.iter().enumerate() {
            for steps in [&drawn, &velocity] {
                let ratios: Vec<f64> = steps.iter().map(|&pct| contrast(dim_color(tc, pct), p.bg)).collect();
                for (w, pcts) in ratios.windows(2).zip(steps.windows(2)) {
                    if w[1] <= w[0] {
                        failures.push(format!("{name}: track {i} at {}% and {}% read the same ({:.3}, {:.3})",
                                              pcts[0], pcts[1], w[0], w[1]));
                    }
                }
            }
        }
    }
    set_theme(0);
    assert!(failures.is_empty(), "fades that meet:\n{}", failures.join("\n"));
}

/// Words get stronger up the ladder in every theme — a label at rest never
/// outshines one that is on.
#[test]
fn the_greys_climb_in_every_theme() {
    for (index, name) in THEME_NAMES.iter().enumerate() {
        let p = palette_at(index);
        let ladder = [p.dim, p.muted, p.quiet, p.normal, p.bright, p.highlight].map(|c| contrast(c, p.bg));
        assert!(ladder.windows(2).all(|w| w[0] < w[1]), "{name}: the greys do not climb: {ladder:?}");
    }
}

/// Lifting the dark colours to read did not merge them: in every theme the
/// eight track colours stay apart, the record light is a red that is plainly
/// brighter while it records, and the selection is a tint of its own.
#[test]
fn distinctions_survive() {
    // OKLab, scaled so 1 is about the smallest step an eye sees.
    fn oklab(c: Color) -> [f64; 3] {
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        let Color::Rgb(r, g, b) = c else { return [0.0; 3] };
        let (r, g, b) = (lin(r), lin(g), lin(b));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        [
            100.0 * (0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s),
            100.0 * (1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s),
            100.0 * (0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s),
        ]
    }
    let distance = |a: Color, b: Color| {
        let (a, b) = (oklab(a), oklab(b));
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    for (index, name) in THEME_NAMES.iter().enumerate() {
        set_theme(index);
        let p = palette_at(index);
        let t = p.track_colors;
        for i in 0..t.len() {
            for j in i + 1..t.len() {
                let d = distance(t[i], t[j]);
                assert!(d >= 3.5, "{name}: tracks {i} and {j} are {d:.1} apart");
            }
        }
        let Color::Rgb(r, g, b) = p.rec_active else { panic!("{name}: rec_active is not a colour") };
        assert!(r > g.saturating_add(60) && r > b.saturating_add(60), "{name}: rec_active is not a red");
        assert!(contrast(p.rec_active, p.bg) > contrast(p.rec_dim, p.bg), "{name}: recording is not the brighter red");
        assert!(distance(p.rec_active, p.rec_dim) >= 8.0, "{name}: the record light looks the same on and off");
        let sel = super::selection_bg();
        assert!(contrast(sel, p.bg) > 1.3 && distance(sel, p.bg) >= 5.0, "{name}: a selection is lost in the ground");
    }
    set_theme(0);
}
