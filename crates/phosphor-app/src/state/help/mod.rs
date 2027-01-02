//! The help topics behind Space+H, and how much of one fits on the screen.

/// One line of a help topic.
///
/// A reference card rather than prose: most of a topic is key-and-action
/// pairs, and the few sentences that are worth writing are the ones a key
/// table cannot say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpLine {
    /// A section inside the topic.
    Heading(&'static str),
    /// A key, and what it does.
    Key(&'static str, &'static str),
    /// A sentence.
    Note(&'static str),
    /// A blank line.
    Gap,
}

/// A help topic: what it is called, what it covers, and the card itself.
#[derive(Debug, Clone, Copy)]
pub struct HelpTopic {
    pub title: &'static str,
    pub summary: &'static str,
    pub body: &'static [HelpLine],
}

mod topics;

/// The title of the tour's row: Enter on it starts the tour rather than
/// opening a card.
pub const TOUR_TOPIC: &str = "tour";

/// The help topics, in the order the list shows them.
///
/// Every binding here is one that exists. They were read off the key
/// handlers, the bottom bar's own hint tables and the manual in `docs/`
/// rather than remembered, because a help page that is confidently wrong
/// costs more than no help page at all — which is what this was: nine
/// summaries with nothing behind them and an Enter key that did nothing.
pub const HELP_TOPICS: &[HelpTopic] = &[
    topics::tour::TOPIC,
    topics::navigation::TOPIC,
    topics::transport::TOPIC,
    topics::tracks::TOPIC,
    topics::clips::TOPIC,
    topics::piano_roll::TOPIC,
    topics::note_tools::TOPIC,
    topics::step_sequencer::TOPIC,
    topics::patterns::TOPIC,
    topics::chance::TOPIC,
    topics::fingers::TOPIC,
    topics::playground::TOPIC,
    topics::computer_keys::TOPIC,
    topics::effects::TOPIC,
    topics::sends::TOPIC,
    topics::mixer::TOPIC,
    topics::tonnetz::TOPIC,
    topics::wingman::TOPIC,
    topics::lfo::TOPIC,
    topics::automation::TOPIC,
    topics::instruments::TOPIC,
    topics::sampler::TOPIC,
    topics::plugins::TOPIC,
    topics::controllers::TOPIC,
    topics::external_synths::TOPIC,
    topics::dream_synth::TOPIC,
    topics::presets_sessions::TOPIC,
    topics::export::TOPIC,
    topics::audio_tracks::TOPIC,
    topics::comping::TOPIC,
    topics::pitch_edit::TOPIC,
    topics::midi_files::TOPIC,
    topics::tempo_ruler::TOPIC,
    topics::time_stretch::TOPIC,
    topics::arranging::TOPIC,
    topics::chord_track::TOPIC,
    topics::undo_history::TOPIC,
    topics::themes::TOPIC,
    topics::motion::TOPIC,
    topics::window::TOPIC,
    topics::mouse::TOPIC,
    topics::shortcuts::TOPIC,
];

/// How tall a help card is: as tall as the topic needs, capped by the
/// terminal and by [`HELP_BOX_MAX`].
///
/// Shared by the overlay that draws it and the loop that tells the menu how
/// much of a topic is on the screen, so scrolling and drawing cannot come to
/// different answers about where the bottom is.
#[must_use]
pub fn help_box_height(rows: u16, body_len: usize) -> u16 {
    let wanted = u16::try_from(body_len.saturating_add(3)).unwrap_or(HELP_BOX_MAX);
    wanted.min(HELP_BOX_MAX).min(rows.saturating_sub(2)).max(4)
}

/// The lines of a topic that fit in that card: the borders and the footer
/// are not topic.
#[must_use]
pub fn help_page_rows(rows: u16, body_len: usize) -> usize {
    (help_box_height(rows, body_len) as usize).saturating_sub(3)
}

/// The tallest the help body is allowed to be, however tall the terminal is.
const HELP_BOX_MAX: u16 = 24;
