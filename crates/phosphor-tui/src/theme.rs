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

mod classic;
mod glow;
pub(crate) use glow::Glow;
mod high_contrast;
mod legible;
mod paper;
mod studio;
#[cfg(test)]
mod contrast;

// ── Palette accessor ──

fn palette() -> &'static Palette {
    palette_at(current_theme())
}

/// A theme's palette by its place in [`THEME_NAMES`], without making it
/// the active one — which would save it as the preference.
fn palette_at(index: usize) -> &'static Palette {
    match index {
        1 => &classic::SPACEVIM,
        2 => &classic::GRUVBOX,
        3 => &classic::MIDNIGHT,
        4 => &classic::DRACULA,
        5 => &classic::NORD,
        6 => &classic::JELLYBEAN,
        7 => &classic::CATPPUCCIN,
        8 => &classic::SPACEVIM2,
        9 => &high_contrast::KOEHLER,
        10 => &studio::SYNTHWAVE,
        11 => &high_contrast::CONTRAST_DARK,
        12 => &high_contrast::CONTRAST_LIGHT,
        13 => &studio::CONSOLE,
        14 => &studio::SCOPE,
        15 => &paper::PAPER,
        16 => &paper::MANILA,
        _ => &classic::PHOSPHOR,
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

/// A key the wingman lights: the left hand's cool colour, the chord's —
/// never the track's own, nor the accent the fingers' keys light in.
pub(crate) fn wingman_key() -> Color { glow().left_hand }

/// A key the wingman lights softly — the chord's note in another octave:
/// the left hand's colour faded towards the ground no further than reads
/// as a mark on both rows of the roll's keys and on the panel keyboard's
/// ivory (the decoration tier,
/// [`legible::FAINT`]), and kept apart from the bright key the same way.
/// The chord track's own tint behind the notes is fainter on purpose; on
/// a key, a softer mark still has to be seen — on Paper and Manila the
/// tint alone fell to about 1.1:1. Worked out once a theme.
pub(crate) fn wingman_tone() -> Color {
    thread_local! {
        static KEPT: std::cell::Cell<Option<(usize, Color)>> = const { std::cell::Cell::new(None) };
    }
    let theme = current_theme();
    if let Some((_, c)) = KEPT.with(std::cell::Cell::get).filter(|&(t, _)| t == theme) {
        return c;
    }
    let key = wingman_key();
    let reads = |c: Color| {
        [piano_white_bg(), piano_black_bg(), key_ivory(), key].iter().all(|&g| legible::contrast(c, g) >= legible::FAINT)
    };
    let tone = (15..=85u16).step_by(5).map(|pct| blend(palette().bg, key, pct)).find(|&c| reads(c)).unwrap_or_else(|| blend(palette().bg, key, 50));
    KEPT.with(|k| k.set(Some((theme, tone))));
    tone
}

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
