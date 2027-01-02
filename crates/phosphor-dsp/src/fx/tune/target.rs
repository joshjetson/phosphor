//! From the pitch heard to the pitch wanted, once a hop.
//!
//! * **The note.** The nearest note allowed. While the voice swings about
//!   a centre — a vibrato, its pitch crossing the centre back and forth —
//!   the note is chosen from that centre: two one-poles at 1.5 Hz, where a
//!   5.5 Hz vibrato is down to 7 %, snapped to a jump of more than a
//!   semitone. So a wide vibrato across the midpoint between two notes does
//!   not flip between them. While the voice moves one way — a glide, a
//!   scoop, a new note — the note is chosen from the pitch itself, as the
//!   slow centre would land a glide a quarter second late. Either way a new
//!   note must beat the held one by 15 cents. With warble on, the note is
//!   always chosen from the pitch and with no margin: the flipping is the
//!   sound. A chord's own tones pull from further away than the scale's
//!   passing notes (±60 cents against ±40), so a voice between a chord
//!   tone and a passing note lands on the chord.
//! * **The correction.** The gap from the voice (its vibrato scaled) to the
//!   note is smoothed at the speed — 95 % of the way in that time; none is
//!   instant, and takes the vibrato out — then the scaled vibrato's change
//!   is added unsmoothed. A slow speed follows the gap's slow part and lets
//!   the vibrato through.
//! * **Flex** corrects fully within (1 − flex) × 50 cents of the note and
//!   fades to nothing 15 cents beyond — judged on the centre, so a vibrato
//!   does not switch it on and off. **Humanize** slows the speed by up to
//!   400 ms on a note held past 120 ms, over 200 ms: a sustained note
//!   arrives gently, a quick one still lands.
//!
//! Every choice is O(1): a scan of thirteen notes at most.

/// Where the notes come from at one hop, as masks of pitch classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notes {
    /// Every note the voice may land on.
    pub allowed: u16,
    /// The chord's tones among them, which pull from further away.
    pub chord: u16,
    /// Notes sung freely: the voice nearest one is left alone.
    pub free: u16,
}

/// How the correction behaves, read from the controls once a block.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shape {
    pub speed_ms: f64,
    pub flex: f64,
    pub humanize: f64,
    pub vibrato: f64,
    pub warble: bool,
}

/// How much nearer a chord tone counts than it is, semitones: a chord
/// tone captures out to 60 cents where a passing note holds 40.
const CHORD_PULL: f64 = 0.1;
/// What a new note must beat the held one by, semitones.
const HYSTERESIS: f64 = 0.15;
/// For this long after the voice comes in on a new note, ms, the choice
/// stays free of that margin: a note's first readings hear its onset, and
/// a note chosen from them should not hold against the note itself.
const FRESH_MS: f64 = 30.0;
/// The centre's two one-poles, hertz.
const CENTRE_HZ: f64 = 1.5;
/// A jump this far from the centre is a new note, semitones.
const NEW_NOTE: f64 = 1.0;
/// Flex's fade past its edge, semitones.
const FLEX_FADE: f64 = 0.15;
/// Humanize: a note held this long, ms, starts slowing, over this long, by
/// up to this much.
const HUMANIZE_AFTER_MS: f64 = 120.0;
const HUMANIZE_RAMP_MS: f64 = 200.0;
const HUMANIZE_MOST_MS: f64 = 400.0;
/// Each unvoiced hop keeps this much of the correction, and under the
/// floor it is gone: a breath lets go in a few tens of milliseconds.
const RELEASE: f64 = 0.9;
const RELEASE_FLOOR: f64 = 1.0e-4;

/// The target's memory between hops.
#[derive(Debug, Clone, Default)]
pub(super) struct Target {
    note: Option<i32>,
    /// The smoothed part of the correction, semitones.
    correction: f64,
    centre: Option<(f64, f64)>,
    held_ms: f64,
    /// The notes the last hop chose among.
    notes: Option<Notes>,
    swing: Swing,
    /// Milliseconds since the voice came in on a new note.
    since_new_ms: f64,
}

/// Whether the voice is swinging about its centre: it has crossed the
/// centre twice within a vibrato's longest cycle.
#[derive(Debug, Clone, Default)]
struct Swing {
    /// Which side of the centre the voice was last clearly on.
    side: i8,
    /// Milliseconds since the last crossing and the one before.
    since: [f64; 2],
}

/// How far past the centre the voice must go to be on the other side,
/// semitones: more than a steady note's own wander.
const SIDE: f64 = 0.03;
/// Two crossings within this are a swing, ms: a 4 Hz vibrato's cycle.
const SWING_MS: f64 = 250.0;

impl Swing {
    /// One hop of the voice's distance from its centre.
    fn hear(&mut self, off: f64, hop_ms: f64, new_note: bool) -> bool {
        if new_note {
            *self = Self { since: [SWING_MS; 2], ..Self::default() };
        }
        self.since = self.since.map(|s| (s + hop_ms).min(SWING_MS));
        let side = if off > SIDE { 1 } else if off < -SIDE { -1 } else { 0 };
        if side != 0 && side != self.side {
            if self.side != 0 {
                self.since = [0.0, self.since[0]];
            }
            self.side = side;
        }
        self.since[1] < SWING_MS
    }
}

