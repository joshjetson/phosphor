//! The first-run tour: six small cards naming the keys a new player needs
//! first — the Space menu, adding a track, the computer keyboard, play and
//! record, the library and help.
//!
//! It comes up by itself once, on the very first launch on a computer, and
//! again whenever the player picks "tour" in help. A first launch is one
//! with no settings file and no "what's new" ever seen: a player updating
//! from an earlier version has one or the other, and a beginner's tour
//! would only be in their way.
//!
//! The cards are passive: while one is up only the tour's own keys work,
//! so a key pressed to try what a card says cannot open a menu behind it
//! and lose the player's place. The words, the steps and the keys live
//! here, away from the screen; the front end draws them and routes keys.

use serde_json::Value;

/// One card: a title and up to three lines, each short enough that the
/// card is whole in a 60-column terminal (56 columns of text inside its
/// border and padding).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub title: &'static str,
    pub lines: &'static [&'static str],
}

/// The widest line a card holds, so it fits a 60-column terminal.
pub const LINE_MAX: usize = 56;

/// The cards, in order. Each key named here is one the README and the help
/// cards name; the order follows what a new player does first — find the
/// menu, add a track, hear it (most have no MIDI keyboard to hand), record
/// it, then find more sounds and the help.
pub const STEPS: &[Step] = &[
    Step {
        title: "Welcome to Phosphor",
        lines: &[
            "Six short cards with the keys you need first.",
            "Move with h j k l or the arrows. Enter picks.",
            "Esc backs out. u undoes, Ctrl+R redoes.",
        ],
    },
    Step {
        title: "Space opens everything",
        lines: &[
            "Press Space for the menu: every action, by letter.",
            "Space then / searches: type a word, Enter runs it.",
            "It finds every key in help too. Esc closes the menu.",
        ],
    },
    Step {
        title: "Add a track",
        lines: &[
            "Space then small a opens the add browser.",
            "Synths, drum kits, samplers, plugins, audio tracks.",
            "j/k pick one, Enter adds it, armed and ready to play.",
        ],
    },
    Step {
        title: "No MIDI keyboard?",
        lines: &[
            "Ctrl+K turns your letters into piano keys.",
            "a s d f g h j k l are the white keys, a is middle C.",
            "z/x change octave. Esc or Ctrl+K again leaves.",
        ],
    },
    Step {
        title: "Play and record",
        lines: &[
            "Space twice plays and stops. Space then 0: bar 1.",
            "Space then r turns record on; Space twice rolls.",
            "Played something good? Space then capital K keeps it.",
        ],
    },
    Step {
        title: "Sounds and help",
        lines: &[
            "Space then capital L searches every sound by name.",
            "Space then h is help: every part of Phosphor.",
            "This tour is the first topic there. Enter finishes.",
        ],
    },
];

/// The `config.json` key that says the tour has been seen.
const PREF: &str = "tour";

/// The tour while it is up: which card, and where it was opened from.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tour {
    step: Option<usize>,
    /// Opened from help: ending it goes back to the help list, one level
    /// out, as Esc does everywhere else.
    from_help: bool,
}

/// How the tour came to an end, for the words the bottom bar says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Enter on the last card.
    Finished,
    /// Esc on any card.
    Closed,
}

impl Ended {
    /// What the bottom bar says: what happened, and how to get it back —
    /// unless it was opened from help, where the list it came from is back
    /// on the screen and says so itself.
    #[must_use]
    pub fn words(self, from_help: bool) -> &'static str {
        match (self, from_help) {
            (Self::Finished, false) => "tour done \u{b7} Space then h brings it back",
            (Self::Closed, false) => "tour closed \u{b7} it's in help: Space then h",
            (Self::Finished, true) => "tour done",
            (Self::Closed, true) => "tour closed",
        }
    }
}

impl Tour {
    /// Put the first card up. `from_help` says whether help opened it.
    pub fn start(&mut self, from_help: bool) {
        self.step = Some(0);
        self.from_help = from_help;
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        self.step.is_some()
    }

    /// Whether help opened it, so ending it goes back there.
    #[must_use]
    pub fn from_help(&self) -> bool {
        self.from_help
    }

    /// The card on the screen, with its place: `(index, step)`.
    #[must_use]
    pub fn current(&self) -> Option<(usize, &'static Step)> {
        let i = self.step?;
        STEPS.get(i).map(|step| (i, step))
    }

