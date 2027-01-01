//! The computer keyboard as a MIDI keyboard: which key plays which note,
//! and when a held key's note ends.
//!
//! The layout is one string: eighteen keys of notes from the octave's C,
//! then octave down and up, velocity down and up. A keyboard that is not
//! QWERTY has the same string with its own letters — on AZERTY C# is `z` —
//! so there is no per-layout code. The system says what they are where it
//! can ([`ComputerKeys::follow`]); a learn, where the player taps them,
//! writes the string anywhere, and wins.
//!
//! A terminal that reports keys coming back up ends a note when its key
//! does. One that does not sends a held key as a press and then the
//! system's auto-repeat — a first repeat after a delay, the rest at an
//! interval — so a note is held while the repeats keep coming and ended
//! when they stop. Both numbers are learned from the repeats themselves.

use phosphor_midi::note::note_name;

/// The default layout, Ableton's and Logic's: the home row is the white
/// keys from C, the row above it the black ones, then z x c v.
pub const QWERTY: &str = "awsedftgyhujkolp;'zxcv";

/// How many of the layout's keys are notes; the four after them are
/// octave down and up, velocity down and up.
pub const NOTES: usize = 18;

pub const LAYOUT_PREF: &str = "computer_keys_layout";

/// The keys a layout cannot use: the mode lets Space and the tempo keys
/// through.
const RESERVED: &str = " +-=";

/// Starts a learn: the gap between E and F on QWERTY, QWERTZ and AZERTY
/// alike, so no learned layout may use it.
const LEARN: char = 'r';

/// Stands in a followed layout for a key that cannot play: a dead key, or
/// one the mode keeps. Space, which never gets as far as the layout.
const NO_KEY: char = ' ';

/// The velocities the velocity keys step through.
const VELOCITIES: [u8; 7] = [1, 20, 40, 60, 80, 100, 127];

const MIDDLE_C: u8 = 60;

/// The repeat timing assumed until the repeats say otherwise, in µs.
const DELAY: u64 = 500_000;
const INTERVAL: u64 = 50_000;

/// A note starting or ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    On(u8),
    Off(u8),
}

/// One key down, and what its stream of repeats has done so far.
#[derive(Debug, Clone, Copy)]
struct Down {
    key: char,
    note: u8,
    /// When it was last seen, struck or repeated (µs).
    last: u64,
    repeating: bool,
    /// The gap before a re-strike, should the next press show it was the
    /// first repeat after all.
    restruck: Option<u64>,
}

/// The mode: on or off, the layout, the octave and velocity, a learn in
/// progress, and the keys down. Timestamps are µs on any clock that only
/// goes forward.
#[derive(Debug, Clone)]
pub struct ComputerKeys {
    pub on: bool,
    pub layout: String,
    /// The player taught it the layout, so the system's is not followed.
    learned: bool,
    /// The key that starts a learn: the one in `r`'s place.
    pub learn_key: char,
    pub base: u8,
    pub velocity: u8,
    /// The keys tapped so far, while learning.
    pub learning: Option<String>,
    /// The terminal reports keys coming up: chords, and no guessing.
    pub releases: bool,
    down: Vec<Down>,
    /// The repeat delay and interval, as last seen.
    delay: u64,
    interval: u64,
}

impl ComputerKeys {
    /// Off, at middle C and velocity 100, with `saved` as the layout when
    /// it is one a learn could have made, else QWERTY.
    #[must_use]
    pub fn new(saved: Option<&str>) -> Self {
        let saved = saved
            .filter(|s| s.chars().count() == QWERTY.len() && s.char_indices().all(|(i, k)| learnable(&s[..i], k)));
        Self {
            on: false,
            layout: saved.unwrap_or(QWERTY).to_string(),
            learned: saved.is_some(),
            learn_key: LEARN,
            base: MIDDLE_C,
            velocity: 100,
            learning: None,
            releases: false,
            down: Vec::new(),
            delay: DELAY,
            interval: INTERVAL,
        }
    }