/// What one hop decided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Decision {
    /// The shift to put on the voice, semitones.
    pub shift: f64,
    /// The note it is correcting to, while it corrects.
    pub note: Option<i32>,
}

/// The nearest note to `m` among `notes`, a chord tone counted nearer than
/// it is. `None` when no note is allowed at all. Tune's choice live, and
/// the take editor's when it puts a note in tune.
pub fn nearest(m: f64, notes: Notes) -> Option<i32> {
    let candidates = notes.allowed | notes.free;
    if candidates & 0x0FFF == 0 {
        return None;
    }
    let base = m.round() as i32;
    (base - 6..=base + 6)
        .filter(|n| candidates & (1 << n.rem_euclid(12)) != 0)
        .map(|n| (n, distance(m, n, notes)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n)
}

/// How far `m` is from note `n`, a chord tone counted nearer than it is.
fn distance(m: f64, n: i32, notes: Notes) -> f64 {
    let pull = if notes.chord & (1 << n.rem_euclid(12)) != 0 { CHORD_PULL } else { 0.0 };
    (m - f64::from(n)).abs() - pull
}

impl Target {
    /// Forget the voice.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Let go of the correction at once, not over a breath's release: a
    /// consonant passes as it came.
    pub fn let_go(&mut self) {
        self.correction = 0.0;
    }

    /// Whether it has let go of everything: no note, no correction.
    pub fn is_released(&self) -> bool {
        self.note.is_none() && self.correction == 0.0 && self.centre.is_none()
    }

    /// One hop: the pitch heard as a MIDI number (already against the
    /// reference A), or none, to the shift wanted.
    pub fn hop(&mut self, heard: Option<f64>, notes: Notes, shape: Shape, hop_ms: f64) -> Decision {
        let Some(m) = heard else {
            self.note = None;
            self.centre = None;
            self.held_ms = 0.0;
            self.correction = if self.correction.abs() < RELEASE_FLOOR { 0.0 } else { self.correction * RELEASE };
            return Decision { shift: self.correction, note: None };
        };
        let a = 1.0 - (-std::f64::consts::TAU * CENTRE_HZ * hop_ms / 1000.0).exp();
        let (c1, c, new_note) = match self.centre {
            Some((c1, c2)) if (m - c2).abs() < NEW_NOTE => {
                let c1 = c1 + (m - c1) * a;
                (c1, c2 + (c1 - c2) * a, false)
            }
            _ => (m, m, true),
        };
        self.centre = Some((c1, c));
        let swing = (1.0 + shape.vibrato) * (m - c);
        let sung = c + swing;
        let swinging = self.swing.hear(m - c, hop_ms, new_note);
        let judged = if shape.warble || !swinging { sung } else { c };
        // A new note, or a new chord, is a fresh choice: the held note earns
        // no margin against a voice that has moved on, or against the
        // chord that has just arrived.
        self.since_new_ms = if new_note { 0.0 } else { self.since_new_ms + hop_ms };
        let fresh = self.since_new_ms < FRESH_MS;
        let margin = if shape.warble || fresh || self.notes != Some(notes) { 0.0 } else { HYSTERESIS };
        self.notes = Some(notes);
        let note = match (self.note, nearest(judged, notes)) {
            (_, None) => None,
            // A held note stays unless another beats it by the margin.
            (Some(held), Some(new)) if held != new && margin > 0.0 => {
                Some(if distance(judged, new, notes) + margin < distance(judged, held, notes) { new } else { held })
            }
            (_, new) => new,
        };
        self.held_ms = if note.is_some() && note == self.note { self.held_ms + hop_ms } else { 0.0 };
        self.note = note;
        let free = note.is_none_or(|n| notes.free & (1 << n.rem_euclid(12)) != 0);
        let mut want = if free { 0.0 } else { f64::from(note.unwrap_or(0)) - sung };
        if shape.flex > 0.0 && !free {
            let inner = 0.5 * (1.0 - shape.flex);
            let distance = (f64::from(note.unwrap_or(0)) - c).abs();
            want *= ((inner + FLEX_FADE - distance) / FLEX_FADE).clamp(0.0, 1.0);
        }
        let mut ms = shape.speed_ms;
        if shape.humanize > 0.0 && self.held_ms > HUMANIZE_AFTER_MS {
            ms += shape.humanize * HUMANIZE_MOST_MS * ((self.held_ms - HUMANIZE_AFTER_MS) / HUMANIZE_RAMP_MS).min(1.0);
        }
        // Three time constants close 95 % of the gap.
        self.correction = if ms <= 0.0 { want } else { self.correction + (want - self.correction) * (1.0 - (-3.0 * hop_ms / ms).exp()) };
        // Free, the voice's own vibrato is its own too.
        let scaled = if free { 0.0 } else { swing - (m - c) };
        Decision { shift: self.correction + scaled, note: note.filter(|_| !free) }
    }
}
