//! The pads screen's drawing: kits to draw from, shared with the other
//! sampler files' tests, and the band, list and panel held to their width.

use super::*;
use phosphor_plugin::sample::SamplePcm;
use std::path::PathBuf;
use std::sync::Arc;

/// A kit with two sounds on C4, the second of which has lost its file.
/// One second of audio, so a length reads as `1.00s`.
pub(in crate::ui::sampler) fn kit() -> SamplerState {
    let mut state = SamplerState::new();
    let pcm = Arc::new(SamplePcm {
        data: vec![0.0; 44_100],
        channels: 1,
        sample_rate: 44_100.0,
    });
    let pad = SamplerState::pad_of_note(60).unwrap();
    state.add_wav_layer(pad, PathBuf::from("kick.wav"), Arc::clone(&pcm)).unwrap();
    state.add_wav_layer(pad, PathBuf::from("clap.wav"), pcm).unwrap();
    state.pads[pad].layers[1].pcm = None;
    state.cursor = pad;
    state
}

/// A kit whose C4 pad carries a ramp: every column of it is a different
/// height, so a picture that is not being drawn is obvious.
pub(in crate::ui::sampler) fn ramp_kit(frames: usize) -> SamplerState {
    let mut state = SamplerState::new();
    let data: Vec<f32> =
        (0..frames).map(|i| (i as f32 / frames as f32) * 2.0 - 1.0).collect();
    let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: 44_100.0 });
    let pad = SamplerState::pad_of_note(60).unwrap();
    state.add_wav_layer(pad, PathBuf::from("ramp.wav"), pcm).unwrap();
    state.cursor = pad;
    state
}

/// The same kit in keys mode, with one zone over C3-B4 rooted at C4 —
/// two octaves of a piano, which is what a zone is for.
pub(in crate::ui::sampler) fn zoned() -> SamplerState {
    let mut state = kit();
    state.mode = phosphor_app::sampler::MapMode::Keys;
    let pcm = Arc::new(SamplePcm {
        data: vec![0.0; 44_100],
        channels: 1,
        sample_rate: 44_100.0,
    });
    let mut pad = PadState::empty(60);
    pad.add_wav(PathBuf::from("piano.wav"), pcm, "zone").unwrap();
    state.zones.push(phosphor_app::sampler::Zone::new(
        SamplerState::pad_of_note(48).unwrap(),
        SamplerState::pad_of_note(71).unwrap(),
        pad,
    ));
    state.cursor = SamplerState::pad_of_note(60).unwrap();
    state
}

pub(in crate::ui::sampler) fn map<'a>(
    state: &'a SamplerState,
    view: &'a SamplerView,
) -> Map<'a> {
    Map {
        state,
        view,
        focused: true,
        colour: theme::track_color(0),
        source: None,
        rate: 44_100.0,
        chop: None,
        song_bpm: 120.0,
    }
}

pub(in crate::ui::sampler) fn text(lines: &[Line<'static>]) -> String {
    lines
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn cells(line: &Line<'static>) -> usize {
    line.spans.iter().map(|s| s.content.chars().count()).sum()
}

/// No row of any section runs past the width it was given — the defect
/// that cuts a knob in half at the right edge of the pane.
#[test]
fn nothing_runs_past_the_right_edge() {
    // Both modes, because keys mode draws two sections the pad map does
    // not — the rule under the band and the zone list — and a row one
    // cell too long is cut in half by the edge of the pane either way.
    for state in [kit(), zoned()] {
        let view = SamplerView::new();
        let map = map(&state, &view);
        for width in [1usize, 8, 20, 29, 38, 57, 95, 200] {
            for line in band_lines(&map, width) {
                assert!(cells(&line) <= width.max(1), "band row in {width} columns");
            }
            for line in side_list(&map, width, 10) {
                assert!(
                    cells(&line) <= width,
                    "a {}-cell list row in {width} columns: {:?}",
                    cells(&line),
                    text(&[line.clone()]),
                );
            }
            for line in panel_lines(&map, width, 20) {
                assert!(
                    cells(&line) <= width.max(MIN_PANEL_W),
                    "a {}-cell panel row in {width} columns: {:?}",
                    cells(&line),
                    text(&[line.clone()]),
                );
            }
        }
    }
}

/// Keys mode costs one row more than pads mode and no more than that,
/// and the row it costs is the rule.
#[test]
fn the_rule_is_the_only_row_keys_mode_adds() {
    let view = SamplerView::new();
    let pads = band_lines(&map(&kit(), &view), 120).len();
    let keys = zoned();
    assert_eq!(band_lines(&map(&keys, &view), 120).len(), pads + 1);
}

/// The caret is over the key it names, wherever the band has scrolled
/// to — including both ends of the bed, where the window is hard
/// against the wall.
#[test]
fn the_caret_sits_over_the_pad_it_names() {
    let mut state = kit();
    let view = SamplerView::new();
    for note in [21u8, 60, 61, 84, 108] {
        state.cursor = SamplerState::pad_of_note(note).unwrap();
        let map = map(&state, &view);
        for width in [30usize, 60, 108, 120] {
            let lines = band_lines(&map, width);
            let caret = cells(&lines[0]).saturating_sub(1);
            let lo = keyboard::window_lo(LOW, HIGH, width, note);
            assert_eq!(
                caret,
                keyboard::column_of(lo, note),
                "note {note} at width {width}",
            );
            assert!(caret < width, "the caret is off the right edge");
        }
    }
}

/// The band paints what is on the bed: the pad under the caret in the
/// theme's amber, a pad with a missing file in red, a filled pad in the
/// track's colour, and an empty one in neither.
#[test]
fn the_band_paints_what_is_on_the_bed() {
    let mut state = kit();
    // A second pad, filled and whole, and a third left empty.
    let pcm =
        Arc::new(SamplePcm { data: vec![0.0; 10], channels: 1, sample_rate: 44_100.0 });
    let filled = SamplerState::pad_of_note(64).unwrap();
    state.add_wav_layer(filled, PathBuf::from("hat.wav"), pcm).unwrap();
    let view = SamplerView::new();

    // The last of the five rows is white-key body all the way across,
    // so a white key's colour is read there.
    fn colour_at(state: &SamplerState, view: &SamplerView, note: u8) -> Color {
        let lines = band_lines(&map(state, view), 200);
        let lo = keyboard::window_lo(LOW, HIGH, 200, note);
        let column = keyboard::column_of(lo, note);
        let mut seen = 0usize;
        for span in &lines[keyboard::ROWS].spans {
            let cells = span.content.chars().count();
            if seen + cells > column {
                return span.style.bg.expect("a key with no colour");
            }
            seen += cells;
        }
        panic!("note {note} is not on the band");
    }

    assert_eq!(
        colour_at(&state, &view, 60),
        theme::amber_bright_val(),
        "the caret pad is not lit",
    );
    // With the caret elsewhere, the same pad shows what is wrong with it.
    state.cursor = 0;
    assert_eq!(
        colour_at(&state, &view, 60),
        theme::rec_active_val(),
        "a missing file is not red",
    );
    assert_eq!(
        colour_at(&state, &view, 64),
        theme::track_color(0),
        "a filled pad is not lit",
    );
    assert_eq!(
        colour_at(&state, &view, 65),
        theme::piano_white_bg(),
        "an empty pad is lit",
    );
}
