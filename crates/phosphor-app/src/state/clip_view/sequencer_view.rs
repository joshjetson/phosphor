//! The step grid's view: which band and control its cursor is on.

/// Which horizontal band of the step grid view has the cursor.
///
/// `j`/`k` walk this list; `h`/`l` move inside whichever band is on. The step
/// cursor, the lane and the selected slot are not here — those are edits, and
/// live in the sequencer itself so that a controller changing one moves the
/// same cursor a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeqBand {
    /// The step row. `h`/`l` walks steps, `n` writes one.
    #[default]
    Grid,
    /// The controls belonging to the step under the cursor.
    Step,
    /// The controls belonging to the pattern.
    Pattern,
    /// The eight slots and the chain.
    Slots,
}

impl SeqBand {
    pub const ALL: [SeqBand; 4] = [Self::Grid, Self::Step, Self::Pattern, Self::Slots];

    pub fn index(self) -> usize {
        match self {
            Self::Grid => 0,
            Self::Step => 1,
            Self::Pattern => 2,
            Self::Slots => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Step => "step",
            Self::Pattern => "pattern",
            Self::Slots => "slots",
        }
    }

    /// One band along, stopping at the ends rather than wrapping: a list that
    /// wraps makes `j` at the bottom jump back to the top, which reads as the
    /// cursor having been lost.
    pub fn stepped(self, delta: i32) -> Self {
        let target = (self.index() as i32 + delta).clamp(0, Self::ALL.len() as i32 - 1);
        Self::ALL[target as usize]
    }
}

/// One control on the step grid's panels.
///
/// Named here rather than in either of the two places that use it, because
/// both have to agree: the key handler turns a press on one of these into an
/// op, and the renderer draws the same list in the same order. A knob the
/// keys know about and the panel does not is a knob nobody can reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeqKnob {
    // ── The step under the cursor ──
    /// The one pitch control: semitones, or scale degrees in a mode.
    Pitch,
    Chord,
    Voicing,
    /// Double the root an octave down.
    RootBelow,
    Gate,
    /// The percent chance the step fires.
    Chance,
    // ── The lane, when it is pinned to a drum voice ──
    /// Which kit sound this lane plays.
    Voice,
    Mute,
    Solo,
    // ── The lane, on either kind ──
    /// How many steps play; turning it respreads them evenly (Euclid).
    Hits,
    /// Turns the whole lane round a step at a time.
    Rot,
    // ── The pattern ──
    Length,
    Rate,
    Swing,
    /// What a newly written step's gate starts at.
    DefaultGate,
    BaseVelocity,
    AccentVelocity,
    Mode,
    Tonic,
    /// When a queued switch happens.
    Switch,
    /// Which instrument the sequencer drives.
    Child,
}

impl SeqKnob {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pitch => "pitch",
            Self::Chord => "chord",
            Self::Voicing => "voicing",
            Self::RootBelow => "root\u{2193}",
            Self::Gate | Self::DefaultGate => "gate",
            Self::Chance => "chance",
            Self::Voice => "sound",
            Self::Mute => "mute",
            Self::Solo => "solo",
            Self::Hits => "hits",
            Self::Rot => "rot",
            Self::Length => "steps",
            Self::Rate => "rate",
            Self::Swing => "swing",
            Self::BaseVelocity => "base",
            Self::AccentVelocity => "accent",
            Self::Mode => "mode",
            Self::Tonic => "key",
            Self::Switch => "switch",
            Self::Child => "child",
        }
    }
}

/// The step grid's cursor: which band, which control inside it, and whether
/// that control has been locked with Enter.
///
/// Nothing here is part of a pattern. It is the same separation the piano
/// roll keeps — [`super::PianoRollState`] holds a column and a focus level,
/// the clip holds the notes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SequencerView {
    pub band: SeqBand,
    /// Which control inside [`SequencerView::band`] the cursor is on.
    pub knob: usize,
    /// Enter was pressed on a control: `h`/`l` now adjust it and nothing else
    /// gets a look at the key. The fader's contract, applied to a knob.
    pub locked: bool,
    /// Digits typed towards a step or slot number.
    pub digits: String,
}

impl SequencerView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Move to another band, giving up the lock and the digit buffer with it.
    pub fn move_band(&mut self, delta: i32) {
        if self.locked {
            return;
        }
        let next = self.band.stepped(delta);
        if next != self.band {
            self.band = next;
            self.knob = 0;
            self.digits.clear();
        }
    }

    /// Put the cursor on a band directly, as opening the view does.
    pub fn focus_band(&mut self, band: SeqBand) {
        self.band = band;
        self.knob = 0;
        self.locked = false;
        self.digits.clear();
    }

    /// Move the cursor between the controls of the current band. Clamped:
    /// walking off the end of a knob row and reappearing at the other end is
    /// how a value gets changed by accident.
    pub fn move_knob(&mut self, delta: i32, count: usize) {
        if count == 0 {
            self.knob = 0;
            return;
        }
        self.knob = (self.knob as i32 + delta).clamp(0, count as i32 - 1) as usize;
    }

    /// Type a digit towards a number in `1..=max`, and say which one was
    /// named once it can no longer grow.
    ///
    /// The piano roll's rule, because a step grid has the same problem: `1`
    /// on a 16-step pattern might be step 1 or the front of step 12.
    pub fn type_digit(&mut self, ch: char, max: usize) -> Option<usize> {
        self.digits.push(ch);
        let Ok(number) = self.digits.parse::<usize>() else {
            self.digits.clear();
            return None;
        };
        if number == 0 || number > max {
            self.digits.clear();
            return None;
        }
        if number * 10 > max || self.digits.len() >= 2 {
            self.digits.clear();
            return Some(number);
        }
        None
    }
}
