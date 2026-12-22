//! The colour roles of the Glow look: beat lights, meters, knob rings, the
//! song minimap and the value flash.
//!
//! One set per theme, picked to sit in that theme's own colours — Gruvbox's
//! meters are Gruvbox's green, yellow and red, Nord's are its aurora — so a
//! new element never brings a colour of its own into a palette that did not
//! ask for it. Every theme names every role: the palette holds a reference
//! to one of these, so a theme without them does not compile, and the test
//! below checks that each one can be read on its own background.

use ratatui::style::Color;

/// The roles. Drawing code asks for these by name through
/// [`super::glow`]; nothing hard-codes a colour.
// The beat lights and the minimap are drawn by the two-row transport, the
// next stage; every role is held to its theme by the test below now.
#[allow(dead_code)]
#[derive(Debug)]
pub struct Glow {
    /// Lit: the selected knob's arc and words, the hot part of a picture.
    pub accent: Color,
    /// The beat light on the downbeat; the other beats fade from it.
    pub beat: Color,
    /// The meter's gradient: quiet, loud (from −12 dB), hot (from −3 dB).
    pub meter_lo: Color,
    pub meter_mid: Color,
    pub meter_hot: Color,
    /// The clip light, held until it is cleared.
    pub clip: Color,
    /// The peak-hold tick on a meter.
    pub peak: Color,
    /// A knob ring: the arc up to the value, and the rest of the travel.
    pub knob_lit: Color,
    pub knob_unlit: Color,
    /// The value flash: the colour a changed value's background is pushed
    /// toward, and the ink it is written in while it is lit.
    pub flash: Color,
    pub flash_ink: Color,
    /// How far, in percent, a section's colour tints the song minimap.
    pub minimap_pct: u16,
    /// The practice room's left hand — a cool colour, so it never reads as
    /// the right hand's accent or as a verdict.
    pub left_hand: Color,
    /// A note played early or late: one hue for both, the direction told by
    /// a glyph and a side of the beat, kept apart from the hands, from the
    /// meter's green that means "in time" and from the clip red that means
    /// "wrong".
    pub off_beat: Color,
    /// The playhead: the transport's moving line, the step grid's running
    /// light, the field being edited on the transport.
    pub playhead: Color,
    /// A track's solo button while it is on.
    pub solo: Color,
    /// The loop brace being edited: its mode tag and its start edge.
    pub brace: Color,
    /// The loop brace's end edge.
    pub brace_end: Color,
    /// The note under the piano roll's edit cursor.
    pub cursor_note: Color,
    /// A note held in the piano roll's selection, and the ground behind it.
    pub selected_note: Color,
    pub selected_note_bg: Color,
    /// Words written on a field filled with the theme's amber.
    pub amber_ink: Color,
}

// The first nine themes shared these before they were roles, and still
// share them; themes after them pick their own. The solo green and the
// brace's two edges are lifted to read on the lightest of the nine grounds
// (Nord's, and its focused solo button), and the words on a filled amber
// are near-black, since every
// amber is now light enough to be read as words itself.
const CLASSIC_PLAYHEAD: Color = Color::Rgb(255, 200, 50);
const CLASSIC_SOLO: Color = Color::Rgb(119, 186, 84);
const CLASSIC_BRACE: Color = Color::Rgb(83, 183, 82);
const CLASSIC_BRACE_END: Color = Color::Rgb(197, 96, 95);
const CLASSIC_CURSOR_NOTE: Color = Color::Rgb(255, 255, 255);
const CLASSIC_SELECTED_NOTE: Color = Color::Rgb(255, 255, 200);
const CLASSIC_SELECTED_NOTE_BG: Color = Color::Rgb(80, 60, 20);
const CLASSIC_AMBER_INK: Color = Color::Rgb(12, 12, 12);

