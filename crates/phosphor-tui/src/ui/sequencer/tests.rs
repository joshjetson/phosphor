use super::grid::{geometry, Geometry};
use super::panels::knob_of;
use super::*;
use phosphor_app::state::InstrumentType;

fn panel<'a>(state: &'a SequencerState, view: &'a SequencerView) -> Seq<'a> {
    Seq {
        state,
        view,
        focused: true,
        width: 120,
        playhead: None,
        countdown: None,
        colour: theme::track_color(0),
        child: None,
        kit: None,
        lane_window: LANES,
        clips: 0,
    }
}

/// Every knob the grid can draw is exactly as wide as it says it is —
/// the wrapper trusts that count, and a knob one cell wider than its
/// own answer gets cut in half by the right edge of the panel.
#[test]
fn a_knob_is_as_wide_as_it_says_it_is() {
    let view = SequencerView::new();
    for child in [InstrumentType::DrumRack, InstrumentType::Juno60] {
        let state = SequencerState::new(child);
        let seq = panel(&state, &view);
        let every: Vec<SeqKnob> = crate::app::sequencer_keys::step_knobs(&state)
            .iter()
            .chain(crate::app::sequencer_keys::PATTERN_KNOBS.iter())
            .copied()
            .collect();
        for knob in every {
            let drawn = knob_of(&seq, knob);
            let cells: usize = seq
                .panel(SeqBand::Step)
                .spans(&drawn, 0)
                .iter()
                .map(|span| span.content.chars().count())
                .sum();
            assert_eq!(cells, drawn.width(), "{} draws {cells} cells", drawn.label);
        }
    }
}

/// A step is a button, and a button that has shrunk to one character is
/// not one. Below the width that fits them the pattern pages instead —
/// sixteen steps of three columns is fifty-five, which is exactly what an
/// eighty-column terminal has left after the instrument panel.
#[test]
fn steps_are_buttons_and_a_long_pattern_pages_rather_than_shrinking() {
    let state = SequencerState::new(InstrumentType::DrumRack);
    let view = SequencerView::new();
    let mut seq = panel(&state, &view);

    seq.width = 55;
    let full = geometry(&seq);
    assert_eq!((full.cell, full.count, full.pages), (3, 16, 1), "80 columns is a full grid");
    assert_eq!(full.x_of(0), Some(LABEL_W));
    assert_eq!(full.x_of(4), Some(LABEL_W + 13), "the beats are not grouped");

    seq.width = 54;
    assert_eq!(geometry(&seq).cell, 2, "a narrower panel goes to two columns");

    seq.width = 20;
    let tight = geometry(&seq);
    assert!(tight.cell >= 2, "a step was squeezed below two columns");
    assert!(tight.pages > 1, "a grid that cannot fit was not paged");
    assert!(
        Geometry::width(tight.cell, tight.count) <= 20,
        "a page wider than the panel it is drawn in",
    );
}

/// A paged pattern shows the page the cursor is standing on, so walking
/// past step sixteen turns over rather than walking off the screen.
#[test]
fn the_page_follows_the_cursor() {
    use phosphor_app::sequencer::ops::{dispatch, SeqOp};

    let mut track = phosphor_app::state::TrackState::new(
        "seq",
        0,
        false,
        phosphor_core::project::TrackKind::Instrument,
        Vec::new(),
    );
    track.sequencer = Some(Box::new(SequencerState::new(InstrumentType::DrumRack)));
    dispatch(&mut track, SeqOp::CycleLength(2)); // 16 → 32
    dispatch(&mut track, SeqOp::SelectStep(20));

    let state = track.sequencer.as_deref().unwrap();
    let view = SequencerView::new();
    let mut seq = panel(state, &view);
    seq.width = 55;

    let geometry = geometry(&seq);
    assert_eq!(geometry.pages, 2);
    assert_eq!(geometry.first, 16, "the page with the cursor on it is not the one shown");
    assert!(geometry.x_of(20).is_some());
    assert!(geometry.x_of(4).is_none(), "a step from the other page was drawn");
}
