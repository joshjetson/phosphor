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
    let (words, style) = match cached_words(nav.input_modal.value(), voice, narrow) {
        Ok(words) => (words, theme::dim()),
        Err(words) => (words, Style::default().fg(theme::rec_active_val())),
    };
    let words: String = words.chars().take(usize::from(width)).collect();
    Line::from(Span::styled(words, style))
}

type Reading = Result<String, String>;

thread_local! {
    /// The last text read and what it said. Reading a pattern plays it
    /// through, which a dense line makes slow; the field is drawn every
    /// frame but changes only on a key, so it is read once a change.
    static LAST: std::cell::RefCell<Option<(String, Voice, bool, Reading)>> = const { std::cell::RefCell::new(None) };
}

fn cached_words(text: &str, voice: Voice, narrow: bool) -> Reading {
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some((t, v, n, words)) = last.as_ref() {
            if t == text && *v == voice && *n == narrow {
                return words.clone();
            }
        }
        let words = field_words(text, &voice, narrow);
        *last = Some((text.to_string(), voice, narrow, words.clone()));
        words
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dense line is read once, then answered from the cache each frame;
    /// a new letter, another instrument or a narrower box reads afresh.
    #[test]
    fn the_field_reads_a_line_once_not_every_frame() {
        let dense = format!("[{}]", "hh*128 ".repeat(8));
        let said = cached_words(&dense, Voice::Drums(None), false);
        // What was kept is swapped for a mark no reading could give: the
        // frames that follow answer with the mark, so none read the line.
        let mark: Reading = Ok("kept".to_string());
        LAST.with(|last| last.borrow_mut().as_mut().expect("the reading was kept").3 = mark.clone());
        for _ in 0..50 {
            assert_eq!(cached_words(&dense, Voice::Drums(None), false), mark, "a frame read the line again");
        }
        assert_ne!(said, mark);
        assert!(cached_words("bd", Voice::Drums(None), false).is_ok());
        assert!(cached_words("bd", Voice::Keys, false).is_err(), "another instrument reads afresh");
        assert_eq!(cached_words("bd ]", Voice::Drums(None), true), Err("`]` without `[` at col 4".to_string()));
    }
}
