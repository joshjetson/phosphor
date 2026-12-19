//! The Space menu's search: `/`, then letters, and the menu lists every
//! action whose name or description has them, then every key in the help
//! topics whose keys or words do. Enter runs an action, or opens the topic
//! that explains a key at that key's line.
//!
//! On the sheet a letter runs its action at once — Space p plays — so
//! typing to narrow it waits for `/`, where every letter types.

use super::{SpaceMenu, SpaceMenuSection, HelpLine, HELP_TOPICS, SPACE_ACTIONS};

/// One thing a search turned up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceHit {
    /// A row of [`SPACE_ACTIONS`].
    Action(usize),
    /// A key on a help card: the topic, and the line on it.
    Key { topic: usize, line: usize },
}

/// Whether `text` holds `wanted`, already lower case, any case — the add
/// browser's own match, so the two searches answer a word alike.
fn has(text: &str, wanted: &str) -> bool {
    super::add_browser::filter::find(text, wanted).is_some()
}

impl SpaceMenu {
    /// `/`: start searching, from an empty line.
    pub fn start_search(&mut self) {
        self.search = Some(String::new());
        self.section = SpaceMenuSection::Actions;
        self.cursor = 0;
    }

    /// A letter typed into the search; the cursor goes back to the top of
    /// what is left.
    pub fn type_letter(&mut self, ch: char) {
        if let Some(text) = self.search.as_mut().filter(|_| !ch.is_control()) {
            text.push(ch);
            self.cursor = 0;
        }
    }

    /// Backspace: a letter back, or — with nothing typed — back to the
    /// sheet.
    pub fn backspace(&mut self) {
        match self.search.as_mut() {
            Some(text) if !text.is_empty() => {
                text.pop();
            }
            _ => self.search = None,
        }
        self.cursor = 0;
    }

    /// Esc while searching: clear what was typed, answering whether there
    /// was anything — with nothing, Esc closes the menu instead.
    pub fn clear_search(&mut self) -> bool {
        let had = self.search.as_ref().is_some_and(|t| !t.is_empty());
        if had {
            self.search = Some(String::new());
            self.cursor = 0;
        }
        had
    }

    /// What the search turns up, actions first. Empty before a letter is
    /// typed: the sheet above it is the whole list.
    #[must_use]
    pub fn hits(&self) -> Vec<SpaceHit> {
        let Some(text) = self.search.as_deref().filter(|t| !t.trim().is_empty()) else { return Vec::new() };
        let wanted = text.trim().to_lowercase();
        let wanted = wanted.as_str();
        let actions = SPACE_ACTIONS
            .iter()
            .enumerate()
            .filter(|(_, (_, label, desc))| has(label, wanted) || has(desc, wanted))
            .map(|(i, _)| SpaceHit::Action(i));
        let keys = HELP_TOPICS.iter().enumerate().flat_map(|(topic, card)| {
            card.body.iter().enumerate().filter_map(move |(line, l)| match l {
                HelpLine::Key(keys, does) => (has(keys, wanted) || has(does, wanted)).then_some((topic, line)),
                _ => None,
            })
        });
        actions.chain(keys.map(|(topic, line)| SpaceHit::Key { topic, line })).collect()
    }

    /// The hit under the cursor.
    #[must_use]
    pub fn hit(&self) -> Option<SpaceHit> {
        self.hits().get(self.cursor).copied()
    }

    /// Open the card a key hit is on, at that key, and put the search away.
    pub fn open_key(&mut self, topic: usize, line: usize) {
        self.search = None;
        self.section = SpaceMenuSection::Help;
        self.cursor = topic;
        self.topic = Some(topic);
        // A line of the card above the key, so its heading shows.
        self.scroll = line.saturating_sub(1).min(self.scroll_max());
    }
}

#[cfg(test)]
mod tests {
    use super::super::SPACE_GROUPS;
    use super::*;

    /// The groups take every row, in turn.
    #[test]
    fn the_groups_hold_every_action() {
        assert_eq!(SPACE_GROUPS.iter().map(|g| g.1).sum::<usize>(), SPACE_ACTIONS.len());
    }

    /// `lo` finds the loop among the actions, first, and keys in help
    /// after it; Enter on a key opens its card.
    #[test]
    fn a_search_finds_actions_then_keys() {
        let mut menu = SpaceMenu::new();
        menu.open = true;
        menu.start_search();
        assert!(menu.hits().is_empty(), "an empty search found something");
        for ch in "loop".chars() {
            menu.type_letter(ch);
        }
        let hits = menu.hits();
        let loop_row = SPACE_ACTIONS.iter().position(|a| a.1 == "loop").unwrap();
        assert_eq!(hits.first(), Some(&SpaceHit::Action(loop_row)));
        let key = hits.iter().find_map(|h| match h {
            SpaceHit::Key { topic, line } => Some((*topic, *line)),
            SpaceHit::Action(_) => None,
        });
        let (topic, line) = key.expect("no key in help mentions the loop");
        menu.open_key(topic, line);
        assert_eq!(menu.topic, Some(topic));
        assert!(menu.search.is_none());
    }

    /// Esc clears the text before it closes; backspace on nothing goes
    /// back to the sheet.
    #[test]
    fn esc_clears_then_backspace_leaves() {
        let mut menu = SpaceMenu::new();
        menu.start_search();
        menu.type_letter('x');
        assert!(menu.clear_search());
        assert!(!menu.clear_search(), "a second Esc should close the menu");
        menu.backspace();
        assert!(menu.search.is_none());
    }
}
