//! The EQ's curve finds every band: each band's number lands inside the
//! drawing, on or off, at every width the panel draws a curve at.

use phosphor_app::state::FxView;
use phosphor_dsp::fx::eq::default_natural_params;

use super::eq::curve_lines;

/// A fresh EQ's eight numbers all land in the curve — the high-pass at
/// 30 Hz and the low-pass at 18 kHz, both off, among them — from the
/// narrowest pane that draws a curve to a wide one, and each in a column
/// and row of its own drawing.
#[test]
fn every_band_is_drawn_inside_the_curve_on_or_off() {
    let params = default_natural_params();
    for band in [0, 3, FxView::TRIM] {
        let view = FxView { band, ..FxView::default() };
        for (width, rows) in [(40, 6), (60, 8), (115, 20), (200, 30)] {
            let (lines, handles) = curve_lines(&params, 48_000.0, &view, width, rows);
            assert_eq!(lines.len(), rows + 1, "{width}x{rows}: the curve and its ticks");
            for (number, at) in handles.iter().enumerate() {
                let (x, y) = at.unwrap_or_else(|| panic!("band {} is not drawn at {width}x{rows}", number + 1));
                assert!(x < width && y < rows, "band {} at {x},{y} is outside {width}x{rows}", number + 1);
                let cell: String = lines[y].spans.iter().flat_map(|s| s.content.chars()).nth(x).into_iter().collect();
                // Only the selected band is sure to win a cell it shares.
                if number == band {
                    assert_eq!(cell, (number + 1).to_string(), "band {}'s cell", number + 1);
                }
            }
        }
    }
}

/// The first band sits at the curve's left end and the last at its
/// right: 30 Hz and 18 kHz on an axis of 20 Hz to 20 kHz, never clipped
/// off the edge.
#[test]
fn the_pass_bands_sit_at_the_ends_of_the_axis() {
    let params = default_natural_params();
    let (_, handles) = curve_lines(&params, 48_000.0, &FxView::default(), 120, 12);
    let (first, _) = handles[0].unwrap();
    let (last, _) = handles[7].unwrap();
    let plot = 120 - 5;
    assert!(first >= 5 && first < 5 + plot / 10, "band 1 at column {first}");
    assert!(last > 5 + plot * 9 / 10 && last < 120, "band 8 at column {last}");
}