    /// Lay the keys out for a keyboard the system describes: `typed` is
    /// what each key of [`QWERTY`] types on it, then the key in `r`'s
    /// place, `None` for one that types nothing by itself. A learned layout
    /// stays as it is.
    ///
    /// A key that cannot play leaves its one note out rather than losing
    /// the rest: the last key is dead on a Spanish keyboard, and Dvorak has
    /// the tempo's `-` there. The learn moves with its place because `r` is
    /// a note on Colemak and Dvorak.
    pub fn follow(&mut self, typed: &[Option<char>]) {
        if self.learned || typed.len() != QWERTY.len() + 1 || typed.iter().all(Option::is_none) {
            return;
        }
        let mut layout = String::new();
        for key in &typed[..QWERTY.len()] {
            layout.push(key.filter(|&k| usable(&layout, k)).unwrap_or(NO_KEY));
        }
        self.learn_key = typed[QWERTY.len()].filter(|&k| usable(&layout, k)).unwrap_or(LEARN);
        self.layout = layout;
    }

    /// The first and last keys that play a note, for the hints.
    #[must_use]
    pub fn note_keys(&self) -> (char, char) {
        let mut keys = self.layout.chars().take(NOTES).filter(|&k| k != NO_KEY);
        let first = keys.next().unwrap_or(NO_KEY);
        (first, keys.last().unwrap_or(first))
    }

    #[must_use]
    pub fn key(&self, i: usize) -> char {
        self.layout.chars().nth(i).unwrap_or(' ')
    }

    /// Where `key` is in the layout, of its twenty-two.
    #[must_use]
    pub fn find(&self, key: char) -> Option<usize> {
        self.layout.chars().position(|k| k == key && k != NO_KEY)
    }

    /// The note `key` plays now, if it is a note key.
    #[must_use]
    pub fn note_of(&self, key: char) -> Option<u8> {
        self.find(key).filter(|&at| at < NOTES).map(|at| self.base + at as u8)
    }

    /// An octave up or down, held where the last key is still a note.
    pub fn shift_octave(&mut self, up: bool) {
        let top = (127 - NOTES as u8 + 1) / 12 * 12;
        self.base = if up { (self.base + 12).min(top) } else { self.base.saturating_sub(12) };
    }

    /// The next velocity on the ladder, up or down, staying at the ends.
    pub fn step_velocity(&mut self, up: bool) -> u8 {
        let at = VELOCITIES.iter().position(|&v| v >= self.velocity).unwrap_or(VELOCITIES.len() - 1);
        let at = if up { (at + 1).min(VELOCITIES.len() - 1) } else { at.saturating_sub(1) };
        self.velocity = VELOCITIES[at];
        self.velocity
    }

    /// What a learn asks for next.
    #[must_use]
    pub fn learn_prompt(&self) -> String {
        let n = self.learning.as_ref().map_or(0, |taps| taps.chars().count());
        let what = match n.checked_sub(NOTES) {
            None => note_name(MIDDLE_C + n as u8),
            Some(c) => ["octave down", "octave up", "velocity down", "velocity up"][c.min(3)].to_string(),
        };
        format!("tap your {what} key \u{00b7} {} of {}", n + 1, QWERTY.len())
    }

    /// One tap of a learn: `false` for a key already in it, or one the
    /// mode keeps. The last one makes the layout the new one.
    pub fn learn_tap(&mut self, key: char) -> bool {
        let Some(taps) = self.learning.as_mut() else { return false };
        if !learnable(taps, key) {
            return false;
        }
        taps.push(key);
        if taps.chars().count() == QWERTY.len() {
            self.layout = self.learning.take().unwrap_or_default();
            self.learned = true;
            self.learn_key = LEARN;
        }
        true
    }