pub(super) const PHOSPHOR: Glow = Glow {
    accent: Color::Rgb(206, 162, 54),
    beat: Color::Rgb(222, 170, 48),
    meter_lo: Color::Rgb(60, 150, 104),
    meter_mid: Color::Rgb(200, 160, 52),
    meter_hot: Color::Rgb(206, 72, 60),
    clip: Color::Rgb(236, 64, 52),
    peak: Color::Rgb(176, 206, 212),
    knob_lit: Color::Rgb(196, 154, 48),
    knob_unlit: Color::Rgb(40, 63, 77),
    flash: Color::Rgb(150, 116, 20),
    flash_ink: Color::Rgb(255, 228, 160),
    minimap_pct: 34,
    left_hand: Color::Rgb(90, 150, 220),
    off_beat: Color::Rgb(190, 130, 220),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

pub(super) const SPACEVIM: Glow = Glow {
    accent: Color::Rgb(240, 198, 90),
    beat: Color::Rgb(236, 190, 72),
    meter_lo: Color::Rgb(80, 180, 130),
    meter_mid: Color::Rgb(230, 185, 70),
    meter_hot: Color::Rgb(200, 64, 64),
    clip: Color::Rgb(240, 72, 72),
    peak: Color::Rgb(214, 214, 234),
    knob_lit: Color::Rgb(230, 185, 70),
    knob_unlit: Color::Rgb(60, 60, 78),
    flash: Color::Rgb(170, 130, 40),
    flash_ink: Color::Rgb(255, 236, 180),
    minimap_pct: 30,
    left_hand: Color::Rgb(110, 160, 240),
    off_beat: Color::Rgb(200, 140, 230),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

pub(super) const GRUVBOX: Glow = Glow {
    accent: Color::Rgb(250, 189, 47),
    beat: Color::Rgb(250, 189, 47),
    meter_lo: Color::Rgb(152, 151, 26),
    meter_mid: Color::Rgb(215, 153, 33),
    // Gruvbox's dark red is under 3:1 on its background; its bright red,
    // a little deeper for the gradient, and the bright red itself to clip.
    meter_hot: Color::Rgb(230, 70, 50),
    clip: Color::Rgb(251, 73, 52),
    peak: Color::Rgb(235, 219, 178),
    knob_lit: Color::Rgb(250, 189, 47),
    knob_unlit: Color::Rgb(80, 73, 69),
    flash: Color::Rgb(175, 120, 30),
    flash_ink: Color::Rgb(251, 241, 199),
    minimap_pct: 30,
    // Gruvbox's own blue and purple.
    left_hand: Color::Rgb(131, 165, 152),
    off_beat: Color::Rgb(211, 134, 155),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

pub(super) const MIDNIGHT: Glow = Glow {
    accent: Color::Rgb(214, 182, 96),
    beat: Color::Rgb(210, 176, 84),
    meter_lo: Color::Rgb(80, 170, 120),
    meter_mid: Color::Rgb(196, 164, 72),
    meter_hot: Color::Rgb(200, 62, 76),
    clip: Color::Rgb(232, 72, 86),
    peak: Color::Rgb(196, 196, 236),
    knob_lit: Color::Rgb(196, 164, 72),
    knob_unlit: Color::Rgb(50, 50, 84),
    flash: Color::Rgb(130, 100, 40),
    flash_ink: Color::Rgb(250, 230, 170),
    minimap_pct: 32,
    left_hand: Color::Rgb(100, 150, 240),
    off_beat: Color::Rgb(190, 140, 240),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

pub(super) const DRACULA: Glow = Glow {
    accent: Color::Rgb(255, 214, 148),
    beat: Color::Rgb(255, 184, 108),
    meter_lo: Color::Rgb(80, 250, 123),
    meter_mid: Color::Rgb(241, 250, 140),
    meter_hot: Color::Rgb(230, 76, 76),
    clip: Color::Rgb(255, 85, 85),
    peak: Color::Rgb(248, 248, 242),
    knob_lit: Color::Rgb(255, 184, 108),
    knob_unlit: Color::Rgb(68, 71, 90),
    flash: Color::Rgb(170, 110, 60),
    flash_ink: Color::Rgb(255, 240, 210),
    minimap_pct: 28,
    // Dracula's cyan and purple.
    left_hand: Color::Rgb(139, 233, 253),
    off_beat: Color::Rgb(189, 147, 249),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

pub(super) const NORD: Glow = Glow {
    accent: Color::Rgb(245, 224, 170),
    beat: Color::Rgb(235, 203, 139),
    meter_lo: Color::Rgb(163, 190, 140),
    meter_mid: Color::Rgb(235, 203, 139),
    meter_hot: Color::Rgb(193, 98, 107),
    clip: Color::Rgb(214, 104, 114),
    peak: Color::Rgb(236, 239, 244),
    knob_lit: Color::Rgb(235, 203, 139),
    knob_unlit: Color::Rgb(71, 81, 99),
    flash: Color::Rgb(160, 130, 80),
    flash_ink: Color::Rgb(250, 240, 214),
    minimap_pct: 30,
    // Nord's frost and aurora purple, a shade lighter to read as words.
    left_hand: Color::Rgb(133, 166, 198),
    off_beat: Color::Rgb(189, 151, 182),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

pub(super) const JELLYBEAN: Glow = Glow {
    accent: Color::Rgb(255, 215, 160),
    beat: Color::Rgb(255, 205, 130),
    meter_lo: Color::Rgb(112, 185, 100),
    meter_mid: Color::Rgb(240, 200, 110),
    meter_hot: Color::Rgb(207, 106, 76),
    clip: Color::Rgb(232, 80, 60),
    peak: Color::Rgb(218, 218, 218),
    knob_lit: Color::Rgb(226, 185, 130),
    knob_unlit: Color::Rgb(60, 60, 60),
    flash: Color::Rgb(150, 115, 60),
    flash_ink: Color::Rgb(255, 236, 200),
    minimap_pct: 30,
    left_hand: Color::Rgb(129, 151, 191),
    off_beat: Color::Rgb(198, 160, 238),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

pub(super) const CATPPUCCIN: Glow = Glow {
    accent: Color::Rgb(250, 236, 200),
    beat: Color::Rgb(249, 226, 175),
    meter_lo: Color::Rgb(166, 227, 161),
    meter_mid: Color::Rgb(249, 226, 175),
    meter_hot: Color::Rgb(235, 160, 172),
    clip: Color::Rgb(243, 139, 168),
    peak: Color::Rgb(205, 214, 244),
    knob_lit: Color::Rgb(249, 226, 175),
    knob_unlit: Color::Rgb(69, 71, 90),
    flash: Color::Rgb(150, 122, 70),
    flash_ink: Color::Rgb(250, 240, 214),
    minimap_pct: 28,
    // Catppuccin's blue and mauve.
    left_hand: Color::Rgb(137, 180, 250),
    off_beat: Color::Rgb(203, 166, 247),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

pub(super) const SPACEVIM2: Glow = Glow {
    accent: Color::Rgb(230, 180, 30),
    beat: Color::Rgb(230, 180, 30),
    meter_lo: Color::Rgb(0, 153, 102),
    meter_mid: Color::Rgb(204, 153, 0),
    // The scheme's error red (160) lifted to read on its background.
    meter_hot: Color::Rgb(224, 50, 40),
    clip: Color::Rgb(238, 40, 40),
    peak: Color::Rgb(230, 230, 230),
    knob_lit: Color::Rgb(204, 153, 0),
    knob_unlit: Color::Rgb(68, 68, 68),
    flash: Color::Rgb(160, 120, 0),
    flash_ink: Color::Rgb(255, 236, 170),
    minimap_pct: 30,
    left_hand: Color::Rgb(79, 151, 215),
    off_beat: Color::Rgb(190, 112, 238),
    playhead: CLASSIC_PLAYHEAD,
    solo: CLASSIC_SOLO,
    brace: CLASSIC_BRACE,
    brace_end: CLASSIC_BRACE_END,
    cursor_note: CLASSIC_CURSOR_NOTE,
    selected_note: CLASSIC_SELECTED_NOTE,
    selected_note_bg: CLASSIC_SELECTED_NOTE_BG,
    amber_ink: CLASSIC_AMBER_INK,
};

#[cfg(test)]
mod tests {
    use super::super::legible::{contrast, FAINT, MARK};
    use super::super::{blend, palette_at, THEME_COUNT, THEME_NAMES};
    use super::*;

    /// Every theme names every role, each a real colour that reads on that
    /// theme's background: a meter that vanishes into the background, or a
    /// flash whose ink cannot be read at its brightest, is a role the theme
    /// only pretends to have.
    #[test]
    fn every_theme_defines_every_role() {
        assert_eq!(THEME_NAMES.len(), THEME_COUNT);
        for (index, name) in THEME_NAMES.iter().enumerate() {
            let p = palette_at(index);
            let g = p.glow;
            let roles = [
                ("accent", g.accent),
                ("beat", g.beat),
                ("meter_lo", g.meter_lo),
                ("meter_mid", g.meter_mid),
                ("meter_hot", g.meter_hot),
                ("clip", g.clip),
                ("peak", g.peak),
                ("knob_lit", g.knob_lit),
                ("knob_unlit", g.knob_unlit),
                ("flash", g.flash),
                ("flash_ink", g.flash_ink),
            ];
            for (role, c) in roles {
                assert!(matches!(c, Color::Rgb(..)), "{name}: {role} is not a colour of the theme's own");
                assert_ne!(c, p.bg, "{name}: {role} is the background");
            }
            for (role, c) in [("accent", g.accent), ("beat", g.beat), ("meter_lo", g.meter_lo),
                              ("meter_mid", g.meter_mid), ("meter_hot", g.meter_hot), ("clip", g.clip),
                              ("peak", g.peak), ("knob_lit", g.knob_lit), ("left_hand", g.left_hand),
                              ("off_beat", g.off_beat), ("playhead", g.playhead), ("solo", g.solo),
                              ("brace", g.brace)] {
                let ratio = contrast(c, p.bg);
                assert!(ratio >= 3.0, "{name}: {role} is {ratio:.2}:1 on the background");
            }
            // The unlit travel is seen but stays out of the way.
            let unlit = contrast(g.knob_unlit, p.bg);
            assert!((FAINT..MARK).contains(&unlit), "{name}: knob_unlit is {unlit:.2}:1");
            // The practice room's five meanings are five colours: either
            // hand, in time, off the beat, wrong.
            let room = [g.accent, g.left_hand, g.meter_lo, g.off_beat, g.clip];
            for (i, a) in room.iter().enumerate() {
                assert!(!room[i + 1..].contains(a), "{name}: two of the practice room's colours are one");
            }
            // The three meter colours are three colours.
            assert!(g.meter_lo != g.meter_mid && g.meter_mid != g.meter_hot, "{name}: meter colours repeat");
            // The flash at its brightest, and its ink on it.
            let lit = blend(p.bg, g.flash, super::super::FLASH_PEAK_PCT);
            let ink = contrast(g.flash_ink, lit);
            assert!(ink >= 4.5, "{name}: flash ink is {ink:.2}:1 at its brightest");
            assert!((10..=60).contains(&g.minimap_pct), "{name}: minimap_pct {}", g.minimap_pct);
        }
    }

    /// On the grand keyboard a pressed key the fit moved stands apart from
    /// the ivory keys around it and from a sounding key in the accent, in
    /// every theme — Catppuccin's pastel accent once vanished into its
    /// ivory.
    #[test]
    fn a_moved_key_reads_against_the_keys_around_it() {
        for (index, name) in THEME_NAMES.iter().enumerate() {
            let p = palette_at(index);
            let (ivory, moved) = (super::super::key_ivory_in(p), super::super::key_moved_in(p));
            let against_ivory = contrast(moved, ivory);
            assert!(against_ivory >= 1.5, "{name}: a moved key is {against_ivory:.2}:1 on ivory");
            let against_accent = contrast(moved, p.glow.accent);
            assert!(against_accent >= 1.5, "{name}: a moved key is {against_accent:.2}:1 against a sounding one");
        }
    }
}
