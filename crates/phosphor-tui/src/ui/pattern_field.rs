//! The pattern field's own words: whose pattern it is, and — read afresh
//! each frame as it is typed — how it would play or why it would not.

use ratatui::style::Style;
use ratatui::text::{Line, Span};

use phosphor_app::pattern_clip::{field_words, Voice};

use crate::state::NavState;
use crate::theme;

/// " pattern · clip 3 " on a clip, " new pattern · Drums " for a new one.
pub(super) fn title(nav: &NavState, track: usize, clip: Option<usize>) -> String {
    let t = nav.tracks.get(track);
    match clip.and_then(|c| t?.clips.get(c)) {
        Some(c) => format!(" pattern \u{b7} clip {} ", c.number),
        None => format!(" new pattern \u{b7} {} ", t.map_or("", |t| t.name.as_str())),
    }
}

/// The line under the field: "6 notes a bar" dim, or the refusal in red,
/// short of its hint when the box is narrow.
pub(super) fn status(nav: &NavState, track: usize, width: u16) -> Line<'static> {
    let Some(voice) = nav.tracks.get(track).and_then(Voice::of_track) else { return Line::from("") };
    let narrow = width < 60;
    let (words, style) = match field_words(nav.input_modal.value(), &voice, narrow) {
        Ok(words) => (words, theme::dim()),
        Err(words) => (words, Style::default().fg(theme::rec_active_val())),
    };
    let words: String = words.chars().take(usize::from(width)).collect();
    Line::from(Span::styled(words, style))
}