    /// A key pressed, or repeated by the system, playing `note`.
    pub fn press(&mut self, key: char, note: u8, now: u64) -> Vec<Edge> {
        let Some(at) = self.down.iter().position(|d| d.key == key) else {
            // Without key-up the system repeats only the last key, so a new
            // key is the end of the one before.
            let mut edges = if self.releases { Vec::new() } else { self.release_all() };
            self.down.push(Down { key, note, last: now, repeating: false, restruck: None });
            edges.push(Edge::On(note));
            return edges;
        };
        // With key-up, a key already down is being repeated — Windows sends
        // its repeats as presses — and its release ends the note.
        if self.releases {
            return Vec::new();
        }
        let (delay, interval) = (self.delay, self.interval);
        let d = &mut self.down[at];
        let since = now.saturating_sub(d.last);
        d.last = now;
        // On the repeat clock: a finger cannot strike a key again within
        // two of its intervals. Off it, a press as long as most of the delay
        // after the strike is the first repeat.
        let on_clock = since <= interval * 2;
        if on_clock || (!d.repeating && since * 5 >= delay * 4) {
            // On the clock after a re-strike, the press taken for one was
            // the first repeat of a shorter delay than assumed.
            let first_repeat = if on_clock { d.restruck.take() } else { Some(since) };
            d.repeating = true;
            if on_clock {
                self.interval = since.max(1);
            }
            if let Some(delay) = first_repeat {
                self.delay = delay;
            }
            return Vec::new();
        }
        // Struck again, so the note starts again.
        d.repeating = false;
        d.restruck = Some(since);
        let old = std::mem::replace(&mut d.note, note);
        vec![Edge::Off(old), Edge::On(note)]
    }

    /// A key coming up, where the terminal says so.
    pub fn release(&mut self, key: char) -> Vec<Edge> {
        let at = self.down.iter().position(|d| d.key == key);
        at.map(|at| Edge::Off(self.down.remove(at).note)).into_iter().collect()
    }

    /// Once a pass: without key-up, a note whose key stopped repeating
    /// ends — two and a half intervals after its last repeat, or for a key
    /// that never repeated, that long after the delay, where its first
    /// repeat would have come.
    pub fn tick(&mut self, now: u64) -> Vec<Edge> {
        if self.releases {
            return Vec::new();
        }
        let (delay, grace) = (self.delay, self.interval * 5 / 2);
        let mut edges = Vec::new();
        self.down.retain(|d| {
            let keep = now < d.last + grace + if d.repeating { 0 } else { delay };
            if !keep {
                edges.push(Edge::Off(d.note));
            }
            keep
        });
        edges
    }

    /// Whether a note is down: without key-up its end is timed by
    /// [`Self::tick`], which must then come round often.
    #[must_use]
    pub fn holding(&self) -> bool {
        !self.down.is_empty()
    }

    /// Every note down, ended.
    pub fn release_all(&mut self) -> Vec<Edge> {
        self.down.drain(..).map(|d| Edge::Off(d.note)).collect()
    }
}

/// Whether a learn that has `taken` so far can take `key`.
fn learnable(taken: &str, key: char) -> bool {
    key != LEARN && usable(taken, key)
}

