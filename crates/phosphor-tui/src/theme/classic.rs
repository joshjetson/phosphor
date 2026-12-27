//! The first nine themes: Phosphor, SpaceVim, Gruvbox, Midnight, Dracula,
//! Nord, Jellybean, Catppuccin and SpaceVim2 — dark grounds after the
//! editor schemes they are named for.
//!
//! Every colour keeps its scheme's hue; the dark ones are lifted in
//! lightness until they read at AA on their ground (see `contrast.rs`), and
//! the text greys climb from there.

use super::{glow, Palette};
use ratatui::style::Color;

// ── Phosphor (original solarized-dark) ──

const PHOSPHOR_TRACKS: [Color; 8] = [
    Color::Rgb(96, 187, 171),  // teal
    Color::Rgb(138, 162, 90),  // olive green
    Color::Rgb(186, 145, 93),  // amber/brown
    Color::Rgb(122, 153, 206), // steel blue
    Color::Rgb(184, 131, 183), // muted purple
    Color::Rgb(91, 171, 128),  // sea green
    Color::Rgb(197, 134, 111), // terracotta
    Color::Rgb(109, 161, 181), // slate cyan
];

pub(super) const PHOSPHOR: Palette = Palette {
    bg: Color::Rgb(11, 29, 40),
    border: Color::Rgb(84, 108, 126),
    dim: Color::Rgb(112, 139, 156),
    muted: Color::Rgb(115, 150, 171),
    quiet: Color::Rgb(115, 163, 183),
    normal: Color::Rgb(125, 177, 196),
    bright: Color::Rgb(131, 189, 204),
    highlight: Color::Rgb(131, 204, 220),
    amber: Color::Rgb(160, 132, 66),
    amber_bright: Color::Rgb(204, 170, 84),
    rec_dim: Color::Rgb(169, 125, 121),
    rec_active: Color::Rgb(255, 77, 76),
    track_colors: &PHOSPHOR_TRACKS,
    btn_active_bg: Color::Rgb(12, 22, 32),
    btn_focused_bg: Color::Rgb(25, 40, 50),
    btn_default_fg: Color::Rgb(95, 129, 154),
    btn_default_bg: Color::Rgb(7, 17, 28),
    glow: &glow::PHOSPHOR,
};

// ── SpaceVim ──

const SPACEVIM_TRACKS: [Color; 8] = [
    Color::Rgb(65, 166, 181),  // cyan
    Color::Rgb(192, 154, 72),  // gold
    Color::Rgb(130, 170, 100), // green
    Color::Rgb(128, 160, 231), // blue
    Color::Rgb(222, 130, 170), // pink
    Color::Rgb(80, 180, 130),  // mint
    Color::Rgb(212, 130, 90),  // orange
    Color::Rgb(175, 144, 226), // purple
];

pub(super) const SPACEVIM: Palette = Palette {
    bg: Color::Rgb(30, 30, 40),
    border: Color::Rgb(105, 106, 122),
    dim: Color::Rgb(137, 138, 155),
    muted: Color::Rgb(146, 147, 168),
    quiet: Color::Rgb(158, 158, 180),
    normal: Color::Rgb(171, 172, 193),
    bright: Color::Rgb(180, 180, 200),
    highlight: Color::Rgb(210, 210, 230),
    amber: Color::Rgb(200, 155, 50),
    amber_bright: Color::Rgb(230, 185, 70),
    rec_dim: Color::Rgb(175, 127, 123),
    rec_active: Color::Rgb(255, 85, 84),
    track_colors: &SPACEVIM_TRACKS,
    btn_active_bg: Color::Rgb(40, 40, 55),
    btn_focused_bg: Color::Rgb(50, 50, 70),
    btn_default_fg: Color::Rgb(129, 130, 152),
    btn_default_bg: Color::Rgb(25, 25, 35),
    glow: &glow::SPACEVIM,
};

// ── Gruvbox Dark ──

