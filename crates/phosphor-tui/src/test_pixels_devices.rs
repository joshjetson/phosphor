//! The window's pictures of the devices that were plain boxes: the DX7's
//! chain tile, the CS-80's ribbon and keys, the vocoder's bands, the pitch
//! shifter's strip, the time processor's sweeps, the limiter's meter and
//! the travel bars in the parameter lists — each drawn with the very cells
//! the terminal gets, and saved for the screenshots.

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use phosphor_core::fx::{BandBlock, BandFlags, BandMeter, GrBallistics, GrMeter};

    use crate::app::App;
    use crate::pixels::tests::{sink_untouched, Window};
    use crate::pixels::{Overlays, Shape};
    use crate::state::*;
    use crate::test_pixels_faces::tests::{effect, face};
    use crate::test_pixels_scenes::tests::{draw, drawn_in_a_window, save};

    /// The track's first effect, to hand it readings.
    fn slot(app: &mut App) -> &mut FxInstance {
        let t = app.nav.track_cursor;
        &mut app.nav.tracks[t].fx_chain[0]
    }

    /// A vocoder singing: a voice keyed, its bands up in a vowel's shape
    /// over a carrier that fills most of them, some consonant in it.
    pub(crate) fn vocoder_singing() -> App {
        let mut app = effect(FxType::Vocoder);
        let meter = Arc::new(BandMeter::new());
        // Two formants, the first strong, over a carrier falling to the top.
        let formant = |b: f32, at: f32, width: f32| (-((b - at) / width).powi(2)).exp();
        let level: Vec<f32> = (0..20).map(|b| 0.004 + 0.3 * formant(b as f32, 4.0, 2.5) + 0.12 * formant(b as f32, 12.0, 2.0)).collect();
        let carrier: Vec<f32> = (0..20).map(|b| 0.25 / (1.0 + b as f32 * 0.25)).collect();
        let flags = BandFlags { engaged: true, ..BandFlags::default() };
        let block = BandBlock { level: &level, carrier: &carrier, unvoiced: 0.4, flags, pitch: None };
        meter.publish(&block, 64, 48_000.0);
        let s = slot(&mut app);
        s.bands = Some(meter);
        s.key.source = Some(0);
        app
    }

    /// A limiter taking off about four decibels, its transient deeper.
    pub(crate) fn limiter_working() -> App {
        let mut app = effect(FxType::Limiter);
        let meter = Arc::new(GrMeter::new());
        let mut ballistics = GrBallistics::new();
        ballistics.publish(&meter, 0.5, 64, 48_000.0);
        for _ in 0..200 {
            ballistics.publish(&meter, 0.63, 64, 48_000.0);
        }
        slot(&mut app).gr = Some(meter);
        app
    }

    /// A synth's parameters in the list beside the roll, their travel bars
    /// in a column.
    pub(crate) fn synth_list() -> App {
        let mut app = face(InstrumentType::Synth, 0);
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app
    }

    type Make = fn() -> App;

    /// The scenes, by name.
    pub(crate) fn scenes() -> Vec<(&'static str, Make)> {
        vec![
            ("dx7-tile", || face(InstrumentType::DX7, 0)),
            ("cs80-strip", || face(InstrumentType::Cs80, 0)),
            ("vocoder-singing", vocoder_singing),
            ("pitch-strip", || effect(FxType::PitchShifter)),
            ("time-sweeps", || effect(FxType::TimeProcessor)),
            ("limiter-working", limiter_working),
            ("synth-sliders", synth_list),
        ]
    }

    fn count(o: &Overlays, of: fn(&Shape) -> bool) -> usize {
        o.shapes.iter().filter(|s| of(s)).count()
    }

    /// Each scene's cells are the terminal's, at both sizes, the terminal
    /// keeping no picture.
    #[test]
    fn the_devices_keep_the_terminals_cells() {
        for (name, make) in scenes() {
            for (w, h) in [(140, 42), (60, 16)] {
                let terminal = draw(&mut make(), w, h);
                assert!(sink_untouched(), "{name}: the terminal kept a picture");
                let _window = Window::open();
                let (window, _) = drawn_in_a_window(&mut make(), w, h);
                assert!(terminal == window, "{name} at {w}x{h}: a window's cells differ from the terminal's");
            }
        }
    }

    /// The DX7's chain tile, empty in a terminal, holds its carriers'
    /// envelopes in a window: a two-row picture of curves.
    #[test]
    fn the_dx7_tile_is_pictured() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut face(InstrumentType::DX7, 0), 140, 42);
        let tile = o.overlays.iter().find(|ov| ov.area.h == 2 && o.shapes_of(ov).iter().any(|s| matches!(s, Shape::Curve { .. })));
        assert!(tile.is_some(), "no picture in the DX7's tile");
    }

    /// The CS-80's keys are keys — a shaded body each, white and black —
    /// and its ribbon a strip.
    #[test]
    fn the_cs80_strip_is_keys_and_a_ribbon() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut face(InstrumentType::Cs80, 0), 140, 42);
        let keys = o.overlays.iter().map(|ov| o.shapes_of(ov)).max_by_key(|s| s.iter().filter(|s| matches!(s, Shape::Shade { .. })).count());
        let shades = keys.map_or(0, |s| s.iter().filter(|s| matches!(s, Shape::Shade { .. })).count());
        assert!(shades >= 50, "{shades} keys");
        assert!(count(&o, |s| matches!(s, Shape::Box { hollow, .. } if *hollow > 0.0)) >= 1, "no ribbon");
    }

    /// The vocoder's bands are bars, the consonants' too, and the pitch
    /// shifter's and the time processor's marks are drawn.
    #[test]
    fn the_effects_draw_their_readings() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut vocoder_singing(), 140, 42);
        assert!(count(&o, |s| matches!(s, Shape::Shade { round, .. } if *round == 2.0)) >= 10, "the bands are not bars");
        let (_, o) = drawn_in_a_window(&mut effect(FxType::PitchShifter), 140, 42);
        assert!(count(&o, |s| matches!(s, Shape::Dot { .. })) >= 18, "the ruler's semitones");
        let (_, o) = drawn_in_a_window(&mut effect(FxType::TimeProcessor), 140, 42);
        assert!(count(&o, |s| matches!(s, Shape::Box { hollow, .. } if *hollow > 1.0)) >= 2, "each line's knob a key");
        let (_, o) = drawn_in_a_window(&mut limiter_working(), 140, 42);
        assert!(count(&o, |s| matches!(s, Shape::Glow { .. })) >= 1, "the reduction is not lit");
    }

    /// The travel bars beside the roll are sliders, one a parameter row.
    #[test]
    fn the_travel_bars_are_sliders() {
        let _window = Window::open();
        let (cells, o) = drawn_in_a_window(&mut synth_list(), 140, 42);
        let bars = (0..cells.area.height).filter(|&y| (0..cells.area.width).any(|x| cells[(x, y)].symbol() == "\u{2591}")).count();
        let sliders = o.overlays.iter().filter(|ov| ov.area.h == 1 && o.shapes_of(ov).first().is_some_and(|s| matches!(s, Shape::Line { .. }))).count();
        assert!(bars >= 5, "{bars} bars on the screen");
        assert!(sliders >= bars, "{sliders} sliders for {bars} rows of bars");
    }

    /// Saved for `phosphor-gui`'s `draw_a_terminal_dump`: `PHOS_PIXELS_DUMP`
    /// the folder; run by hand with `--ignored`.
    #[test]
    #[ignore]
    fn dump_the_devices_for_the_window() {
        let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
        let _window = Window::open();
        for &(theme, tag) in &[(0usize, ""), (2, "-gruvbox"), (10, "-synthwave"), (15, "-paper")] {
            crate::theme::set_theme(theme);
            for (name, make) in scenes() {
                let sizes: &[(u16, u16)] = if theme == 0 { &[(140, 42), (60, 16)] } else { &[(140, 42)] };
                for &(w, h) in sizes {
                    let (cells, pictures) = drawn_in_a_window(&mut make(), w, h);
                    save(&dir, &format!("{name}-{w}x{h}{tag}"), &cells, &pictures);
                }
            }
        }
        crate::theme::set_theme(0);
    }
}