/// Whether `key` can join a layout that has `taken` so far. Not a capital:
/// Shift's press arrives as `A` and its key-up as `a`.
fn usable(taken: &str, key: char) -> bool {
    !key.is_control() && !key.is_uppercase() && !RESERVED.contains(key) && !taken.contains(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000;

    fn keys() -> ComputerKeys {
        ComputerKeys::new(None)
    }

    #[test]
    fn the_default_layout_is_qwerty_from_middle_c() {
        let keys = keys();
        assert_eq!(keys.note_of('a'), Some(60));
        assert_eq!(keys.note_of('w'), Some(61));
        assert_eq!(keys.note_of('k'), Some(72));
        assert_eq!(keys.note_of('\''), Some(77));
        assert_eq!(keys.note_of('r'), None, "r is a gap in the map");
        assert_eq!(keys.note_of('z'), None, "z is the octave key");
        assert_eq!(keys.find('v'), Some(NOTES + 3));
        assert_eq!((keys.key(0), keys.key(NOTES - 1)), ('a', '\''));
    }

    #[test]
    fn the_octave_stops_where_the_top_key_is_still_a_note() {
        let mut keys = keys();
        for _ in 0..10 {
            keys.shift_octave(true);
        }
        assert_eq!(keys.base, 108);
        assert!(keys.note_of('\'').unwrap() <= 127);
        for _ in 0..10 {
            keys.shift_octave(false);
        }
        assert_eq!(keys.base, 0);
    }

    #[test]
    fn velocity_walks_the_ladder_and_stays_at_its_ends() {
        let mut keys = keys();
        assert_eq!(keys.velocity, 100);
        assert_eq!(keys.step_velocity(true), 127);
        assert_eq!(keys.step_velocity(true), 127);
        let down: Vec<u8> = (0..7).map(|_| keys.step_velocity(false)).collect();
        assert_eq!(down, [100, 80, 60, 40, 20, 1, 1]);
    }

    /// AZERTY: C# is `z`, and the octave keys are `w x`.
    #[test]
    fn an_azerty_layout_is_learned_and_kept() {
        let mut keys = ComputerKeys { learning: Some(String::new()), ..keys() };
        assert_eq!(keys.learn_prompt(), "tap your C4 key \u{00b7} 1 of 22");
        assert!(keys.learn_tap('q'));
        assert!(!keys.learn_tap('q'), "the same key twice");
        assert!(!keys.learn_tap('r'), "r starts a learn");
        assert!(!keys.learn_tap(' '), "space opens the menu");
        assert!(!keys.learn_tap('Z'), "a capital comes up as a small letter");
        for key in "zsedftgyhujkolpm".chars() {
            assert!(keys.learn_tap(key));
        }
        assert_eq!(keys.learn_prompt(), "tap your F5 key \u{00b7} 18 of 22");
        assert!(keys.learn_tap('ù'));
        assert_eq!(keys.learn_prompt(), "tap your octave down key \u{00b7} 19 of 22");
        for key in "wxcv".chars() {
            assert!(keys.learn_tap(key));
        }
        assert!(keys.learning.is_none(), "twenty-two taps finish it");
        assert_eq!(keys.note_of('z'), Some(61));
        assert_eq!(keys.note_of('ù'), Some(77));
        assert_eq!(keys.find('w'), Some(NOTES));
        // What the preference keeps comes back as the same layout...
        assert_eq!(ComputerKeys::new(Some(&keys.layout)).layout, "qzsedftgyhujkolpmùwxcv");
        // ...and one a learn could not have made does not.
        assert_eq!(ComputerKeys::new(Some("aa")).layout, QWERTY);
        assert_eq!(ComputerKeys::new(Some("awsedftgyhujkolp;'")).layout, QWERTY, "too short");
        assert_eq!(ComputerKeys::new(Some("rwsedftgyhujkolp;'zxcv")).layout, QWERTY, "r is the mode's");
    }

    /// What a keyboard types, `·` for a dead key: the layout's keys, then
    /// the one in `r`'s place.
    fn typing(row: &str) -> Vec<Option<char>> {
        row.chars().map(|c| (c != '·').then_some(c)).collect()
    }

    #[test]
    fn the_system_s_layout_is_followed() {
        let mut keys = keys();
        keys.follow(&typing("qzsedftgyhujkolpmùwxcvr"));
        assert_eq!(keys.note_of('q'), Some(60), "AZERTY's q is where a is");
        assert_eq!(keys.note_of('z'), Some(61));
        assert_eq!(keys.find('w'), Some(NOTES), "the octave keys are w x");
        assert_eq!(keys.note_keys(), ('q', 'ù'));
        // Back to QWERTY when the input source goes back.
        keys.follow(&typing("awsedftgyhujkolp;'zxcvr"));
        assert_eq!(keys.layout, QWERTY);
        // Nothing to go on changes nothing.
        keys.follow(&typing("·······················"));
        keys.follow(&[]);
        assert_eq!(keys.layout, QWERTY);
    }

    /// One dead key costs one note, and Space is never taken for it.
    #[test]
    fn a_key_that_cannot_play_leaves_the_rest() {
        let mut keys = keys();
        keys.follow(&typing("awsedftgyhujkolpñ·zxcvr"));
        assert_eq!(keys.note_of('ñ'), Some(76));
        assert_eq!(keys.note_keys(), ('a', 'ñ'));
        assert_eq!(keys.find('z'), Some(NOTES), "the keys after it kept their places");
        assert_eq!(keys.find(' '), None);
        // Dvorak: the last key is the tempo's.
        keys.follow(&typing("a,o.euyifdghtrnls-;qjkp"));
        assert_eq!(keys.find('-'), None);
        assert_eq!(keys.note_of('r'), Some(73), "r plays, so the learn moved");
        assert_eq!(keys.learn_key, 'p');
    }

    #[test]
    fn a_learned_layout_is_not_followed_away() {
        let azerty = "qzsedftgyhujkolpmùwxcv";
        let mut saved = ComputerKeys::new(Some(azerty));
        saved.follow(&typing("awsedftgyhujkolp;'zxcvr"));
        assert_eq!(saved.layout, azerty, "kept from an earlier run");

        let mut tapped = keys();
        tapped.follow(&typing("a,o.euyifdghtrnls-;qjkp"));
        tapped.learning = Some(String::new());
        for key in azerty.chars() {
            assert!(tapped.learn_tap(key));
        }
        assert_eq!(tapped.learn_key, 'r');
        tapped.follow(&typing("awsedftgyhujkolp;'zxcvr"));
        assert_eq!(tapped.layout, azerty, "learned just now");
    }

    /// With key-up: chords, and each note ends with its key.
    #[test]
    fn with_key_up_notes_end_with_their_keys() {
        let mut held = ComputerKeys { releases: true, ..keys() };
        assert_eq!(held.press('a', 60, 0), [Edge::On(60)]);
        assert_eq!(held.press('d', 64, 10 * MS), [Edge::On(64)], "a chord: the a stays down");
        assert!(held.press('a', 60, 600 * MS).is_empty(), "a repeat sent as a press");
        assert!(held.tick(10_000 * MS).is_empty(), "no guessing");
        assert_eq!(held.release('a'), [Edge::Off(60)]);
        assert_eq!(held.release('a'), [], "once");
        assert_eq!(held.release_all(), [Edge::Off(64)]);
    }

    /// Without it: a held key's repeats keep its note, and it ends when
    /// they stop.
    #[test]
    fn a_held_key_lasts_while_it_repeats() {
        let mut held = keys();
        assert_eq!(held.press('a', 60, 0), [Edge::On(60)]);
        assert!(held.tick(400 * MS).is_empty(), "inside the delay");
        assert!(held.press('a', 60, 500 * MS).is_empty(), "the first repeat");
        for at in (550..=1000).step_by(50) {
            assert!(held.press('a', 60, at * MS).is_empty(), "a repeat at {at}");
        }
        assert!(held.tick(1100 * MS).is_empty(), "two intervals is not yet gone");
        assert_eq!(held.tick(1130 * MS), [Edge::Off(60)], "repeats stopped");
    }

    #[test]
    fn a_tap_ends_after_the_delay_and_its_grace() {
        let mut held = keys();
        held.press('a', 60, 0);
        assert!(held.tick(600 * MS).is_empty());
        assert_eq!(held.tick(625 * MS), [Edge::Off(60)]);
    }

    #[test]
    fn the_same_key_struck_again_plays_again() {
        let mut held = keys();
        held.press('a', 60, 0);
        assert_eq!(held.press('a', 60, 200 * MS), [Edge::Off(60), Edge::On(60)]);
    }

    #[test]
    fn a_new_key_ends_the_one_before() {
        let mut held = keys();
        held.press('a', 60, 0);
        assert_eq!(held.press('s', 62, 100 * MS), [Edge::Off(60), Edge::On(62)]);
    }

    /// A short delay is mistaken once for a re-strike, then learned: the
    /// next hold of a key is a single note.
    #[test]
    fn the_repeat_timing_is_learned_from_the_repeats() {
        let mut held = keys();
        held.press('a', 60, 0);
        assert_eq!(held.press('a', 60, 250 * MS).len(), 2, "taken for a re-strike");
        for step in 1..=5 {
            assert!(held.press('a', 60, (250 + 30 * step) * MS).is_empty());
        }
        assert_eq!(held.tick(10_000 * MS), [Edge::Off(60)]);
        // The next hold: 250 ms to the first repeat, 30 ms after that.
        held.press('s', 62, 20_000 * MS);
        assert!(held.press('s', 62, 20_250 * MS).is_empty(), "the first repeat, known now");
        assert!(held.press('s', 62, 20_280 * MS).is_empty());
        assert_eq!(held.tick(20_355 * MS), [Edge::Off(62)], "ends 2.5 learned intervals on");
    }
}
