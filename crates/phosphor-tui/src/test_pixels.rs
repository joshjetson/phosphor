//! A window's full-resolution pictures (`pixels`), from the real app's
//! screens: the timeline's audio and note clips, the piano roll while it
//! plays, the mixer's meters, a synth's knobs and the chop screen's
//! waveform each say what they picture — and in a terminal nothing is
//! said, nothing worked out, and the cells a window gets are the very
//! cells the terminal gets.

#[cfg(test)]
pub(crate) mod tests {
    use ratatui::style::Color;

    use crate::app::App;
    use crate::pixels::tests::{sink_untouched, Window};
    use crate::pixels::{self, Overlays, Shape};
    use crate::test_pixels_scenes::tests::*;


    fn count(o: &Overlays, of: impl Fn(&Shape) -> bool) -> usize {
        o.shapes.iter().filter(|s| of(s)).count()
    }

    /// In a terminal every screen draws as it always did and not one
    /// picture is worked out: the sink this thread would keep them in has
    /// never held a thing.
    #[test]
    fn a_terminal_works_out_no_pictures_on_any_screen() {
        assert!(!pixels::on());
        for (name, scene) in SCENES {
            let mut app = scene();
            for (w, h) in [(140, 42), (60, 16)] {
                let _ = draw(&mut app, w, h);
            }
            assert!(sink_untouched(), "{name}: the terminal kept a picture");
        }
    }

    /// A window gets the very cells the terminal gets, on every screen and
    /// at both sizes: the pictures go beside the cells, never into them.
    #[test]
    fn a_window_gets_the_terminals_own_cells() {
        for (name, scene) in SCENES {
            for (w, h) in [(140, 42), (60, 16)] {
                let terminal = draw(&mut scene(), w, h);
                let _window = Window::open();
                let (window, pictures) = drawn_in_a_window(&mut scene(), w, h);
                assert!(terminal == window, "{name} at {w}x{h}: a window's cells differ from the terminal's");
                assert!(!pictures.is_empty() || (name == "face" && w == 60), "{name} at {w}x{h}: no pictures at all");
            }
        }
    }

