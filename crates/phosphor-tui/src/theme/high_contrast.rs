//! The high-contrast themes: vim's Koehler, and a dark and a light theme
//! built for reading first.
//!
//! All three are held to WCAG AA by the contrast test: every colour that
//! writes words is at least 4.5:1 on the ground, every mark (a border, a
//! meter, a knob ring) at least 3:1. See `contrast.rs`.

use super::{Glow, Palette};
use ratatui::style::Color;

// ── Koehler ──
//
// Vim's koehler colorscheme: white on black, its syntax colours bright
// primaries — the comment blue, constant pink, identifier cyan, statement
// yellow, preproc magenta, type green and special orange it is known by.

const KOEHLER_TRACKS: [Color; 8] = [
    Color::Rgb(64, 255, 255),  // identifier cyan
    Color::Rgb(96, 255, 96),   // type green
    Color::Rgb(255, 255, 96),  // statement yellow
    Color::Rgb(255, 128, 255), // preproc magenta
    Color::Rgb(128, 160, 255), // comment blue
    Color::Rgb(255, 160, 160), // constant pink
    Color::Rgb(255, 165, 0),   // special orange
    Color::Rgb(0, 205, 205),   // folded cyan
];

const KOEHLER_GLOW: Glow = Glow {
    accent: Color::Rgb(255, 255, 96),
    beat: Color::Rgb(255, 255, 0),
    meter_lo: Color::Rgb(96, 255, 96),
    meter_mid: Color::Rgb(255, 255, 96),
    meter_hot: Color::Rgb(255, 165, 0),
    clip: Color::Rgb(255, 0, 0),
    peak: Color::Rgb(255, 255, 255),
    knob_lit: Color::Rgb(255, 255, 96),
    knob_unlit: Color::Rgb(68, 68, 68),
    flash: Color::Rgb(0, 205, 205),
    flash_ink: Color::Rgb(255, 255, 255),
    minimap_pct: 34,
    left_hand: Color::Rgb(128, 160, 255),
    off_beat: Color::Rgb(255, 128, 255),
    // The scheme's cursor green.
    playhead: Color::Rgb(0, 255, 0),
    solo: Color::Rgb(96, 255, 96),
    brace: Color::Rgb(96, 255, 96),
    brace_end: Color::Rgb(255, 96, 96),
    cursor_note: Color::Rgb(255, 255, 255),
    selected_note: Color::Rgb(255, 255, 96),
    // The scheme's Visual grey.
    selected_note_bg: Color::Rgb(102, 102, 102),
    amber_ink: Color::Rgb(0, 0, 0),
};

pub(super) const KOEHLER: Palette = Palette {
    bg: Color::Rgb(0, 0, 0),
    border: Color::Rgb(102, 102, 102),
    dim: Color::Rgb(135, 135, 135),
    muted: Color::Rgb(160, 160, 160),
    quiet: Color::Rgb(185, 185, 185),
    normal: Color::Rgb(220, 220, 220),
    bright: Color::Rgb(240, 240, 240),
    highlight: Color::Rgb(255, 255, 255),
    amber: Color::Rgb(255, 165, 0),
    amber_bright: Color::Rgb(255, 255, 96),
    rec_dim: Color::Rgb(180, 100, 100),
    rec_active: Color::Rgb(255, 0, 0),
    track_colors: &KOEHLER_TRACKS,
    btn_active_bg: Color::Rgb(34, 34, 34),
    btn_focused_bg: Color::Rgb(68, 68, 68),
    btn_default_fg: Color::Rgb(185, 185, 185),
    btn_default_bg: Color::Rgb(0, 0, 0),
    glow: &KOEHLER_GLOW,
};

// ── Contrast Dark ──
//
// Pure black, white words, and saturated colours chosen to read before they
// please: every one of them clears AA with room to spare.

const CONTRAST_DARK_TRACKS: [Color; 8] = [
    Color::Rgb(0, 230, 255),   // cyan
    Color::Rgb(170, 255, 0),   // lime
    Color::Rgb(255, 150, 0),   // orange
    Color::Rgb(90, 150, 255),  // blue
    Color::Rgb(255, 90, 255),  // magenta
    Color::Rgb(0, 230, 120),   // green
    Color::Rgb(255, 110, 110), // coral
    Color::Rgb(180, 130, 255), // violet
];

