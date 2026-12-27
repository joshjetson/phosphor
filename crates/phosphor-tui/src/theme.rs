//! Phosphor themes. All colors in one place.
//! Switch themes via the space menu settings.

use ratatui::style::{Color, Modifier, Style};
use std::sync::atomic::{AtomicU8, Ordering};

// ── Theme selection ──

// One theme for the whole program. Under test each test thread keeps its
// own, so a test that walks every theme never repaints the screen another
// test is reading colours from — the playhead, a deck, a meter.
#[cfg(not(test))]
static ACTIVE_THEME: AtomicU8 = AtomicU8::new(0);
#[cfg(test)]
thread_local! {
    static ACTIVE_THEME: AtomicU8 = const { AtomicU8::new(0) };
}

#[cfg(not(test))]
fn active_slot<R>(f: impl FnOnce(&AtomicU8) -> R) -> R { f(&ACTIVE_THEME) }
#[cfg(test)]
fn active_slot<R>(f: impl FnOnce(&AtomicU8) -> R) -> R { ACTIVE_THEME.with(f) }

// config.json keeps the theme as its place in this list, so a theme is only
// ever added at the end: moving one would hand old configs another theme.
pub const THEME_COUNT: usize = 17;
pub const THEME_NAMES: [&str; THEME_COUNT] = [
    "Phosphor",    // original solarized-dark
    "SpaceVim",    // spacevim-inspired dark
    "Gruvbox",     // gruvbox dark
    "Midnight",    // deep blue midnight
    "Dracula",     // dracula purple
    "Nord",        // nord polar night
    "Jellybean",   // jellybean vim colorscheme
    "Catppuccin",  // catppuccin mocha
    "SpaceVim2",   // authentic SpaceVim colorscheme
    "Koehler",        // vim's koehler: bright primaries on black
    "SynthWave",      // SynthWave '84: neon on deep purple
    "Contrast Dark",  // high contrast, white on black
    "Contrast Light", // high contrast, black on white
    "Console",        // a vintage mixing console: VU amber on brown-black
    "Scope",          // an oscilloscope: phosphor green with amber
    "Paper",          // a spec sheet: black ink and one orange-red on paper
    "Manila",         // a school folder: rust and sepia ink on mustard card
];

pub fn current_theme() -> usize {
    active_slot(|t| t.load(Ordering::Relaxed)) as usize
}

pub fn set_theme(index: usize) {
    active_slot(|t| t.store((index % THEME_COUNT) as u8, Ordering::Relaxed));
    save_preference();
}

pub fn next_theme() {
    let cur = current_theme();
    set_theme((cur + 1) % THEME_COUNT);
}

/// Load theme preference from the application directory's config.json on
/// startup — `~/.phosphor` on Unix, `%APPDATA%\phosphor` on Windows.
pub fn load_preference() {
    if let Some(idx) = phosphor_app::config::read("theme").and_then(|v| v.as_u64()) {
        active_slot(|t| t.store((idx as usize % THEME_COUNT) as u8, Ordering::Relaxed));
    }
}

/// Save theme preference to the application directory's config.json,
/// beside whatever else is kept there — see [`phosphor_app::config`]. A
/// test build writes a scratch folder's instead (`paths::app_dir`).
fn save_preference() {
    phosphor_app::config::write("theme", serde_json::Value::from(current_theme()));
}

pub fn theme_name() -> &'static str {
    THEME_NAMES[current_theme()]
}

// ── Theme palette ──

#[allow(dead_code)]
struct Palette {
    bg: Color,
    border: Color,
    dim: Color,
    muted: Color,
    /// A label that is resting rather than secondary — `play:off`, `keep`,
    /// a key in the hint bar, a strip's letter. Between muted and normal.
    /// Like every grey here it is words, so it reads at AA (4.5:1) on the
    /// background; the greys climb from `dim` to `highlight`.
    quiet: Color,
    normal: Color,
    bright: Color,
    highlight: Color,
    amber: Color,
    amber_bright: Color,
    rec_dim: Color,
    rec_active: Color,
    track_colors: &'static [Color],
    // Button style overrides
    btn_active_bg: Color,
    btn_focused_bg: Color,
    btn_default_fg: Color,
    btn_default_bg: Color,
    // The Glow look's roles: meters, beat lights, knob rings, the flash.
    glow: &'static glow::Glow,
}