const GRUVBOX_TRACKS: [Color; 8] = [
    Color::Rgb(134, 191, 136), // green
    Color::Rgb(214, 153, 62),  // orange
    Color::Rgb(114, 180, 181), // aqua
    Color::Rgb(226, 143, 179), // purple
    Color::Rgb(215, 186, 125), // yellow
    Color::Rgb(159, 208, 180), // teal
    Color::Rgb(255, 116, 99),  // red
    Color::Rgb(178, 179, 63),  // lime
];

pub(super) const GRUVBOX: Palette = Palette {
    bg: Color::Rgb(40, 40, 40),
    border: Color::Rgb(119, 114, 112),
    dim: Color::Rgb(154, 147, 142),
    muted: Color::Rgb(167, 156, 147),
    quiet: Color::Rgb(181, 168, 153),
    normal: Color::Rgb(197, 182, 160),
    bright: Color::Rgb(213, 196, 161),
    highlight: Color::Rgb(235, 219, 178),
    amber: Color::Rgb(214, 153, 62),
    amber_bright: Color::Rgb(250, 189, 47),
    rec_dim: Color::Rgb(193, 133, 127),
    rec_active: Color::Rgb(255, 108, 92),
    track_colors: &GRUVBOX_TRACKS,
    btn_active_bg: Color::Rgb(50, 48, 47),
    btn_focused_bg: Color::Rgb(60, 56, 54),
    btn_default_fg: Color::Rgb(145, 135, 126),
    btn_default_bg: Color::Rgb(32, 32, 32),
    glow: &glow::GRUVBOX,
};

// ── Midnight ──

const MIDNIGHT_TRACKS: [Color; 8] = [
    Color::Rgb(80, 140, 200),  // bright blue
    Color::Rgb(100, 180, 160), // seafoam
    Color::Rgb(180, 130, 80),  // warm gold
    Color::Rgb(173, 123, 205), // violet
    Color::Rgb(80, 170, 120),  // emerald
    Color::Rgb(210, 108, 108), // coral
    Color::Rgb(120, 160, 80),  // lime
    Color::Rgb(193, 142, 188), // mauve
];

pub(super) const MIDNIGHT: Palette = Palette {
    bg: Color::Rgb(15, 15, 30),
    border: Color::Rgb(94, 96, 125),
    dim: Color::Rgb(123, 125, 160),
    muted: Color::Rgb(131, 133, 178),
    quiet: Color::Rgb(142, 144, 193),
    normal: Color::Rgb(154, 156, 209),
    bright: Color::Rgb(165, 166, 216),
    highlight: Color::Rgb(190, 190, 230),
    amber: Color::Rgb(154, 123, 64),
    amber_bright: Color::Rgb(187, 157, 77),
    rec_dim: Color::Rgb(159, 116, 126),
    rec_active: Color::Rgb(255, 44, 82),
    track_colors: &MIDNIGHT_TRACKS,
    btn_active_bg: Color::Rgb(25, 25, 50),
    btn_focused_bg: Color::Rgb(35, 35, 65),
    btn_default_fg: Color::Rgb(119, 120, 160),
    btn_default_bg: Color::Rgb(12, 12, 25),
    glow: &glow::MIDNIGHT,
};

// ── Dracula ──

const DRACULA_TRACKS: [Color; 8] = [
    Color::Rgb(139, 233, 253), // cyan
    Color::Rgb(80, 250, 123),  // green
    Color::Rgb(255, 184, 108), // orange
    Color::Rgb(189, 147, 249), // purple
    Color::Rgb(255, 121, 198), // pink
    Color::Rgb(241, 250, 140), // yellow
    Color::Rgb(255, 136, 129), // red
    Color::Rgb(151, 170, 222), // comment blue
];

