//! Finding a control on a long plugin panel by typing its name.
//!
//! A plugin can have hundreds of controls, and `j`/`k` through them is no
//! way to reach the one wanted. `/` on a plugin's panel starts a search:
//! each letter typed moves the cursor to the first control whose name has
//! what was typed in it, the arrows go to the next or the one before, Enter
//! keeps the cursor where it is and Esc puts it back where it started.

/// A search under way on a plugin's panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlSearch {
    /// What has been typed.
    pub text: String,
    /// Where the cursor was when the search began — where Esc puts it.
    pub origin: usize,
}

impl ControlSearch {
    #[must_use]
    pub fn new(origin: usize) -> Self {
        Self { text: String::new(), origin }
    }

    /// The control a search for the text lands on among `names`: the first
    /// match at or after `from` going `forward`, or before it going back,
    /// wrapping round. `None` when nothing matches.
    #[must_use]
    pub fn find<S: AsRef<str>>(&self, names: &[S], from: usize, forward: bool) -> Option<usize> {
        let wanted = self.text.to_lowercase();
        let len = names.len();
        if len == 0 {
            return None;
        }
        let hits = |i: &usize| names[*i].as_ref().to_lowercase().contains(&wanted);
        let from = from.min(len - 1);
        if forward {
            (from..len).chain(0..from).find(hits)
        } else {
            (0..=from).rev().chain((from + 1..len).rev()).find(hits)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_finds_the_first_control_with_the_name_and_wraps() {
        let names = ["Cutoff", "Resonance", "Env Cutoff", "Mix"];
        let mut search = ControlSearch::new(3);
        search.text = "cut".into();
        assert_eq!(search.find(&names, 0, true), Some(0));
        assert_eq!(search.find(&names, 1, true), Some(2), "the next one along");
        assert_eq!(search.find(&names, 3, true), Some(0), "round from the end");
        assert_eq!(search.find(&names, 1, false), Some(0), "the one before");
        search.text = "drive".into();
        assert_eq!(search.find(&names, 0, true), None);
    }
}