const CONTRAST_DARK_GLOW: Glow = Glow {
    accent: Color::Rgb(255, 200, 0),
    beat: Color::Rgb(255, 220, 0),
    meter_lo: Color::Rgb(0, 230, 80),
    meter_mid: Color::Rgb(255, 230, 0),
    meter_hot: Color::Rgb(255, 120, 0),
    clip: Color::Rgb(255, 40, 40),
    peak: Color::Rgb(255, 255, 255),
    knob_lit: Color::Rgb(255, 200, 0),
    knob_unlit: Color::Rgb(70, 70, 70),
    flash: Color::Rgb(200, 140, 0),
    flash_ink: Color::Rgb(255, 255, 255),
    minimap_pct: 40,
    left_hand: Color::Rgb(60, 170, 255),
    off_beat: Color::Rgb(230, 110, 255),
    // The running light is the brightest thing there is: white.
    playhead: Color::Rgb(255, 255, 255),
    solo: Color::Rgb(0, 230, 0),
    brace: Color::Rgb(0, 255, 120),
    brace_end: Color::Rgb(255, 90, 90),
    cursor_note: Color::Rgb(255, 255, 255),
    selected_note: Color::Rgb(255, 230, 80),
    selected_note_bg: Color::Rgb(76, 57, 0),
    amber_ink: Color::Rgb(0, 0, 0),
};

pub(super) const CONTRAST_DARK: Palette = Palette {
    bg: Color::Rgb(0, 0, 0),
    border: Color::Rgb(110, 110, 110),
    dim: Color::Rgb(135, 135, 135),
    muted: Color::Rgb(160, 160, 160),
    quiet: Color::Rgb(185, 185, 185),
    normal: Color::Rgb(215, 215, 215),
    bright: Color::Rgb(240, 240, 240),
    highlight: Color::Rgb(255, 255, 255),
    amber: Color::Rgb(255, 190, 0),
    amber_bright: Color::Rgb(255, 230, 80),
    rec_dim: Color::Rgb(180, 100, 100),
    rec_active: Color::Rgb(255, 60, 60),
    track_colors: &CONTRAST_DARK_TRACKS,
    btn_active_bg: Color::Rgb(30, 30, 30),
    btn_focused_bg: Color::Rgb(60, 60, 60),
    btn_default_fg: Color::Rgb(185, 185, 185),
    btn_default_bg: Color::Rgb(0, 0, 0),
    glow: &CONTRAST_DARK_GLOW,
};

// ── Contrast Light ──
//
// The same on white: black words, and deep colours, since a pale one
// vanishes on a white ground. The greys run the other way — `highlight` is
// the darkest — because on white the strongest ink is black.

const CONTRAST_LIGHT_TRACKS: [Color; 8] = [
    Color::Rgb(0, 98, 153),   // blue
    Color::Rgb(0, 120, 40),   // green
    Color::Rgb(158, 71, 0),   // orange
    Color::Rgb(40, 70, 200),  // indigo
    Color::Rgb(170, 0, 150),  // magenta
    Color::Rgb(0, 108, 98),   // teal
    Color::Rgb(190, 30, 50),  // crimson
    Color::Rgb(110, 60, 190), // violet
];

const CONTRAST_LIGHT_GLOW: Glow = Glow {
    accent: Color::Rgb(175, 75, 0),
    beat: Color::Rgb(190, 90, 0),
    meter_lo: Color::Rgb(0, 128, 40),
    meter_mid: Color::Rgb(150, 110, 0),
    meter_hot: Color::Rgb(205, 40, 0),
    clip: Color::Rgb(220, 0, 0),
    peak: Color::Rgb(20, 20, 20),
    knob_lit: Color::Rgb(175, 75, 0),
    knob_unlit: Color::Rgb(200, 200, 200),
    flash: Color::Rgb(255, 200, 0),
    flash_ink: Color::Rgb(0, 0, 0),
    minimap_pct: 30,
    left_hand: Color::Rgb(0, 85, 210),
    off_beat: Color::Rgb(150, 0, 170),
    // The running light is the strongest thing there is: black.
    playhead: Color::Rgb(0, 0, 0),
    solo: Color::Rgb(0, 125, 0),
    brace: Color::Rgb(0, 130, 60),
    brace_end: Color::Rgb(200, 0, 0),
    cursor_note: Color::Rgb(0, 0, 0),
    selected_note: Color::Rgb(130, 60, 0),
    selected_note_bg: Color::Rgb(229, 204, 178),
    amber_ink: Color::Rgb(255, 255, 255),
};

pub(super) const CONTRAST_LIGHT: Palette = Palette {
    bg: Color::Rgb(255, 255, 255),
    border: Color::Rgb(130, 130, 130),
    dim: Color::Rgb(105, 105, 105),
    muted: Color::Rgb(85, 85, 85),
    quiet: Color::Rgb(65, 65, 65),
    normal: Color::Rgb(40, 40, 40),
    bright: Color::Rgb(20, 20, 20),
    highlight: Color::Rgb(0, 0, 0),
    amber: Color::Rgb(170, 85, 0),
    amber_bright: Color::Rgb(130, 60, 0),
    rec_dim: Color::Rgb(153, 101, 100),
    rec_active: Color::Rgb(200, 0, 0),
    track_colors: &CONTRAST_LIGHT_TRACKS,
    btn_active_bg: Color::Rgb(235, 235, 235),
    btn_focused_bg: Color::Rgb(215, 215, 215),
    btn_default_fg: Color::Rgb(65, 65, 65),
    btn_default_bg: Color::Rgb(245, 245, 245),
    glow: &CONTRAST_LIGHT_GLOW,
};
