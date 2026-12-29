//! Transport UI state — navigable elements in the transport bar.
//!
//! Pattern matches TrackElement: h/l navigates, Enter activates/locks, Esc releases.

/// Navigable elements in the transport bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportElement {
    Bpm,
    /// The song's key, beside the tempo it shares the song with.
    Key,
    Record,
    /// The punch: recording kept to the loop brace, and its pre-roll —
    /// beside record, which it narrows.
    Punch,
    /// Knob moves written into the automation lanes while the song plays
    /// — Space+A. Beside record, as Ableton's automation arm is.
    Write,
    /// Keep what was just played — Space+K from the transport row.
    Keep,
    Loop,
    Metronome,
    CountIn,
    /// Overdub or re-record — what R does to the bars it lands on.
    RecordMode,
}

impl TransportElement {
    pub fn move_right(self) -> Self {
        match self {
            Self::Bpm => Self::Key,
            Self::Key => Self::Record,
            Self::Record => Self::Punch,
            Self::Punch => Self::Write,
            Self::Write => Self::Keep,
            Self::Keep => Self::Loop,
            Self::Loop => Self::Metronome,
            Self::Metronome => Self::CountIn,
            Self::CountIn => Self::RecordMode,
            Self::RecordMode => Self::RecordMode,
        }
    }

    pub fn move_left(self) -> Self {
        match self {
            Self::Bpm => Self::Bpm,
            Self::Key => Self::Bpm,
            Self::Record => Self::Key,
            Self::Punch => Self::Record,
            Self::Write => Self::Punch,
            Self::Keep => Self::Write,
            Self::Loop => Self::Keep,
            Self::Metronome => Self::Loop,
            Self::CountIn => Self::Metronome,
            Self::RecordMode => Self::CountIn,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bpm => "bpm",
            Self::Key => "key",
            Self::Record => "rec",
            Self::Punch => "punch",
            Self::Write => "write",
            Self::Keep => "keep",
            Self::Loop => "loop",
            Self::Metronome => "met",
            Self::CountIn => "count",
            Self::RecordMode => "take",
        }
    }
}

/// State for transport pane navigation.
#[derive(Debug)]
pub struct TransportUiState {
    /// Which element the cursor is on.
    pub element: TransportElement,
    /// Whether the current element is "entered" (controls locked to it).
    pub editing: bool,
    /// The tonic the key cell turns while it is locked, kept while the
    /// scale is stepped to `off` so stepping back finds the same key.
    pub key_tonic: u8,
}

impl Default for TransportUiState {
    fn default() -> Self { Self::new() }
}

impl TransportUiState {
    pub fn new() -> Self {
        Self {
            element: TransportElement::Bpm,
            editing: false,
            key_tonic: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_navigation() {
        let e = TransportElement::Bpm;
        assert_eq!(e.move_right(), TransportElement::Key);
        assert_eq!(e.move_right().move_right(), TransportElement::Record);
        assert_eq!(TransportElement::Record.move_right(), TransportElement::Punch);
        assert_eq!(TransportElement::Punch.move_right(), TransportElement::Write);
        assert_eq!(TransportElement::Write.move_right(), TransportElement::Keep);
        assert_eq!(TransportElement::Keep.move_right(), TransportElement::Loop);
        assert_eq!(TransportElement::Loop.move_right(), TransportElement::Metronome);
        assert_eq!(TransportElement::Metronome.move_right(), TransportElement::CountIn);
        assert_eq!(TransportElement::CountIn.move_right(), TransportElement::RecordMode);
        assert_eq!(TransportElement::RecordMode.move_right(), TransportElement::RecordMode);
    }

    #[test]
    fn element_left_navigation() {
        assert_eq!(TransportElement::RecordMode.move_left(), TransportElement::CountIn);
        assert_eq!(TransportElement::CountIn.move_left(), TransportElement::Metronome);
        assert_eq!(TransportElement::Metronome.move_left(), TransportElement::Loop);
        assert_eq!(TransportElement::Loop.move_left(), TransportElement::Keep);
        assert_eq!(TransportElement::Keep.move_left(), TransportElement::Write);
        assert_eq!(TransportElement::Write.move_left(), TransportElement::Punch);
        assert_eq!(TransportElement::Punch.move_left(), TransportElement::Record);
        assert_eq!(TransportElement::Record.move_left(), TransportElement::Key);
        assert_eq!(TransportElement::Key.move_left(), TransportElement::Bpm);
        assert_eq!(TransportElement::Bpm.move_left(), TransportElement::Bpm);
    }
}
