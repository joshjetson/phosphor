//! A pattern on a clip: the text, the notes it made, and a new pattern
//! landing on a bar line while the old one plays.

use phosphor_core::clip::NoteSnapshot;

use super::{Pattern, PatternError};
use crate::state::Clip;

/// A clip's pattern: what was typed, and a stamp of the notes it made —
/// see the module notes on why the stamp, not the text, says whether the
/// clip is still a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternSource {
    pub text: String,
    stamp: u64,
}

impl PatternSource {
    /// `text`, as the pattern that made `notes`.
    #[must_use]
    pub fn of(text: &str, notes: &[NoteSnapshot]) -> Self {
        Self { text: text.to_string(), stamp: stamp(notes) }
    }

    /// Whether `notes` are still the ones this text made.
    #[must_use]
    pub fn holds(&self, notes: &[NoteSnapshot]) -> bool {
        stamp(notes) == self.stamp
    }
}

/// The notes as one number, the same in whatever order they are held — a
/// sort somewhere else must not turn a pattern into a plain clip.
fn stamp(notes: &[NoteSnapshot]) -> u64 {
    notes.iter().fold(notes.len() as u64, |sum, n| {
        let fields = [
            u64::from(n.note),
            u64::from(n.velocity),
            n.start_tick as u64,
            n.duration_ticks as u64,
            u64::from(n.muted),
            u64::from(n.chance),
        ];
        let one = fields.iter().fold(0x243F_6A88_85A3_08D3_u64, |h, &f| super::mix(h ^ f));
        sum.wrapping_add(one)
    })
}

impl Clip {
    /// The clip's pattern text, while its notes are still the ones the text
    /// made. A pass over the notes on a pattern clip — what the lanes and
    /// the roll already make to draw them each frame — and nothing on any
    /// other clip.
    #[must_use]
    pub fn pattern_text(&self) -> Option<&str> {
        self.pattern.as_ref().filter(|p| p.holds(&self.notes)).map(|p| p.text.as_str())
    }

    /// Whether the clip is a pattern clip: its notes come from its text.
    #[must_use]
    pub fn is_pattern(&self) -> bool {
        self.pattern_text().is_some()
    }

    /// Make the clip play `pattern`, typed as `text`, with bars `bar`
    /// ticks long: its notes replaced by the pattern's, looped on one time
    /// round when the clip holds one. Its recorded controllers, its groove
    /// and its place stay.
    pub fn set_pattern(&mut self, text: &str, pattern: &Pattern, bar: i64) -> Result<(), PatternError> {
        let (notes, looped) = pattern.notes(bar, self.length_ticks)?;
        self.pattern = Some(PatternSource::of(text, &notes));
        self.notes = notes;
        self.hidden_notes.clear();
        self.loop_ticks = looped;
        self.has_content = true;
        Ok(())
    }

    /// A new clip of `pattern` at `start`: whole times round, at least
    /// [`super::NEW_CLIP_BARS`] bars.
    pub fn of_pattern(start: i64, text: &str, pattern: &Pattern, bar: i64) -> Result<Self, PatternError> {
        let mut clip = Self::of_notes(start, pattern.new_clip_bars() * bar, Vec::new());
        clip.set_pattern(text, pattern, bar)?;
        Ok(clip)
    }

    /// Print the pattern: the clip keeps its notes and becomes an ordinary
    /// clip to edit by hand. Answers whether there was a pattern to print.
    pub fn print_pattern(&mut self) -> bool {
        self.pattern.take().is_some()
    }
}

/// What the engine plays while a new pattern waits for its bar line: `old`
/// up to song tick `land_at`, `new` from there — both the same clip, before
/// and after. Laid out whole, unlooped, so the seam can fall anywhere; a
/// note of the old pattern still ringing at the seam stops there, as a
/// clip launched in a session view cuts the one before it.
#[must_use]
pub fn landing(old: &Clip, new: &Clip, land_at: i64) -> Clip {
    let seam = land_at - new.start_tick;
    let before = old.tiled_notes().filter(|n| n.start_tick < seam).map(|mut n| {
        n.duration_ticks = n.duration_ticks.min(seam - n.start_tick).max(1);
        n
    });
    let after = new.tiled_notes().filter(|n| n.start_tick >= seam);
    Clip {
        notes: before.chain(after).collect(),
        hidden_notes: Vec::new(),
        loop_ticks: None,
        pattern: None,
        ..new.clone()
    }
}