pub(super) const DRACULA: Palette = Palette {
    bg: Color::Rgb(40, 42, 54),
    border: Color::Rgb(113, 117, 137),
    dim: Color::Rgb(146, 150, 171),
    muted: Color::Rgb(142, 160, 212),
    quiet: Color::Rgb(162, 172, 209),
    normal: Color::Rgb(183, 186, 208),
    bright: Color::Rgb(208, 210, 224),
    highlight: Color::Rgb(248, 248, 242),
    amber: Color::Rgb(255, 184, 108),
    amber_bright: Color::Rgb(255, 214, 148),
    rec_dim: Color::Rgb(196, 136, 130),
    rec_active: Color::Rgb(255, 113, 108),
    track_colors: &DRACULA_TRACKS,
    btn_active_bg: Color::Rgb(55, 57, 72),
    btn_focused_bg: Color::Rgb(65, 67, 82),
    btn_default_fg: Color::Rgb(134, 138, 159),
    btn_default_bg: Color::Rgb(33, 34, 44),
    glow: &glow::DRACULA,
};

// ── Nord ──

const NORD_TRACKS: [Color; 8] = [
    Color::Rgb(153, 226, 242), // frost cyan
    Color::Rgb(163, 190, 140), // aurora green
    Color::Rgb(255, 186, 159), // aurora orange
    Color::Rgb(217, 179, 210), // aurora purple
    Color::Rgb(253, 153, 160), // aurora red
    Color::Rgb(249, 215, 146), // aurora yellow
    Color::Rgb(161, 195, 228), // frost blue
    Color::Rgb(158, 218, 202), // frost teal
];

pub(super) const NORD: Palette = Palette {
    bg: Color::Rgb(46, 52, 64),
    border: Color::Rgb(119, 127, 144),
    dim: Color::Rgb(152, 163, 183),
    muted: Color::Rgb(161, 173, 195),
    quiet: Color::Rgb(165, 188, 216),
    normal: Color::Rgb(170, 204, 237),
    bright: Color::Rgb(216, 222, 233),
    highlight: Color::Rgb(236, 239, 244),
    amber: Color::Rgb(235, 203, 139),
    amber_bright: Color::Rgb(245, 224, 170),
    rec_dim: Color::Rgb(199, 150, 147),
    rec_active: Color::Rgb(255, 132, 143),
    track_colors: &NORD_TRACKS,
    btn_active_bg: Color::Rgb(59, 66, 82),
    btn_focused_bg: Color::Rgb(67, 76, 94),
    btn_default_fg: Color::Rgb(136, 148, 170),
    btn_default_bg: Color::Rgb(39, 43, 53),
    glow: &glow::NORD,
};

// ── Jellybean ──

const JELLYBEAN_TRACKS: [Color; 8] = [
    Color::Rgb(143, 191, 220), // light blue
    Color::Rgb(163, 211, 156), // light green
    Color::Rgb(226, 185, 130), // tan
    Color::Rgb(217, 115, 84),  // salmon
    Color::Rgb(178, 148, 187), // lavender
    Color::Rgb(130, 196, 183), // seafoam
    Color::Rgb(222, 165, 132), // peach
    Color::Rgb(112, 185, 186), // teal
];

pub(super) const JELLYBEAN: Palette = Palette {
    bg: Color::Rgb(18, 18, 18),
    border: Color::Rgb(99, 99, 99),
    dim: Color::Rgb(129, 129, 129),
    muted: Color::Rgb(138, 138, 138),
    quiet: Color::Rgb(149, 149, 149),
    normal: Color::Rgb(161, 161, 161),
    bright: Color::Rgb(198, 198, 198),
    highlight: Color::Rgb(218, 218, 218),
    amber: Color::Rgb(226, 185, 130),
    amber_bright: Color::Rgb(255, 215, 160),
    rec_dim: Color::Rgb(166, 116, 112),
    // The salmon pushed toward red, so recording is plainly not the idle
    // label beside it.
    rec_active: Color::Rgb(235, 80, 60),
    track_colors: &JELLYBEAN_TRACKS,
    btn_active_bg: Color::Rgb(32, 32, 32),
    btn_focused_bg: Color::Rgb(42, 42, 42),
    btn_default_fg: Color::Rgb(124, 124, 124),
    btn_default_bg: Color::Rgb(14, 14, 14),
    glow: &glow::JELLYBEAN,
};