    /// The timeline: the audio clip a waveform a pixel a column across its
    /// width, the note clip a bar a note.
    #[test]
    fn the_timeline_pictures_its_clips() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut timeline(), 140, 42);
        let columns: usize = o.shapes.iter().map(|s| if let Shape::Wave { columns, .. } = s { (columns[1] - columns[0]) as usize / 2 } else { 0 }).sum();
        assert!(columns > 16 * 8, "the waveform is {columns} columns");
        let loud = o.values.chunks(2).filter(|p| p[1] - p[0] > 0.5).count();
        assert!(loud > 0, "the drum hits are not in the waveform");
        let bars = count(&o, |s| matches!(s, Shape::Box { at, .. } if at[3] - at[1] == 0.25));
        assert!(bars >= 8, "{bars} note bars");
    }

    /// The roll: every note in sight a box with its ring, brighter the
    /// harder it was played; the grid's lines; the highlight boxed; and
    /// the playhead between two cells, where the terminal can only say
    /// which cell.
    #[test]
    fn the_roll_pictures_its_notes_the_grid_and_the_playhead() {
        let _window = Window::open();
        let (cells, o) = drawn_in_a_window(&mut roll(), 140, 42);
        let bodies: Vec<Color> = o
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Box { hollow, ink, .. } if *hollow == 0.0 => Some(ink.colour),
                _ => None,
            })
            .collect();
        assert!(bodies.len() >= 8, "{} notes", bodies.len());
        let mut distinct = bodies.clone();
        distinct.dedup();
        assert!(distinct.len() > 3, "the velocities all drew one colour");
        let upright = |s: &Shape| matches!(s, Shape::Line { at, .. } if at[0] == at[2]);
        assert!(count(&o, upright) > 4, "no grid lines");
        let playhead = o.shapes.iter().rev().find_map(|s| match s {
            Shape::Line { at, ink, .. } if at[0] == at[2] && ink.colour == crate::theme::playhead_fg() => Some(at[0]),
            _ => None,
        });
        let x = playhead.expect("no playhead");
        assert!(x.fract() != 0.0, "the playhead stood on a cell's edge: {x}");
        let ringed = count(&o, |s| matches!(s, Shape::Box { hollow, inset, .. } if *hollow == 1.5 && *inset == 0.0));
        assert_eq!(ringed, 1, "the highlight is not boxed");
        // The notes' cells are the roll's: their symbols are the picture's.
        let roll = &o.overlays[o.overlays.len() - 1];
        assert!(o.cells_of(roll).iter().all(|c| c.takes), "a grid cell kept its symbol");
        assert!(cells.area.width == 140);
    }

    /// The mixer: each loud strip's meters filled in bands, its peak a
    /// tick, the fader's cap a rounded box.
    #[test]
    fn the_mixer_pictures_its_meters_and_faders() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut mixer(), 140, 42);
        let bands = count(&o, |s| matches!(s, Shape::Box { round, .. } if *round == 0.0));
        assert!(bands > 20, "{bands} bands of meter");
        let caps = count(&o, |s| matches!(s, Shape::Box { round, inset, .. } if *round == 2.0 && *inset == 1.0));
        assert!(caps >= 3, "{caps} fader caps");
    }

    /// A synth's face: every knob its track, its lit arc and its pointer.
    #[test]
    fn a_face_pictures_its_knobs() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut face(), 140, 42);
        let arcs = count(&o, |s| matches!(s, Shape::Arc { .. }));
        let spokes = count(&o, |s| matches!(s, Shape::Spoke { .. }));
        assert!(spokes >= 2, "{spokes} knobs");
        assert!(arcs >= 2 * spokes, "{arcs} arcs for {spokes} knobs");
    }

    /// The chop screen: the waveform a pixel a column across the whole
    /// pane, the peaks and the loudness inside them.
    #[test]
    fn the_chop_screen_pictures_its_waveform() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut chop(), 140, 42);
        let mut total = 0.0;
        for shape in &o.shapes {
            if let Shape::Wave { at, columns, .. } = shape {
                let n = (columns[1] - columns[0]) as f32 / 2.0;
                assert_eq!(n, ((at[2] - at[0]) * 16.0).round(), "a run of the waveform is not a column a pixel");
                total += at[2] - at[0];
            }
        }
        assert!(total >= 2.0 * 60.0, "the peaks and the loudness cover {total} cells");
    }

    /// The window is told of a frame only when something on it changed:
    /// the same screen twice is no news; the playhead moved by less than a
    /// cell — the same cells — is.
    #[test]
    fn a_picture_moving_inside_a_cell_is_news_and_the_same_one_is_not() {
        let _window = Window::open();
        let mut app = roll();
        let (cells, mut shown) = drawn_in_a_window(&mut app, 140, 42);
        let _ = draw(&mut app, 140, 42);
        assert!(!pixels::take(&mut shown), "the same frame was news");
        let at = app.engine.transport.position_ticks();
        app.engine.transport.set_position(at + 4);
        let moved = draw(&mut app, 140, 42);
        assert!(moved == cells, "four ticks moved a cell; pick a smaller step");
        assert!(pixels::take(&mut shown), "the playhead moved and the window was not told");
    }

    /// A menu, the tour's card and the effects browser each cover the
    /// pictures drawn before them, so a window keeps those pictures out of
    /// them even where a cell looks just like the one under it.
    #[test]
    fn whatever_is_drawn_over_the_screen_covers_the_pictures_under_it() {
        let _window = Window::open();
        for (name, scene) in OVER {
            let (_, o) = drawn_in_a_window(&mut scene(), 140, 42);
            let covered = o.covers.iter().any(|c| {
                o.overlays[..c.after as usize].iter().any(|p| {
                    let (a, b) = (p.area, c.area);
                    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
                })
            });
            let areas: Vec<_> = o.overlays.iter().map(|p| p.area).collect();
            assert!(covered, "{name}: nothing covers the pictures it is drawn over: {:?} over {areas:?}", o.covers);
        }
    }

    /// The roll's lane draws each velocity a stem with a dot on top, the
    /// overview strip outlines the stretch in sight, and the pads' small
    /// picture and the audio panel's close look are waveforms too.
    #[test]
    fn the_lane_the_strip_and_the_panels_are_pictured() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut roll(), 140, 42);
        let caps = count(&o, |s| matches!(s, Shape::Dot { size, .. } if *size == 5.0));
        assert!(caps >= 8, "{caps} velocity stems");
        let outline = count(&o, |s| matches!(s, Shape::Box { round, hollow, .. } if *round == 1.0 && *hollow == 1.0));
        assert_eq!(outline, 1, "the overview strip's box is not outlined");
        for (name, scene) in [("pads", pads as fn() -> App), ("timeline", timeline)] {
            let (_, o) = drawn_in_a_window(&mut scene(), 140, 42);
            let waves: Vec<u16> = o
                .overlays
                .iter()
                .filter(|p| o.shapes_of(p).iter().any(|s| matches!(s, Shape::Wave { .. })))
                .map(|p| p.area.y)
                .collect();
            let want = if name == "timeline" { 2 } else { 1 };
            assert!(waves.len() >= want, "{name}: {} waveforms at rows {waves:?}", waves.len());
        }
    }

    /// The mixer's notch points at each cap where the picture puts it: two
    /// slanting strokes a strip.
    #[test]
    fn the_notch_points_at_the_cap() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut mixer(), 140, 42);
        let strokes = count(&o, |s| matches!(s, Shape::Line { at, .. } if at[0] != at[2] && at[1] != at[3]));
        assert!(strokes >= 2 * 3, "{strokes} notch strokes");
    }

    /// The box the mouse draws over the lanes is see-through in a window: a
    /// faint fill and an outline, every cell under it keeping its symbol.
    #[test]
    fn the_mouse_box_is_see_through() {
        let _window = Window::open();
        let mut app = timeline();
        let (cells, o) = banded(&mut app);
        // Other pictures take no cells either (the play state's aura): the
        // box is the one of them with a box in it.
        let see_through = |p: &&crate::pixels::Overlay| o.cells_of(p).iter().all(|c| !c.takes);
        let band = o.overlays.iter().filter(see_through).find(|p| o.shapes_of(p).iter().any(|s| matches!(s, Shape::Box { .. }))).expect("no box");
        assert!(o.shapes_of(band).iter().any(|s| matches!(s, Shape::Box { ink, .. } if ink.alpha < 100)));
        assert!(cells.area.width == 140);
    }
}
