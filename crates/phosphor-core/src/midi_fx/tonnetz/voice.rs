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
//! A chord of five or six tones — a ninth, an eleventh — has more ways to
//! sit: stacked as spelled, packed within an octave, and each tone at its
//! pitch nearest the hand, all scored alike. It is thinned to fit the way
//! a pianist thins it (see [`lead_fitted`]): the fifth goes first, then the
//! root when the bass is playing it, and a spread chord closes up before
//! anything more is lost. The third, the seventh and the colour's own tone
//! always stay.
//!
//! Two stackings of at most six inversions at each octave the range
//! reaches — about a hundred candidates for the biggest chord in the
//! widest range, a few dozen for a triad — tried at most four times over
//! while a big chord thins, on a chord change only: fixed arrays, no
//! allocation, fit for the audio thread.

/// The most chord tones a voicing holds — an eleventh's six — and the most
/// voices a chord sounds, its bass among them.
pub const MAX_TONES: usize = 6;

/// How the tones are spaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spread {
    /// Each tone stacked on the one below: a triad or a seventh within
    /// one octave, a bigger chord as spelled or packed into one.
    Close,
    /// Opened out: a triad's middle voice up an octave (root, fifth,
    /// tenth); a bigger chord's second voice from the top down one, the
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

    /// Each note over `ceiling` dropped an octave at a time under it, the
    /// rest left where they are: every tone kept, none above the top.
    #[must_use]
    pub fn under(&self, ceiling: u8) -> Self {
        let mut notes = self.notes;
        for note in &mut notes[..usize::from(self.len)] {
            while *note > ceiling && *note >= 12 {
                *note -= 12;
            }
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
    // A chord of five or six stacked as spelled reaches past an octave and
    // its inversions further still: it is also tried in close position,
    // every tone within the octave above its bass, whichever moves less.
    // A smaller chord is spelled in close position already.
    let mut close = [0u8; MAX_TONES];
    close[..n].copy_from_slice(&tones[..n]);
    close[..n].sort_unstable_by_key(|&pc| (pc + 12 - tones[0] % 12) % 12);
    let orders: &[&[u8]] = if n >= 5 { &[tones, &close[..n]] } else { &[tones] };
    for order in orders {
        for inversion in 0..n {
            let bass_pc = i32::from(order[inversion] % 12);
            // Every octave of the bass tone from an octave under the range
            // to its top: enough for a spread voicing to reach up into it.
            let mut start = (low - 12) - (low - 12 - bass_pc).rem_euclid(12);
            while start <= high {
                if let Some(candidate) = build(order, n, inversion, start, spread) {
                    let cost = score(&candidate, from, low, high);
                    if cost < best_cost {
                        best_cost = cost;
                        best = candidate;
                    }
                }
                start += 12;
            }
        }
    }
    // And the voicing nearest the hand: each tone where it is closest to
    // a note held now. A big chord whose stacks all leap — at the edge of
    // the range — still finds the one or two voices that need to move.
    if n >= 5 {
        if let Some(candidate) = nearest(from, &tones[..n], low, high) {
            if score(&candidate, from, low, high) < best_cost {
                best = candidate;
            }
        }
    }
    best
}

/// `tones` each at its pitch inside `low..=high` nearest any note of
/// `from` — the lower on a tie — or `None` with nothing to move from or a
/// tone the range has no room for. A few octaves of each tone against a
/// hand's worth of notes.
fn nearest(from: &Voicing, tones: &[u8], low: i32, high: i32) -> Option<Voicing> {
    if from.is_empty() {
        return None;
    }
    let mut notes = [0u8; MAX_TONES];
    for (slot, &pc) in notes.iter_mut().zip(tones) {
        let first = low + (i32::from(pc % 12) - low).rem_euclid(12);
        let distance = |p: i32| from.notes().iter().map(|&f| (p - i32::from(f)).abs()).min().unwrap_or(0);
        let pitch = (0..).map(|k| first + 12 * k).take_while(|&p| p <= high).min_by_key(|&p| (distance(p), p))?;
        *slot = u8::try_from(pitch).ok()?;
    }
    Some(Voicing::of(&notes[..tones.len()]))
}

/// `tones` (root first) in root position from `root`, a pitch of the
/// first, spread as asked: the voicing a chord has with nothing to lead
/// from. Where its top would leave MIDI the whole chord folds down an
/// octave at a time, rather than notes piling up at the edge; then each
/// tone still over `ceiling` drops an octave at a time under it, so the
/// chord keeps every tone and its root keeps its register.
#[must_use]
pub fn stacked(tones: &[u8], root: u8, spread: Spread, ceiling: u8) -> Voicing {
    let n = tones.len().min(MAX_TONES);
    let mut start = i32::from(root);
    while start >= 0 {
        if let Some(v) = build(tones, n, 0, start, spread) {
            return v.under(ceiling);
        }
        start -= 12;
    }
    Voicing::default()
}

/// [`lead`] for a chord that may be too big for the range: a chord of five
/// or six tones whose best voicing still leaves the range sheds a tone at a
/// time (see [`shed`]) and is led again, and a spread one that sheds all
/// it can closes up. A chord of four tones or fewer is voiced whole, as it
/// always was — the range always has room for it.
#[must_use]
pub fn lead_fitted(from: &Voicing, tones: &[u8], spread: Spread, low: u8, high: u8, root_in_bass: bool) -> Voicing {
    let mut best = lead(from, tones, spread, low, high);
    if tones.len() <= 4 {
        return best;
    }
    let (lo, hi) = (low.min(high), high.max(low));
    let inside = |v: &Voicing| v.notes().iter().all(|p| (lo..=hi).contains(p));
    let mut kept = [0; MAX_TONES];
    let mut n = tones.len().min(MAX_TONES);
    kept[..n].copy_from_slice(&tones[..n]);
    // Two tones can go at most, then one closing up: four leads in all.
    while !inside(&best) {
        if shed(&mut kept, &mut n, tones[0], root_in_bass) {
            best = lead(from, &kept[..n], spread, low, high);
        } else {
            if spread == Spread::Open {
                best = lead(from, &kept[..n], Spread::Close, low, high);
            }
            break;
        }
    }
    best
}

/// `tones` (root first) thinned to `voices` at most: the fifth goes, as
/// [`shed`] has it — never the root, which a chord stacked in root
/// position is built up from. Only an eleventh with a bass under it is
/// ever too many.
#[must_use]
pub fn thinned(tones: &[u8], voices: usize) -> ([u8; MAX_TONES], usize) {
    let mut kept = [0; MAX_TONES];
    let mut n = tones.len().min(MAX_TONES);
    kept[..n].copy_from_slice(&tones[..n]);
    while n > voices && shed(&mut kept, &mut n, tones[0], false) {}
    (kept, n)
}

/// The first `n` of `kept`, a chord on `root`, less the tone it can best
/// spare, answering whether one went. Only a chord of more than three
/// sheds, and only its perfect fifth, then its root when the bass is
/// playing it — the third, the seventh and the colour's own tone are what
/// make the chord what it is.
fn shed(kept: &mut [u8; MAX_TONES], n: &mut usize, root: u8, root_in_bass: bool) -> bool {
    if *n <= 3 {
        return false;
    }
    let at = |pc: u8| kept[..*n].iter().position(|&t| t == pc % 12);
    let Some(i) = at(root + 7).or_else(|| at(root).filter(|_| root_in_bass)) else { return false };
    kept.copy_within(i + 1..*n, i);
    *n -= 1;
    true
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
            4.. => notes[n - 2] -= 12,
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