    /// The next card, or the end after the last one.
    pub fn advance(&mut self) -> Option<Ended> {
        let i = self.step?;
        if i + 1 < STEPS.len() {
            self.step = Some(i + 1);
            None
        } else {
            self.step = None;
            Some(Ended::Finished)
        }
    }

    /// The card before; nothing on the first.
    pub fn back(&mut self) {
        if let Some(i) = self.step {
            self.step = Some(i.saturating_sub(1));
        }
    }

    /// Esc: the tour ends wherever it is.
    pub fn close(&mut self) -> Option<Ended> {
        self.step.take().map(|_| Ended::Closed)
    }

    /// The keys this card answers, for its footer and the bottom bar —
    /// one list, so the two never disagree.
    #[must_use]
    pub fn keys(&self) -> &'static [(&'static str, &'static str)] {
        match self.step {
            Some(0) => &[("enter", "next"), ("esc", "end tour")],
            Some(i) if i + 1 == STEPS.len() => &[("enter", "finish"), ("h", "back"), ("esc", "end tour")],
            _ => &[("enter", "next"), ("h", "back"), ("esc", "end tour")],
        }
    }
}

/// Whether this launch is the very first on this computer: no settings
/// file yet, and no "what's new" card ever dismissed. Only the real launch
/// asks; a test build's folders are its own (see [`crate::paths`]).
#[must_use]
pub fn first_launch() -> bool {
    let no_settings = crate::config::config_file().is_some_and(|file| !file.exists());
    no_settings && crate::config::read(PREF).is_none() && crate::whats_new::read_last_seen().is_none()
}

/// Remember that the tour has been shown, and that the newest version's
/// news needs no card: a new player has just been shown around, and the
/// "what's new" card on the next launch would be news of nothing they
/// knew before. Written when the first card comes up rather than when the
/// last goes, so a player who quits on the second card is not walked
/// through it again; help brings it back. Through the settings file's
/// safe write, and the last-seen file's.
pub fn mark_shown(version: &str) {
    crate::config::write(PREF, Value::from("shown"));
    if crate::whats_new::read_last_seen().is_none() {
        crate::whats_new::write_last_seen(version);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_most_six_cards_and_every_line_fits_sixty_columns() {
        assert!(!STEPS.is_empty() && STEPS.len() <= 6);
        for step in STEPS {
            assert!(step.title.chars().count() <= 24, "{:?}", step.title);
            assert!(!step.lines.is_empty() && step.lines.len() <= 3, "{:?}", step.title);
            for line in step.lines {
                assert!(line.chars().count() <= LINE_MAX, "{line:?} is wider than {LINE_MAX}");
            }
        }
    }

    #[test]
    fn enter_walks_every_card_and_finishes_on_the_last() {
        let mut tour = Tour::default();
        assert!(!tour.is_open());
        tour.start(false);
        for i in 0..STEPS.len() - 1 {
            assert_eq!(tour.current().map(|(at, _)| at), Some(i));
            assert_eq!(tour.advance(), None);
        }
        assert_eq!(tour.advance(), Some(Ended::Finished));
        assert!(!tour.is_open());
        // Nothing more to finish once it has ended.
        assert_eq!(tour.advance(), None);
        assert_eq!(tour.close(), None);
    }

    #[test]
    fn back_stops_at_the_first_card_and_esc_ends_anywhere() {
        let mut tour = Tour::default();
        tour.start(true);
        tour.back();
        assert_eq!(tour.current().map(|(at, _)| at), Some(0));
        tour.advance();
        tour.advance();
        tour.back();
        assert_eq!(tour.current().map(|(at, _)| at), Some(1));
        assert!(tour.from_help());
        assert_eq!(tour.close(), Some(Ended::Closed));
        assert!(!tour.is_open());
    }

    #[test]
    fn the_first_card_has_no_back_and_the_last_says_finish() {
        let mut tour = Tour::default();
        tour.start(false);
        assert!(!tour.keys().iter().any(|(key, _)| *key == "h"));
        while tour.current().is_some_and(|(at, _)| at + 1 < STEPS.len()) {
            tour.advance();
        }
        assert!(tour.keys().contains(&("enter", "finish")));
    }

    /// The closing words fit the smallest terminal.
    #[test]
    fn the_closing_words_fit_sixty_columns() {
        for ended in [Ended::Finished, Ended::Closed] {
            for from_help in [false, true] {
                assert!(ended.words(from_help).chars().count() <= 60);
            }
        }
    }
}
