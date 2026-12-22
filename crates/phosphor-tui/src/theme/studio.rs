//! Themes drawn from the rooms music is made in: SynthWave's neon, a
//! vintage console and an oscilloscope.
//!
//! Each was laid out against the screens it has to light — the two decks
//! and the cue, the meters, the knob rings, the piano roll and step grid,
//! the clips, the selection, the hint bar's keys and the record red — so
//! that every role is its own colour and reads on the ground.

use super::{Glow, Palette};
use ratatui::style::Color;

// ── SynthWave ──
//
// After SynthWave '84: neon pink, cyan, yellow and orange over a deep
// purple ground. Terminals cannot glow, so the lit things are the ones the
// app already draws in bold.

const SYNTHWAVE_TRACKS: [Color; 8] = [
    Color::Rgb(54, 249, 246),  // cyan
    Color::Rgb(255, 126, 219), // pink
    Color::Rgb(254, 222, 93),  // yellow
    Color::Rgb(114, 241, 184), // mint
    Color::Rgb(255, 139, 57),  // orange
    Color::Rgb(184, 147, 236), // lavender
    Color::Rgb(249, 126, 114), // coral
    Color::Rgb(125, 154, 255), // blue
];

const SYNTHWAVE_GLOW: Glow = Glow {
    accent: Color::Rgb(255, 126, 219),
    beat: Color::Rgb(254, 222, 93),
    meter_lo: Color::Rgb(114, 241, 184),
    meter_mid: Color::Rgb(254, 222, 93),
    meter_hot: Color::Rgb(255, 139, 57),
    clip: Color::Rgb(254, 68, 80),
    peak: Color::Rgb(255, 255, 255),
    knob_lit: Color::Rgb(255, 126, 219),
    knob_unlit: Color::Rgb(73, 60, 110),
    flash: Color::Rgb(190, 60, 160),
    flash_ink: Color::Rgb(255, 240, 250),
    minimap_pct: 32,
    left_hand: Color::Rgb(54, 249, 246),
    off_beat: Color::Rgb(254, 222, 93),
    playhead: Color::Rgb(255, 255, 255),
    solo: Color::Rgb(114, 241, 184),
    brace: Color::Rgb(114, 241, 184),
    brace_end: Color::Rgb(254, 68, 80),
    cursor_note: Color::Rgb(255, 255, 255),
    selected_note: Color::Rgb(254, 222, 93),
    selected_note_bg: Color::Rgb(90, 50, 50),
    amber_ink: Color::Rgb(38, 35, 53),
};

pub(super) const SYNTHWAVE: Palette = Palette {
    bg: Color::Rgb(38, 35, 53),
    border: Color::Rgb(117, 105, 158),
    dim: Color::Rgb(149, 138, 192),
    muted: Color::Rgb(144, 152, 202),
    quiet: Color::Rgb(160, 164, 206),
    normal: Color::Rgb(200, 200, 230),
    bright: Color::Rgb(240, 235, 250),
    highlight: Color::Rgb(255, 255, 255),
    amber: Color::Rgb(255, 139, 57),
    amber_bright: Color::Rgb(254, 222, 93),
    rec_dim: Color::Rgb(189, 130, 136),
    rec_active: Color::Rgb(255, 101, 105),
    track_colors: &SYNTHWAVE_TRACKS,
    btn_active_bg: Color::Rgb(48, 40, 72),
    btn_focused_bg: Color::Rgb(62, 50, 92),
    btn_default_fg: Color::Rgb(132, 139, 189),
    btn_default_bg: Color::Rgb(36, 27, 47),
    glow: &SYNTHWAVE_GLOW,
};

// ── Console ──
//
// A vintage mixing desk: a brown-black chassis, cream legends, the VU
// meter's amber, oxide-red and olive and blue knob caps, and a needle-white
// playhead.

const CONSOLE_TRACKS: [Color; 8] = [
    Color::Rgb(210, 110, 70),  // oxide red
    Color::Rgb(160, 170, 90),  // olive
    Color::Rgb(90, 160, 180),  // cap blue
    Color::Rgb(225, 195, 115), // cream
    Color::Rgb(210, 109, 133), // burgundy
    Color::Rgb(125, 180, 135), // sage
    Color::Rgb(135, 145, 205), // slate
    Color::Rgb(200, 150, 95),  // tan
];

