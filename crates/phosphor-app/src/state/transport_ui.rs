//! Transport UI state — navigable elements in the transport bar.
//!
//! Pattern matches TrackElement: h/l navigates, Enter activates/locks, Esc releases.

/// Navigable elements in the transport bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportElement {
    Bpm,
    Record,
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
            Self::Bpm => Self::Record,
            Self::Record => Self::Keep,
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
            Self::Record => Self::Bpm,
            Self::Keep => Self::Record,
            Self::Loop => Self::Keep,
            Self::Metronome => Self::Loop,
            Self::CountIn => Self::Metronome,
            Self::RecordMode => Self::CountIn,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bpm => "bpm",
            Self::Record => "rec",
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
}

impl Default for TransportUiState {
    fn default() -> Self { Self::new() }
}

impl TransportUiState {
    pub fn new() -> Self {
        Self {
            element: TransportElement::Bpm,
            editing: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_navigation() {
        let e = TransportElement::Bpm;
        assert_eq!(e.move_right(), TransportElement::Record);
        assert_eq!(e.move_right().move_right(), TransportElement::Keep);
        assert_eq!(e.move_right().move_right().move_right(), TransportElement::Loop);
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
        assert_eq!(TransportElement::Keep.move_left(), TransportElement::Record);
        assert_eq!(TransportElement::Record.move_left(), TransportElement::Bpm);
        assert_eq!(TransportElement::Bpm.move_left(), TransportElement::Bpm);
    }
}
