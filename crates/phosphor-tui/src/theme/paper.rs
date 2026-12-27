//! Themes printed on card: Paper, a studio's spec sheet in black ink with
//! one orange-red, and Manila, an old school folder's mustard card in rust
//! and sepia pen.
//!
//! Both are light grounds, so the greys run the other way — `highlight` is
//! the darkest — and every colour that writes words is deep enough to read
//! at AA on the card (see `contrast.rs`). Neither brings a colour the
//! printed thing does not have: the track colours are shades of the card's
//! own inks, told apart by how dark they are, and the accent is kept for
//! what is live — the playhead, a sounding note, a hit, the record light.

use super::{Glow, Palette};
use ratatui::style::Color;

// ── Paper ──
//
// Off-white paper, black ink, grey rules, and a single orange-red for
// whatever is playing right now. Everything else is ink: the tracks are
// eight greys from black to pencil, evenly apart in lightness so
// neighbours read apart; the meters, knobs and selection are black and
// grey.

// The steps are even in perceived lightness (CIE L*), not in the numbers:
// even numbers bunch the darkest greys together, where the eye parts them
// least.
const PAPER_TRACKS: [Color; 8] = [
    Color::Rgb(8, 8, 8),    // black
    Color::Rgb(63, 63, 63), // dark grey
    Color::Rgb(31, 31, 31), // near black
    Color::Rgb(74, 74, 74), // grey
    Color::Rgb(22, 22, 22), // ink
    Color::Rgb(52, 52, 52), // charcoal
    Color::Rgb(41, 41, 41), // graphite
    Color::Rgb(85, 85, 85), // pencil
];

const PAPER_ACCENT: Color = Color::Rgb(184, 58, 26);

const PAPER_GLOW: Glow = Glow {
    accent: PAPER_ACCENT,
    beat: PAPER_ACCENT,
    meter_lo: Color::Rgb(40, 40, 40),
    meter_mid: Color::Rgb(110, 110, 110),
    meter_hot: Color::Rgb(196, 64, 24),
    clip: Color::Rgb(204, 20, 20),
    peak: Color::Rgb(16, 16, 16),
    knob_lit: Color::Rgb(24, 24, 24),
    knob_unlit: Color::Rgb(190, 189, 186),
    flash: Color::Rgb(176, 176, 174),
    flash_ink: Color::Rgb(0, 0, 0),
    minimap_pct: 24,
    left_hand: Color::Rgb(60, 60, 64),
    off_beat: Color::Rgb(98, 98, 98),
    // The playhead is what is live: the one orange line.
    playhead: PAPER_ACCENT,
    solo: Color::Rgb(30, 30, 30),
    brace: Color::Rgb(44, 44, 44),
    brace_end: PAPER_ACCENT,
    cursor_note: PAPER_ACCENT,
    selected_note: Color::Rgb(0, 0, 0),
    selected_note_bg: Color::Rgb(214, 213, 210),
    amber_ink: Color::Rgb(255, 255, 255),
};

pub(super) const PAPER: Palette = Palette {
    bg: Color::Rgb(236, 235, 232),
    border: Color::Rgb(130, 129, 126),
    dim: Color::Rgb(102, 101, 98),
    muted: Color::Rgb(86, 85, 82),
    quiet: Color::Rgb(70, 69, 66),
    normal: Color::Rgb(42, 42, 40),
    bright: Color::Rgb(24, 24, 23),
    highlight: Color::Rgb(8, 8, 8),
    // The selection and the focused label: ink, not colour — a pale grey
    // band, and black words.
    amber: Color::Rgb(66, 66, 66),
    amber_bright: Color::Rgb(14, 14, 14),
    rec_dim: Color::Rgb(128, 84, 80),
    rec_active: Color::Rgb(180, 20, 16),
    track_colors: &PAPER_TRACKS,
    btn_active_bg: Color::Rgb(226, 225, 222),
    btn_focused_bg: Color::Rgb(214, 213, 210),
    btn_default_fg: Color::Rgb(70, 69, 66),
    btn_default_bg: Color::Rgb(242, 241, 238),
    glow: &PAPER_GLOW,
};