const CONSOLE_GLOW: Glow = Glow {
    accent: Color::Rgb(240, 170, 60),
    beat: Color::Rgb(250, 185, 70),
    meter_lo: Color::Rgb(120, 185, 90),
    meter_mid: Color::Rgb(240, 195, 70),
    meter_hot: Color::Rgb(232, 90, 45),
    clip: Color::Rgb(255, 64, 44),
    peak: Color::Rgb(250, 236, 200),
    knob_lit: Color::Rgb(232, 160, 48),
    knob_unlit: Color::Rgb(67, 52, 40),
    flash: Color::Rgb(160, 100, 30),
    flash_ink: Color::Rgb(255, 240, 210),
    minimap_pct: 32,
    left_hand: Color::Rgb(100, 175, 205),
    off_beat: Color::Rgb(205, 135, 195),
    playhead: Color::Rgb(255, 238, 195),
    solo: Color::Rgb(130, 195, 90),
    brace: Color::Rgb(130, 205, 110),
    brace_end: Color::Rgb(232, 90, 45),
    cursor_note: Color::Rgb(255, 238, 195),
    selected_note: Color::Rgb(255, 198, 92),
    selected_note_bg: Color::Rgb(80, 55, 20),
    amber_ink: Color::Rgb(24, 18, 14),
};

pub(super) const CONSOLE: Palette = Palette {
    bg: Color::Rgb(24, 18, 14),
    border: Color::Rgb(112, 97, 84),
    dim: Color::Rgb(145, 126, 106),
    muted: Color::Rgb(156, 135, 112),
    quiet: Color::Rgb(168, 146, 119),
    normal: Color::Rgb(198, 180, 152),
    bright: Color::Rgb(232, 216, 188),
    highlight: Color::Rgb(250, 240, 220),
    amber: Color::Rgb(232, 160, 48),
    amber_bright: Color::Rgb(255, 198, 92),
    rec_dim: Color::Rgb(169, 116, 107),
    rec_active: Color::Rgb(255, 58, 39),
    track_colors: &CONSOLE_TRACKS,
    btn_active_bg: Color::Rgb(36, 27, 21),
    btn_focused_bg: Color::Rgb(50, 39, 30),
    btn_default_fg: Color::Rgb(156, 134, 108),
    btn_default_bg: Color::Rgb(18, 13, 10),
    glow: &CONSOLE_GLOW,
};

// ── Scope ──
//
// The app's own name: a green phosphor trace on a black tube, amber for
// what is lit, and the four channel colours a scope tells its probes apart
// by for the tracks.

const SCOPE_TRACKS: [Color; 8] = [
    Color::Rgb(70, 235, 115),  // trace green
    Color::Rgb(255, 176, 0),   // amber
    Color::Rgb(80, 220, 230),  // channel cyan
    Color::Rgb(230, 230, 70),  // channel yellow
    Color::Rgb(235, 105, 225), // channel magenta
    Color::Rgb(255, 135, 65),  // orange
    Color::Rgb(140, 170, 255), // blue
    Color::Rgb(170, 255, 200), // pale green
];

const SCOPE_GLOW: Glow = Glow {
    accent: Color::Rgb(255, 176, 0),
    beat: Color::Rgb(255, 196, 40),
    meter_lo: Color::Rgb(70, 235, 115),
    meter_mid: Color::Rgb(220, 232, 60),
    meter_hot: Color::Rgb(255, 120, 40),
    clip: Color::Rgb(255, 60, 50),
    peak: Color::Rgb(210, 255, 220),
    knob_lit: Color::Rgb(90, 255, 140),
    knob_unlit: Color::Rgb(22, 60, 34),
    flash: Color::Rgb(40, 130, 64),
    flash_ink: Color::Rgb(225, 255, 230),
    minimap_pct: 34,
    left_hand: Color::Rgb(80, 220, 230),
    off_beat: Color::Rgb(235, 105, 225),
    // The beam at full intensity.
    playhead: Color::Rgb(215, 255, 225),
    solo: Color::Rgb(90, 255, 140),
    brace: Color::Rgb(70, 235, 115),
    brace_end: Color::Rgb(255, 90, 60),
    cursor_note: Color::Rgb(215, 255, 225),
    selected_note: Color::Rgb(255, 210, 80),
    selected_note_bg: Color::Rgb(70, 50, 0),
    amber_ink: Color::Rgb(4, 14, 8),
};

pub(super) const SCOPE: Palette = Palette {
    bg: Color::Rgb(4, 14, 8),
    border: Color::Rgb(65, 105, 76),
    dim: Color::Rgb(68, 139, 87),
    muted: Color::Rgb(64, 151, 88),
    quiet: Color::Rgb(64, 170, 94),
    normal: Color::Rgb(96, 215, 126),
    bright: Color::Rgb(160, 255, 180),
    highlight: Color::Rgb(215, 255, 225),
    amber: Color::Rgb(255, 176, 0),
    amber_bright: Color::Rgb(255, 210, 80),
    rec_dim: Color::Rgb(164, 112, 102),
    rec_active: Color::Rgb(255, 70, 50),
    track_colors: &SCOPE_TRACKS,
    btn_active_bg: Color::Rgb(10, 28, 16),
    btn_focused_bg: Color::Rgb(16, 42, 24),
    btn_default_fg: Color::Rgb(52, 140, 78),
    btn_default_bg: Color::Rgb(2, 9, 5),
    glow: &SCOPE_GLOW,
};
