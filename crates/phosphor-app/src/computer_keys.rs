//! The computer keyboard as a MIDI keyboard: which key plays which note,
//! and when a held key's note ends.
//!
//! The layout is one string, lowest key first: a key's note is its place in
//! the string above the octave's C. Learning a layout for a keyboard that
//! is not QWERTY writes the same string, so there is no per-layout code.
//!
//! A terminal that reports keys coming back up ends a note when its key
//! does. One that does not sends a held key as a press and then the
//! system's auto-repeat — a first repeat after a delay, the rest at an
//! interval — so a note is held while the repeats keep coming and ended
//! when they stop. Both numbers are learned from the repeats themselves.

use phosphor_midi::note;

/// The default layout, Ableton's and Logic's: the home row is the white
/// keys from C, the row above it the black ones.
pub const QWERTY: &str = "awsedftgyhujkolp;'";

/// The preference the learned layout is kept under.
pub const LAYOUT_PREF: &str = "computer_keys_layout";

/// The keys the mode keeps for itself — octave, velocity, learn and its
/// reset — and the ones it lets through: Space for the menu, + - = for the
/// tempo. A layout cannot use them.
const RESERVED: &str = "zxcvrR +-=";

/// The velocities `c` and `v` step through.
const VELOCITIES: [u8; 7] = [1, 20, 40, 60, 80, 100, 127];

/// Middle C, where the lowest key starts.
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

/// What a tap while learning did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Learned {
    /// Taken; on to the next key.
    Next,
    /// Already in the layout, or one the mode keeps.
    Taken,
    /// The last one: the layout is the new one.
    Done,
}

/// The mode's state: on or off, the layout, the octave and velocity, a
/// learn in progress, and the keys down.
#[derive(Debug, Clone)]
pub struct ComputerKeys {
    pub on: bool,
    layout: Vec<char>,
    /// The note the layout's first key plays.
    pub base: u8,
    pub velocity: u8,
    /// The keys tapped so far, while learning.
    pub learning: Option<Vec<char>>,
    pub held: Held,
}

impl Default for ComputerKeys {
    fn default() -> Self {
        Self::new(None)
    }
}

impl ComputerKeys {
    /// Off, at middle C and velocity 100, with `saved` as the layout when
    /// it is one a learn could have made, else QWERTY.
    #[must_use]
    pub fn new(saved: Option<&str>) -> Self {
        let qwerty = || QWERTY.chars().collect();
        let layout = saved
            .map(|s| s.chars().collect::<Vec<_>>())
            .filter(|keys| keys.len() == QWERTY.len() && keys.iter().enumerate().all(|(i, k)| usable(&keys[..i], *k)))
            .unwrap_or_else(qwerty);
        Self { on: false, layout, base: MIDDLE_C, velocity: 100, learning: None, held: Held::default() }
    }

    /// The layout, as the preference keeps it.
    #[must_use]
    pub fn layout(&self) -> String {
        self.layout.iter().collect()
    }

    /// The first and last keys, for the hint.
    #[must_use]
    pub fn span(&self) -> (char, char) {
        (self.layout[0], self.layout[self.layout.len() - 1])
    }

    /// The note `key` plays now. Eighteen keys at most to look through.
    #[must_use]
    pub fn note_of(&self, key: char) -> Option<u8> {
        let at = self.layout.iter().position(|&k| k == key)?;
        Some(self.base + at as u8)
    }

    /// The octave's name: what the first key plays.
    #[must_use]
    pub fn octave_name(&self) -> String {
        note::note_name(self.base)
    }

    /// An octave up or down; `false` at the end, where it stays. The top
    /// stops where the last key is still a MIDI note.
    pub fn shift_octave(&mut self, up: bool) -> bool {
        let top = 127 - self.layout.len() as u8 + 1;
        let next = if up { self.base + 12 } else { self.base.wrapping_sub(12) };
        let moved = next <= top;
        if moved {
            self.base = next;
        }
        moved
    }

    /// The next velocity on the ladder, up or down, staying at the ends.
    pub fn step_velocity(&mut self, up: bool) -> u8 {
        let at = VELOCITIES.iter().position(|&v| v >= self.velocity).unwrap_or(VELOCITIES.len() - 1);
        let at = if up { (at + 1).min(VELOCITIES.len() - 1) } else { at.saturating_sub(1) };
        self.velocity = VELOCITIES[at];
        self.velocity
    }

    /// The name of the note the next tap of a learn is for.
    #[must_use]
    pub fn learning_name(&self) -> &'static str {
        let taps = self.learning.as_ref().map_or(0, Vec::len);
        note::pitch_class_name(taps as u8)
    }

    /// How many keys a layout has.
    #[must_use]
    pub fn layout_len(&self) -> usize {
        self.layout.len()
    }

    /// One tap of a learn.
    pub fn learn_tap(&mut self, key: char) -> Learned {
        let Some(taps) = self.learning.as_mut() else { return Learned::Taken };
        if !usable(taps, key) {
            return Learned::Taken;
        }
        taps.push(key);
        if taps.len() < self.layout.len() {
            return Learned::Next;
        }
        self.layout = self.learning.take().unwrap_or_default();
        Learned::Done
    }

    /// QWERTY again.
    pub fn reset_layout(&mut self) {
        self.layout = QWERTY.chars().collect();
        self.learning = None;
    }
}

