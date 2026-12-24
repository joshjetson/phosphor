//! Voice leading: the voicing of the next chord that moves the hand least.
//!
//! Every voicing of the chord's tones that the spread allows — each tone in
//! the bass in turn, at every octave the range reaches — is scored, and the
//! one that moves the current voicing by the fewest semitones in all wins.
//! A move along the lattice changes one note, so the best voicing usually
//! keeps two voices still and slides the third by a step. The range is a
//! fence, not a suggestion: a voicing that leaves it pays for every
//! semitone outside before anything else is counted, so a long walk in one
//! direction folds back inside instead of drifting off the keyboard.
//!
//! A few dozen candidates of three or four notes, on a chord change only:
//! fixed arrays, no allocation, fit for the audio thread.

/// The most chord tones a voicing holds: a triad and its seventh.
pub const MAX_TONES: usize = 4;

/// How the tones are spaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spread {
    /// Every tone within one octave.
    Close,
    /// Opened out: a triad's middle voice up an octave (root, fifth,
    /// tenth); a seventh chord's second voice from the top down one, the
    /// drop-2 a pianist plays.
    Open,
}

/// A voicing: its notes, lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Voicing {
    notes: [u8; MAX_TONES],
    len: u8,
}

impl Voicing {
    #[must_use]
    pub fn notes(&self) -> &[u8] {
        &self.notes[..usize::from(self.len)]
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The lowest note, if any.
    #[must_use]
    pub fn lowest(&self) -> Option<u8> {
        self.notes().first().copied()
    }

    /// From notes in any order; past [`MAX_TONES`] are left out.
    #[must_use]
    pub fn of(notes: &[u8]) -> Self {
        let mut v = Self::default();
        for &n in notes.iter().take(MAX_TONES) {
            v.notes[usize::from(v.len)] = n.min(127);
            v.len += 1;
        }
        v.notes[..usize::from(v.len)].sort_unstable();
        v
    }

    /// Only the notes whose pitch classes are in `pcs` (bit 0 = C), the
    /// rest left where they are.
    #[must_use]
    pub fn keep(&self, pcs: u16) -> Self {
        let mut v = Self::default();
        for &n in self.notes().iter().filter(|&&n| pcs & 1 << (n % 12) != 0) {
            v.notes[usize::from(v.len)] = n;
            v.len += 1;
        }
        v
    }

    /// A step round its inversions: the lowest note up an octave, or the
    /// highest down one.
    #[must_use]
    pub fn inverted(&self, up: bool) -> Self {
        let mut notes = self.notes;
        let n = usize::from(self.len);
        if n == 0 {
            return *self;
        }
        if up {
            notes[0] = notes[0].saturating_add(12).min(127);
        } else {
            notes[n - 1] = notes[n - 1].saturating_sub(12);
        }
        Self::of(&notes[..n])
    }

    /// Every note moved by `semitones`, kept on the keys.
    #[must_use]
    pub fn shifted(&self, semitones: i16) -> Self {
        let mut notes = self.notes;
        for p in &mut notes {
            *p = (i16::from(*p) + semitones).clamp(0, 127) as u8;
        }
        Self::of(&notes[..usize::from(self.len)])
    }

    /// The notes as a 128-key set.
    #[must_use]
    pub fn keys(&self) -> u128 {
        self.notes().iter().fold(0, |set, &n| set | 1 << n)
    }
}

/// The voicing of `tones` (pitch classes, root first) that moves `from`
/// least, inside `low..=high`. With nothing to move from, the voicing
/// sits as near the middle of the range as it can.
#[must_use]
pub fn lead(from: &Voicing, tones: &[u8], spread: Spread, low: u8, high: u8) -> Voicing {
    let n = tones.len().min(MAX_TONES);
    let (low, high) = (i32::from(low.min(high)), i32::from(high.max(low)));
    let mut best = Voicing::default();
    let mut best_cost = (i32::MAX, i32::MAX, i32::MAX, i32::MAX);
    if n == 0 {
        return best;
    }
    for inversion in 0..n {
        let bass_pc = i32::from(tones[inversion] % 12);
        // Every octave of the bass tone from an octave under the range to
        // its top: enough for a spread voicing to reach up into it.
        let mut start = (low - 12) - (low - 12 - bass_pc).rem_euclid(12);
        while start <= high {
            if let Some(candidate) = build(tones, n, inversion, start, spread) {
                let cost = score(&candidate, from, low, high);
                if cost < best_cost {
                    best_cost = cost;
                    best = candidate;
                }
            }
            start += 12;
        }
    }
    best
}

/// `tones` (root first) in root position from `root`, a pitch of the
/// first, spread as asked: the voicing a chord has with nothing to lead
/// from. Where its top would leave MIDI the whole chord folds down an
/// octave at a time, rather than notes piling up at the edge.
#[must_use]
pub fn stacked(tones: &[u8], root: u8, spread: Spread) -> Voicing {
    let n = tones.len().min(MAX_TONES);
    let mut start = i32::from(root);
    while start >= 0 {
        if let Some(v) = build(tones, n, 0, start, spread) {
            return v;
        }
        start -= 12;
    }
    Voicing::default()
}

/// One candidate: the tones stacked up from `start` in close position from
/// `inversion`, then spread. `None` where a note would leave MIDI.
fn build(tones: &[u8], n: usize, inversion: usize, start: i32, spread: Spread) -> Option<Voicing> {
    let mut notes = [0i32; MAX_TONES];
    notes[0] = start;
    for k in 1..n {
        let pc = i32::from(tones[(inversion + k) % n] % 12);
        let prev = notes[k - 1];
        notes[k] = prev + 1 + (pc - prev - 1).rem_euclid(12);
    }
    if spread == Spread::Open {
        match n {
            3 => notes[1] += 12,
            4 => notes[2] -= 12,
            _ => {}
        }
    }
    let mut out = Voicing::default();
    for &note in &notes[..n] {
        out.notes[usize::from(out.len)] = u8::try_from(note).ok().filter(|&p| p <= 127)?;
        out.len += 1;
    }
    out.notes[..n].sort_unstable();
    Some(out)
}

/// What a candidate costs, compared in order: semitones outside the range,
/// semitones moved, distance from the range's middle, and the lowest note —
/// the last only so every tie has one answer.
fn score(v: &Voicing, from: &Voicing, low: i32, high: i32) -> (i32, i32, i32, i32) {
    let notes = v.notes();
    let outside: i32 = notes.iter().map(|&p| (low - i32::from(p)).max(0) + (i32::from(p) - high).max(0)).sum();
    let centre: i32 = notes.iter().map(|&p| i32::from(p)).sum::<i32>() * 2 / notes.len() as i32;
    let middle = (centre - (low + high)).abs();
    (outside, movement(from, v), middle, i32::from(notes[0]))
}

/// The semitones between two voicings: voice for voice, lowest with lowest,
/// when they hold as many notes; otherwise each note's distance to the
/// nearest note of the other, both ways, so adding a seventh costs only
/// the seventh. Nothing to move from costs nothing.
#[must_use]
pub fn movement(from: &Voicing, to: &Voicing) -> i32 {
    let (a, b) = (from.notes(), to.notes());
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    if a.len() == b.len() {
        return a.iter().zip(b).map(|(&x, &y)| (i32::from(x) - i32::from(y)).abs()).sum();
    }
    let nearest = |p: u8, set: &[u8]| set.iter().map(|&q| (i32::from(p) - i32::from(q)).abs()).min().unwrap_or(0);
    a.iter().map(|&p| nearest(p, b)).sum::<i32>() + b.iter().map(|&p| nearest(p, a)).sum::<i32>()
}