// ── Manila ──
//
// A folder's mustard card printed in three inks: rust for the pinstripes,
// the rules and whatever is lit; sepia for the line art and the words; and
// cream where something is held. The tracks are rusts, sepias and a deep
// mustard-brown.

const MANILA_TRACKS: [Color; 8] = [
    Color::Rgb(58, 40, 28),  // sepia
    Color::Rgb(124, 44, 18), // rust
    Color::Rgb(84, 64, 12),  // deep mustard
    Color::Rgb(28, 20, 14),  // dark sepia
    Color::Rgb(112, 34, 30), // red-brown
    Color::Rgb(90, 58, 36),  // brown
    Color::Rgb(106, 58, 2),  // burnt orange
    Color::Rgb(76, 66, 56),  // pencil
];

const MANILA_ACCENT: Color = Color::Rgb(138, 52, 20);

const MANILA_GLOW: Glow = Glow {
    accent: MANILA_ACCENT,
    beat: Color::Rgb(150, 60, 24),
    meter_lo: Color::Rgb(64, 46, 30),
    meter_mid: Color::Rgb(112, 76, 20),
    meter_hot: Color::Rgb(172, 62, 20),
    clip: Color::Rgb(176, 12, 6),
    peak: Color::Rgb(40, 26, 16),
    knob_lit: MANILA_ACCENT,
    knob_unlit: Color::Rgb(192, 160, 86),
    flash: Color::Rgb(255, 238, 180),
    flash_ink: Color::Rgb(0, 0, 0),
    minimap_pct: 26,
    left_hand: Color::Rgb(46, 34, 24),
    off_beat: Color::Rgb(118, 62, 42),
    playhead: MANILA_ACCENT,
    solo: Color::Rgb(50, 34, 20),
    brace: Color::Rgb(80, 54, 22),
    brace_end: Color::Rgb(160, 40, 16),
    cursor_note: Color::Rgb(30, 20, 10),
    selected_note: Color::Rgb(108, 40, 14),
    selected_note_bg: Color::Rgb(250, 234, 196),
    amber_ink: Color::Rgb(255, 242, 214),
};

pub(super) const MANILA: Palette = Palette {
    bg: Color::Rgb(235, 198, 107),
    border: Color::Rgb(165, 82, 42),
    dim: Color::Rgb(120, 62, 30),
    muted: Color::Rgb(100, 62, 32),
    quiet: Color::Rgb(80, 54, 30),
    normal: Color::Rgb(58, 40, 24),
    bright: Color::Rgb(40, 28, 16),
    highlight: Color::Rgb(24, 16, 8),
    amber: Color::Rgb(124, 50, 18),
    amber_bright: Color::Rgb(82, 28, 8),
    rec_dim: Color::Rgb(124, 66, 56),
    rec_active: Color::Rgb(150, 14, 8),
    track_colors: &MANILA_TRACKS,
    btn_active_bg: Color::Rgb(226, 188, 98),
    btn_focused_bg: Color::Rgb(214, 176, 88),
    btn_default_fg: Color::Rgb(78, 52, 28),
    btn_default_bg: Color::Rgb(240, 206, 120),
    glow: &MANILA_GLOW,
};

#[cfg(test)]
mod tests {
    use super::super::{palette_at, THEME_NAMES};

    /// config.json keeps a theme as its place in the list: the two card
    /// themes came at the end, and every theme before them kept its place.
    #[test]
    fn the_card_themes_are_added_at_the_end() {
        let old = ["Phosphor", "SpaceVim", "Gruvbox", "Midnight", "Dracula", "Nord", "Jellybean", "Catppuccin",
                   "SpaceVim2", "Koehler", "SynthWave", "Contrast Dark", "Contrast Light", "Console", "Scope"];
        assert_eq!(THEME_NAMES[..old.len()], old);
        assert_eq!(THEME_NAMES[15], "Paper");
        assert_eq!(THEME_NAMES[16], "Manila");
        assert_eq!(palette_at(15).bg, super::PAPER.bg);
        assert_eq!(palette_at(16).bg, super::MANILA.bg);
    }
}