/// Whether `key` can join a layout that has `taken` so far.
fn usable(taken: &[char], key: char) -> bool {
    !key.is_control() && !RESERVED.contains(key) && !taken.contains(&key)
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

/// The keys down and the notes they hold. Timestamps are µs on any clock
/// that only goes forward.
#[derive(Debug, Clone)]
pub struct Held {
    /// The terminal reports keys coming up: chords, and no guessing.
    pub releases: bool,
    down: Vec<Down>,
    /// The repeat delay and interval, as last seen (µs).
    delay: u64,
    interval: u64,
}

impl Default for Held {
    fn default() -> Self {
        Self { releases: false, down: Vec::new(), delay: DELAY, interval: INTERVAL }
    }
}

impl Held {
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
            let due = d.last + grace + if d.repeating { 0 } else { delay };
            let keep = now < due;
            if !keep {
                edges.push(Edge::Off(d.note));
            }
            keep
        });
        edges
    }

    /// Every note down, ended.
    pub fn release_all(&mut self) -> Vec<Edge> {
        self.down.drain(..).map(|d| Edge::Off(d.note)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000;

    #[test]
    fn the_default_layout_is_qwerty_from_middle_c() {
        let keys = ComputerKeys::default();
        assert_eq!(keys.note_of('a'), Some(60));
        assert_eq!(keys.note_of('w'), Some(61));
        assert_eq!(keys.note_of('k'), Some(72));
        assert_eq!(keys.note_of('\''), Some(77));
        assert_eq!(keys.note_of('r'), None, "r is a gap in the map");
        assert_eq!(keys.note_of('q'), None);
        assert_eq!(keys.octave_name(), "C4");
        assert_eq!(keys.span(), ('a', '\''));
    }

    #[test]
    fn the_octave_stops_where_the_top_key_is_still_a_note() {
        let mut keys = ComputerKeys::default();
        while keys.shift_octave(true) {}
        assert_eq!(keys.base, 108);
        assert!(keys.note_of('\'').unwrap() <= 127);
        assert!(!keys.shift_octave(true), "the top says so");
        while keys.shift_octave(false) {}
        assert_eq!(keys.base, 0);
        assert_eq!(keys.octave_name(), "C-1");
    }

    #[test]
    fn velocity_walks_the_ladder_and_stays_at_its_ends() {
        let mut keys = ComputerKeys::default();
        assert_eq!(keys.velocity, 100);
        assert_eq!(keys.step_velocity(true), 127);
        assert_eq!(keys.step_velocity(true), 127);
        let down: Vec<u8> = (0..7).map(|_| keys.step_velocity(false)).collect();
        assert_eq!(down, [100, 80, 60, 40, 20, 1, 1]);
    }

    #[test]
    fn a_learned_layout_plays_and_refuses_a_key_twice() {
        let mut keys = ComputerKeys { learning: Some(Vec::new()), ..ComputerKeys::default() };
        assert_eq!(keys.learn_tap('q'), Learned::Next);
        assert_eq!(keys.learn_tap('q'), Learned::Taken, "the same key twice");
        assert_eq!(keys.learn_tap('z'), Learned::Taken, "z is the octave key");
        assert_eq!(keys.learn_tap(' '), Learned::Taken, "space opens the menu");
        assert_eq!(keys.learning_name(), "C#");
        let mut last = Learned::Taken;
        for key in "wsedftgyhujkolpmù".chars() {
            last = keys.learn_tap(key);
        }
        assert_eq!(last, Learned::Done);
        assert!(keys.learning.is_none());
        assert_eq!(keys.note_of('q'), Some(60));
        assert_eq!(keys.note_of('ù'), Some(77));
        // What the preference keeps comes back as the same layout...
        assert_eq!(ComputerKeys::new(Some(&keys.layout())).layout(), "qwsedftgyhujkolpmù");
        // ...and one that a learn could not have made does not.
        assert_eq!(ComputerKeys::new(Some("aa")).layout(), QWERTY);
        assert_eq!(ComputerKeys::new(Some("zwsedftgyhujkolp;'")).layout(), QWERTY, "z is the mode's");
        keys.reset_layout();
        assert_eq!(keys.layout(), QWERTY);
    }

    /// With key-up: chords, and each note ends with its key.
    #[test]
    fn with_key_up_notes_end_with_their_keys() {
        let mut held = Held { releases: true, ..Held::default() };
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
        let mut held = Held::default();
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
        let mut held = Held::default();
        held.press('a', 60, 0);
        assert!(held.tick(600 * MS).is_empty());
        assert_eq!(held.tick(625 * MS), [Edge::Off(60)]);
    }

    #[test]
    fn the_same_key_struck_again_plays_again() {
        let mut held = Held::default();
        held.press('a', 60, 0);
        assert_eq!(held.press('a', 60, 200 * MS), [Edge::Off(60), Edge::On(60)]);
    }

    #[test]
    fn a_new_key_ends_the_one_before() {
        let mut held = Held::default();
        held.press('a', 60, 0);
        assert_eq!(held.press('s', 62, 100 * MS), [Edge::Off(60), Edge::On(62)]);
    }

    /// A short delay is mistaken once for a re-strike, then learned: the
    /// next hold of a key is a single note.
    #[test]
    fn the_repeat_timing_is_learned_from_the_repeats() {
        let mut held = Held::default();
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
