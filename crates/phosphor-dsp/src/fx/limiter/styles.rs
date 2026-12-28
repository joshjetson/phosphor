//! The four styles: how far the limiter looks ahead, how long it holds a
//! reduction after a peak, and how it lets go.
//!
//! A style is a macro, the compressor's pattern: recalling one writes the
//! `release` control to the style's own time, and the look-ahead, the hold
//! and the release's shape — which have no knobs — come from the style
//! alone. A player who moves `release` keeps the style's other three and
//! the panel says `·edited`. Four that sound different rather than eight
//! that need explaining; the measured differences are in the module docs.

use super::super::sound_table;
use super::params::{style_index, PARAM_RELEASE, PARAM_STYLE};

/// How a style lets go of a reduction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Recovery {
    /// Back towards no reduction at the `release` time, whatever came
    /// before: the same pull after a snare as after a long loud passage.
    Fixed,
    /// Quickly — at the `release` time — back to the reduction the music has
    /// been asking for lately, then slowly, over `slow_ms`, the rest of the
    /// way: a transient is let go of at once, a loud chorus is not pumped.
    Auto { slow_ms: f32 },
}

/// One style's settings.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub name: &'static str,
    /// The attack's whole ramp, in milliseconds: how far ahead of a peak the
    /// gain starts down.
    pub look_ms: f32,
    /// How long a reduction is held after a peak, in milliseconds, before it
    /// starts to let go. Half a bass cycle or more and the gain cannot ride
    /// the waveform: that is what keeps a limited bass undistorted.
    pub hold_ms: f32,
    /// The `release` the style writes, in milliseconds.
    pub release_ms: f32,
    pub recovery: Recovery,
}

/// Every style, in the order of the `style` switch. The first is the
/// factory setting.
pub const STYLES: [Style; 4] = [
    // Holds through a 25 Hz half-cycle and takes four milliseconds to come
    // down: a bass is never ridden, a transient never clicked. The master's
    // style and anything that must stay itself.
    Style { name: "clean", look_ms: 4.0, hold_ms: 20.0, release_ms: 100.0, recovery: Recovery::Auto { slow_ms: 2000.0 } },
    // Shorter all round: a little louder, the drums' fronts kept sharp, a
    // little movement in the lows. Drums, buses, a louder master.
    Style { name: "punch", look_ms: 1.5, hold_ms: 5.0, release_ms: 40.0, recovery: Recovery::Auto { slow_ms: 1000.0 } },
    // As fast as it can be and still not overshoot: the most level, with some
    // grit in the bass as its price. Pairs with the clipper.
    Style { name: "loud", look_ms: 0.5, hold_ms: 1.0, release_ms: 25.0, recovery: Recovery::Fixed },
    // No hold and a slow fixed release: the gain breathes with the beat, the
    // audible pump of a bus compressor pushed into a wall.
    Style { name: "glue", look_ms: 4.0, hold_ms: 0.0, release_ms: 200.0, recovery: Recovery::Fixed },
];

impl Style {
    /// Every control this style sets, with its value.
    fn settings(&self) -> [(usize, f32); 1] {
        [(PARAM_RELEASE, self.release_ms)]
    }
}

/// The style a parameter vector names.
#[must_use]
pub fn style_of(params: &[f32]) -> &'static Style {
    &STYLES[style_index(params.get(PARAM_STYLE).copied().unwrap_or(0.0))]
}

/// Write style `index` into a parameter vector: the switch, and the release
/// it brings.
pub fn recall(index: usize, params: &mut [f32]) {
    if let Some(style) = STYLES.get(index) {
        sound_table::write(params, PARAM_STYLE, index, &style.settings());
    }
}

/// Whether the release is still the one the style wrote — what lets the
/// panel say `clean` rather than `clean ·edited`.
#[must_use]
pub fn matches_style(params: &[f32]) -> bool {
    STYLES.get(sound_table::chosen(params, PARAM_STYLE)).is_some_and(|style| sound_table::holds(params, &style.settings()))
}