// ── Catppuccin Mocha ──

const CATPPUCCIN_TRACKS: [Color; 8] = [
    Color::Rgb(137, 220, 235), // sky
    Color::Rgb(166, 227, 161), // green
    Color::Rgb(249, 226, 175), // yellow
    Color::Rgb(203, 166, 247), // mauve
    Color::Rgb(245, 194, 231), // pink
    Color::Rgb(148, 226, 213), // teal
    Color::Rgb(250, 179, 135), // peach
    Color::Rgb(116, 199, 236), // sapphire
];

pub(super) const CATPPUCCIN: Palette = Palette {
    bg: Color::Rgb(30, 30, 46),
    border: Color::Rgb(105, 107, 127),
    dim: Color::Rgb(136, 138, 159),
    muted: Color::Rgb(144, 148, 170),
    quiet: Color::Rgb(154, 160, 184),
    normal: Color::Rgb(166, 173, 200),
    bright: Color::Rgb(205, 214, 244),
    highlight: Color::Rgb(245, 245, 255),
    amber: Color::Rgb(249, 226, 175),
    amber_bright: Color::Rgb(255, 243, 211),
    rec_dim: Color::Rgb(179, 126, 128),
    rec_active: Color::Rgb(243, 139, 168),
    track_colors: &CATPPUCCIN_TRACKS,
    btn_active_bg: Color::Rgb(40, 40, 58),
    btn_focused_bg: Color::Rgb(49, 50, 68),
    btn_default_fg: Color::Rgb(127, 130, 151),
    btn_default_bg: Color::Rgb(24, 24, 37),
    glow: &glow::CATPPUCCIN,
};

// ── SpaceVim2 (authentic SpaceVim colorscheme from SpaceVim.vim) ──

// The scheme's xterm colours, numbered; those too dark to read on its 235
// ground are lifted in lightness, keeping their hue.
const SPACEVIM2_TRACKS: [Color; 8] = [
    Color::Rgb(112, 162, 255), // keyword blue (68), lifted
    Color::Rgb(62, 186, 132),  // string green (36), lifted
    Color::Rgb(204, 153, 0),   // boolean gold (178)
    Color::Rgb(255, 102, 198), // function pink (169), lifted
    Color::Rgb(195, 142, 249), // statusline purple (140), lifted
    Color::Rgb(92, 172, 171),  // comment teal (30), lifted
    Color::Rgb(244, 138, 60),  // warning orange (172), lifted
    Color::Rgb(145, 189, 255), // operator blue (111), lifted to stay apart from 68
];

pub(super) const SPACEVIM2: Palette = Palette {
    bg: Color::Rgb(38, 38, 38),              // 235
    border: Color::Rgb(113, 113, 113),       // 236, lifted
    dim: Color::Rgb(146, 146, 146),          // 238, lifted
    muted: Color::Rgb(156, 156, 156),        // 239, lifted
    quiet: Color::Rgb(168, 168, 168),        // 244, lifted
    normal: Color::Rgb(181, 181, 181),       // 249 (Normal fg)
    bright: Color::Rgb(204, 204, 204),        // bright text
    highlight: Color::Rgb(230, 230, 230),     // highlight
    amber: Color::Rgb(204, 153, 0),           // 178 (Boolean/StorageClass gold)
    amber_bright: Color::Rgb(233, 183, 35),   // brighter gold
    rec_dim: Color::Rgb(192, 131, 124),
    rec_active: Color::Rgb(255, 104, 86),     // 160 (Error red), lifted
    track_colors: &SPACEVIM2_TRACKS,
    btn_active_bg: Color::Rgb(48, 48, 48),    // 236
    btn_focused_bg: Color::Rgb(58, 58, 58),   // 237
    btn_default_fg: Color::Rgb(133, 133, 133), // 238, lifted
    btn_default_bg: Color::Rgb(28, 28, 28),   // 234
    glow: &glow::SPACEVIM2,
};