mod glow;
pub(crate) use glow::Glow;
mod high_contrast;
mod legible;
mod paper;
mod studio;
#[cfg(test)]
mod contrast;

// ── Phosphor (original solarized-dark) ──

// Every colour of the first nine themes keeps its hue; the dark ones are
// lifted in lightness until they read at AA on their ground (see
// `theme/contrast.rs`), and the text greys climb from there.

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

const PHOSPHOR: Palette = Palette {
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

const SPACEVIM: Palette = Palette {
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

const GRUVBOX: Palette = Palette {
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

const MIDNIGHT: Palette = Palette {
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

const DRACULA: Palette = Palette {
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

const NORD: Palette = Palette {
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

const JELLYBEAN: Palette = Palette {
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

const CATPPUCCIN: Palette = Palette {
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

const SPACEVIM2: Palette = Palette {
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

// ── Palette accessor ──

fn palette() -> &'static Palette {
    palette_at(current_theme())
}

/// A theme's palette by its place in [`THEME_NAMES`], without making it
/// the active one — which would save it as the preference.
fn palette_at(index: usize) -> &'static Palette {
    match index {
        1 => &SPACEVIM,
        2 => &GRUVBOX,
        3 => &MIDNIGHT,
        4 => &DRACULA,
        5 => &NORD,
        6 => &JELLYBEAN,
        7 => &CATPPUCCIN,
        8 => &SPACEVIM2,
        9 => &high_contrast::KOEHLER,
        10 => &studio::SYNTHWAVE,
        11 => &high_contrast::CONTRAST_DARK,
        12 => &high_contrast::CONTRAST_LIGHT,
        13 => &studio::CONSOLE,
        14 => &studio::SCOPE,
        15 => &paper::PAPER,
        16 => &paper::MANILA,
        _ => &PHOSPHOR,
    }
}

/// Whether a palette is drawn on a light ground. The helpers that move a
/// colour toward or away from the background ([`lighten`], [`dim_color`])
/// turn round on one, so "a step off the ground" and "faded" mean the same
/// on white as on black. Read from the background itself, so a theme cannot
/// say one thing and paint another.
fn is_light(p: &Palette) -> bool {
    u16::from(tc_r(p.bg)) + u16::from(tc_g(p.bg)) + u16::from(tc_b(p.bg)) > 3 * 128
}

/// Whether the active theme is drawn on a light ground; see [`is_light`].
pub(crate) fn light_ground() -> bool { is_light(palette()) }

/// Get the BG color for the active theme (for inline Color::Rgb replacement).
pub fn bg_val() -> Color { palette().bg }
/// Get the DIM color for the active theme.
pub fn dim_color_val() -> Color { palette().dim }
/// Get the AMBER color for the active theme.
pub fn amber_val() -> Color { palette().amber }
pub fn amber_bright_val() -> Color { palette().amber_bright }
pub fn bright_val() -> Color { palette().bright }
pub fn dim_val() -> Color { palette().dim }
pub fn normal_val() -> Color { palette().normal }
pub fn highlight_val() -> Color { palette().highlight }
pub fn rec_dim_val() -> Color { palette().rec_dim }
pub fn rec_active_val() -> Color { palette().rec_active }

pub fn track_color(index: usize) -> Color {
    let p = palette();
    p.track_colors[index % p.track_colors.len()]
}

/// A section's colour, from its name: every "chorus" in a song is the same
/// colour, so the song's shape reads at a glance. The track palette, picked
/// by a small hash of the name (FNV-1a).
pub fn section_color(name: &str) -> Color {
    let hash = name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    track_color(hash as usize)
}

// ── Convenience styles (now theme-aware) ──

pub fn bg() -> Style {
    Style::default().bg(palette().bg)
}

pub fn dim() -> Style {
    let p = palette();
    Style::default().fg(p.dim).bg(p.bg)
}

pub fn muted() -> Style {
    let p = palette();
    Style::default().fg(p.muted).bg(p.bg)
}

/// A resting label that still has to be read. See `Palette::quiet`.
pub fn quiet() -> Style {
    let p = palette();
    Style::default().fg(p.quiet).bg(p.bg)
}

pub fn quiet_val() -> Color { palette().quiet }

/// A state that is on — `play:on` — a step above normal text.
pub fn bright() -> Style {
    let p = palette();
    Style::default().fg(p.bright).bg(p.bg)
}

pub fn normal() -> Style {
    let p = palette();
    Style::default().fg(p.normal).bg(p.bg)
}

pub fn amber() -> Style {
    let p = palette();
    Style::default().fg(p.amber).bg(p.bg)
}

pub fn amber_bright() -> Style {
    let p = palette();
    Style::default().fg(p.amber_bright).bg(p.bg)
}

pub fn branding() -> Style {
    let p = palette();
    Style::default()
        .fg(p.bright)
        .bg(p.bg)
        .add_modifier(Modifier::BOLD)
}

pub fn border_style() -> Style {
    let p = palette();
    Style::default().fg(p.border).bg(p.bg)
}

// ── Derived colors for UI elements ──

/// Piano roll row backgrounds (cursor, black key, white key).
pub fn piano_cursor_bg() -> Color { lighten(palette().bg, 15) }
/// The black-key rows are the darker on every ground: a step under the
/// white-key rows on a dark theme, a step over them (toward the ink) on a
/// light one.
pub fn piano_black_bg() -> Color { lighten(palette().bg, if light_ground() { 7 } else { 2 }) }
pub fn piano_white_bg() -> Color { lighten(palette().bg, if light_ground() { 2 } else { 5 }) }

/// Column highlight background.
pub fn col_highlight_bg() -> Color { lighten(palette().bg, 8) }
/// Row+column intersection.
pub fn col_row_bg() -> Color { lighten(palette().bg, 18) }
/// Highlight selection (Shift+h/l): the theme's amber faded into the
/// ground. Set by contrast rather than by a share of the amber, so it is a
/// plain warm tint in every theme and normal text still reads on it at AA.
pub fn selection_bg() -> Color { derived().selection }
/// Selection + cursor overlap: a step stronger than the selection.
pub fn selection_cursor_bg() -> Color { derived().selection_cursor }

/// The grounds and lines a theme derives by contrast, worked out once per
/// theme: they are asked for on every cell of a grid, every frame.
struct Derived {
    selection: Color,
    selection_cursor: Color,
    grid_major: Color,
    grid_minor: Color,
    grid_dot: Color,
    lane_glow: Color,
}

impl Derived {
    /// The selection is the amber at 1.35:1 (1.55:1 under the cursor). The
    /// grid is the theme's text faded to a set contrast, so it is as faint
    /// — and as findable — on every ground; its dots are the faintest, a
    /// hair over the decoration tier (1.5:1) so they still clear it on the
    /// piano roll's lighter rows, and the lines a little above them, so an
    /// empty lane stays calm.
    fn of(p: &Palette) -> Self {
        let grid = |ratio| legible::at_contrast(p.normal, p.bg, ratio);
        Self {
            selection: legible::at_contrast(p.amber, p.bg, 1.35),
            selection_cursor: legible::at_contrast(p.amber, p.bg, 1.55),
            grid_major: grid(1.75),
            grid_minor: grid(1.66),
            grid_dot: grid(1.62),
            // A light theme's accent is deep, to be read as words; a
            // sounding note is a mark, so it lights at 3:1, as bright as a
            // mark can be, and keeps its colour doing it.
            lane_glow: if is_light(p) { legible::brightened_to(p.glow.accent, p.bg, 3.0) } else { p.glow.accent },
        }
    }
}

fn derived() -> &'static Derived {
    static ALL: std::sync::OnceLock<[Derived; THEME_COUNT]> = std::sync::OnceLock::new();
    &ALL.get_or_init(|| std::array::from_fn(|i| Derived::of(palette_at(i))))[current_theme()]
}

/// Piano-roll cells under the chord track: the chord's own tones, and the
/// rest of the scale it implies. A cool tint, so it never reads as the
/// amber of a selection.
pub fn chord_tone_bg() -> Color { blend(palette().bg, Color::Rgb(90, 160, 200), 22) }
pub fn scale_tone_bg() -> Color { blend(palette().bg, Color::Rgb(90, 160, 200), 9) }

/// The Tonnetz's grounds, each a whole triangle's colour. At rest the
/// lattice is a quiet two-tone tiling, the triangles pointing up a shade
/// off the ones pointing down; a triangle a key reaches is tinted — warm,
/// in the accent, for the three flips, and cool, in the left hand's colour,
/// for the slides, so the two kinds of move read apart — the chord's
/// own is the accent (dimmed while it rests), its seventh's partner half
/// way, and a step of the trail the track's colour, fading with its age out
/// of `len` steps.
pub(crate) fn lattice_rest(up: bool) -> Color { blend(palette().bg, palette().normal, if up { 9 } else { 4 }) }
pub(crate) fn lattice_reach(flip: bool) -> Color {
    if flip { blend(palette().bg, glow().accent, 17) } else { blend(palette().bg, glow().left_hand, 16) }
}
pub(crate) fn lattice_chord(sounding: bool) -> Color {
    if sounding { glow().accent } else { blend(palette().bg, glow().accent, 22) }
}
pub(crate) fn lattice_partner() -> Color { blend(palette().bg, glow().accent, 14) }
pub(crate) fn lattice_step(tc: Color, age: usize, len: usize) -> Color {
    blend(palette().bg, tc, 18u16.saturating_sub((age * 10 / len.max(1)) as u16))
}

/// The path the Tonnetz's walk took, over those grounds: the track's
/// colour, fading with its age — a mark to be seen, never lost (see the
/// contrast test).
pub(crate) fn lattice_trail(tc: Color, age: usize, len: usize) -> Color {
    dim_color(tc, 100u16.saturating_sub((age * 60 / len.max(1)) as u16).max(35))
}

/// The ink that reads best on `ground`: the dark or light ink of a lit
/// key, the brightest words, or the background itself — whichever stands
/// furthest from it. For words written on a tinted field.
pub(crate) fn ink_on(ground: Color) -> Color {
    let p = palette();
    [key_ink(), p.bright, p.bg]
        .into_iter()
        .max_by(|a, b| legible::contrast(*a, ground).total_cmp(&legible::contrast(*b, ground)))
        .unwrap_or(p.bright)
}

/// The octave's name written on a key of the grand keyboard (C3, C4):
/// part way from the key's own colour to the ink that reads best on it,
/// so it is quiet beside a lit key's glyph but never lost — on a light
/// theme's ivory too, which is the ground a shade off and would swallow
/// a name faded toward the ground.
pub(crate) fn key_label_on(key: Color) -> Color {
    blend(key, ink_on(key), 66)
}

/// Gridline colors (major / minor), and the dots between the beats; see
/// [`Derived::of`].
pub fn grid_major() -> Color { derived().grid_major }
pub fn grid_minor() -> Color { derived().grid_minor }
pub fn grid_dot() -> Color { derived().grid_dot }

/// A note sounding in the live lanes, and the lane label it lights: the
/// accent, lit as brightly as a mark can be on the theme's ground.
pub(crate) fn lane_glow() -> Color { derived().lane_glow }

/// The contrast of two colours, for a screen's own legibility test.
#[cfg(test)]
pub(crate) fn legible_contrast(a: Color, b: Color) -> f64 { legible::contrast(a, b) }

/// Modal/overlay background.
pub fn overlay_bg() -> Color { lighten(palette().bg, 4) }

/// Transport highlight background.
pub fn transport_hi_bg() -> Color { lighten(palette().bg, 12) }

/// Solo active style.
pub fn solo_active_fg() -> Color { glow().solo }
pub fn solo_active_bg() -> Color { lighten(palette().bg, 6) }
pub fn solo_focused_bg() -> Color { lighten(palette().bg, 10) }

/// Playhead style.
pub fn playhead_fg() -> Color { glow().playhead }
pub fn playhead_bg() -> Color { blend(palette().bg, glow().playhead, 20) }

/// A clip's fill: the track's colour laid over the background at `pct`.
pub fn clip_tint(tc: Color, pct: u16) -> Color { blend(palette().bg, tc, pct) }

/// The loop brace's band down the lanes while it is being edited.
pub fn loop_band() -> Color { blend(palette().bg, Color::Rgb(70, 170, 180), 16) }

/// The active theme's Glow roles — see [`Glow`].
pub(crate) fn glow() -> &'static Glow { palette().glow }

/// The playground's deck colours: deck A in the theme's warm accent, deck
/// B in its cool colour, and what the headphones hear in a third — the
/// three the glow already keeps apart from each other and from the clip
/// red a circle about to end blinks in, in every theme (see the glow's
/// test). Drawn from roles rather than given roles of their own, so a
/// deck and a lit knob are the same warm in each theme.
pub(crate) fn deck_color(deck: phosphor_app::playground::decks::Deck) -> Color {
    match deck {
        phosphor_app::playground::decks::Deck::A => glow().accent,
        phosphor_app::playground::decks::Deck::B => glow().left_hand,
    }
}

/// What the cue sends to the headphones; see [`deck_color`].
pub(crate) fn cue_color() -> Color { glow().off_beat }

/// A key to press, or a button that presses one: the hint bar's keys, the
/// top bar's `menu`, `undo` and `redo`, and `+ add`, in the glow's accent.
pub(crate) fn key_hint() -> Style {
    Style::default().fg(glow().accent).add_modifier(ratatui::style::Modifier::BOLD)
}

/// The colour an untouched white key rests at on the grand keyboard: the
/// theme's palest colour laid over its background, so the keys read as a
/// keyboard — light whites, dark blacks — in every palette, and a lit key
/// stands out against them. On a light ground the palest colour is the
/// ground itself, so the keys are the ground a shade off it, their gaps
/// drawn in the ground between them.
pub(crate) fn key_ivory() -> Color { key_ivory_in(palette()) }
fn key_ivory_in(p: &Palette) -> Color {
    if is_light(p) { blend(p.bg, p.glow.peak, 6) } else { blend(p.bg, p.glow.peak, 70) }
}

/// The organ's drawbars, coloured as the console's are: brown for the two
/// sub-harmonics (16', 5⅓'), white for the octaves, black for the rest.
/// White is the keyboard's ivory, so it reads in every palette; brown and
/// black are set a step darker on a light ground, where the ground is pale.
pub(crate) fn drawbar_brown() -> Color {
    if light_ground() { Color::Rgb(118, 70, 32) } else { Color::Rgb(158, 98, 50) }
}
pub(crate) fn drawbar_white() -> Color { key_ivory() }
pub(crate) fn drawbar_black() -> Color {
    let p = palette();
    if is_light(p) { Color::Rgb(58, 58, 58) } else { blend(p.bg, p.glow.peak, 34) }
}

/// What a glyph is written in on a lit key — a finger number, a layer
/// count, a verdict on a lit banner.
///
/// One of two flat colours, and they earn it: a lit key is a bright colour
/// in every dark palette — amber, green, red, a track colour — and a light
/// character on any of them washes out, so near-black reads on all of them.
/// A light palette lights its keys in deep colours, and there it is white.
pub(crate) fn key_ink() -> Color {
    if light_ground() { Color::Rgb(255, 255, 255) } else { Color::Rgb(12, 12, 12) }
}

/// A key pressed but moved elsewhere by the chordulator's fit: the accent
/// dimmed into the background, darker than the ivory around it and plainly
/// not the full accent of a sounding key.
pub(crate) fn key_moved() -> Color { key_moved_in(palette()) }
fn key_moved_in(p: &Palette) -> Color { blend(p.bg, p.glow.accent, 45) }

/// A section's colour on the song minimap: its ruler colour, tinted into
/// the background as far as the theme says.
// The minimap arrives with the two-row transport.
#[allow(dead_code)]
pub(crate) fn minimap_section(name: &str) -> Color {
    let p = palette();
    blend(p.bg, section_color(name), p.glow.minimap_pct)
}

/// How far the value flash pushes a background toward [`Glow::flash`] at
/// the moment of the change, in percent; it drains to nothing from there.
pub(crate) const FLASH_PEAK_PCT: u16 = 60;

/// Helper: lift a color a flat amount on each channel away from the
/// ground, toward the ink — lighter on a dark theme, darker on a light one,
/// so a cursor row or a band still stands off the background on white.
pub(crate) fn lighten(c: Color, amt: u8) -> Color {
    let light = light_ground();
    let step = |v: u8| if light { v.saturating_sub(amt) } else { v.saturating_add(amt) };
    Color::Rgb(step(tc_r(c)), step(tc_g(c)), step(tc_b(c)))
}

/// Helper: blend two colors. pct=0 → all c1, pct=100 → all c2.
pub(crate) fn blend(c1: Color, c2: Color, pct: u16) -> Color {
    let r = (tc_r(c1) as u16 * (100 - pct) + tc_r(c2) as u16 * pct) / 100;
    let g = (tc_g(c1) as u16 * (100 - pct) + tc_g(c2) as u16 * pct) / 100;
    let b = (tc_b(c1) as u16 * (100 - pct) + tc_b(c2) as u16 * pct) / 100;
    Color::Rgb(r as u8, g as u8, b as u8)
}

// ── Color helpers ──

/// Dim a color by a percentage (0..100): the colour, hue kept, faded into
/// the ground until it reads at the contrast `pct` stands for — toward
/// black on a dark theme, toward white on a light one. The percentage is a
/// place on a contrast scale rather than a share of the colour, so every
/// step reads at its tier and two different steps never look the same:
/// from 53% up it is still words (a lane's name, a device, a velocity) and
/// climbs from AA to the colour's own contrast at 100%; below that it is a
/// quieter thing at 1 + pct/15 — a muted track's name at 30% reads 3:1, a
/// muted track's spine at 15% 2:1. See [`legible::faded_contrast`].
pub fn dim_color(c: Color, pct: u16) -> Color {
    let bg = palette().bg;
    legible::at_contrast(c, bg, legible::faded_contrast(pct, legible::contrast(c, bg)))
}

pub fn tc_r(c: Color) -> u8 { if let Color::Rgb(r,_,_) = c { r } else { 128 } }
pub fn tc_g(c: Color) -> u8 { if let Color::Rgb(_,g,_) = c { g } else { 128 } }
pub fn tc_b(c: Color) -> u8 { if let Color::Rgb(_,_,b) = c { b } else { 128 } }

/// Style for track header buttons (fx, volume, mute, etc).
pub fn btn_style(active: bool, focused: bool, tc: Color) -> Style {
    let p = palette();
    if active {
        // The track's colour, a touch dimmed, but never under AA on the
        // button's own ground — a focused button's is the lighter.
        let ground = if focused { p.btn_focused_bg } else { p.btn_active_bg };
        Style::default().fg(legible::no_fainter(tc, dim_color(tc, 80), ground, legible::TEXT))
            .bg(ground)
            .add_modifier(Modifier::BOLD)
    } else if focused {
        Style::default().fg(p.normal).bg(p.btn_focused_bg)
    } else {
        Style::default().fg(p.btn_default_fg).bg(p.btn_default_bg)
    }
}
