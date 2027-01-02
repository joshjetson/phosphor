//! The piano roll's motion in a window: the live lanes' falling notes and
//! the playhead's column as lit lines of light rather than cells, moving
//! with the song and resting when it stops. The terminal is told none of
//! it.

#[cfg(test)]
pub(crate) mod tests {
    use phosphor_app::motion::Level;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::transport::Transport;

    use crate::app::App;
    use crate::pixels::tests::{sink_untouched, Window};
    use crate::pixels::{Overlays, Shape};
    use crate::state::*;
    use crate::test_pixels_scenes::tests::{app, draw, drawn_in_a_window, midi_clip, save};

    const BEAT: i64 = Transport::PPQ;

    /// A clip of `line`'s notes, one every `step` ticks, `len` long.
    fn clip_of(line: &[u8], step: i64, len: i64, beats: i64) -> Clip {
        let mut clip = midi_clip(0, beats);
        clip.notes = (0..beats * BEAT / step)
            .map(|i| NoteSnapshot::new(line[i as usize % line.len()], 70 + ((i * 29) % 57) as u8, i * step, len))
            .collect();
        clip
    }

    /// A small song playing with the roll open on its lead: a lead, a bass
    /// and chords, so the live lanes beside a wide roll have three roads of
    /// notes coming down. `frames` of 16 ms have been followed at 120 beats
    /// a minute, so each frame is the one after the last.
    pub(crate) fn song_roll(frames: u64, level: Level) -> App {
        let mut app = app();
        for _ in 0..3 {
            app.create_instrument_track(InstrumentType::Synth);
        }
        app.place_clip(0, midi_clip(0, 8));
        app.place_clip(1, clip_of(&[36, 36, 43, 41], BEAT, BEAT / 3, 8));
        let mut chords = clip_of(&[60, 64, 67], 2 * BEAT / 3, 2 * BEAT - 40, 8);
        for n in &mut chords.notes {
            // Three notes a chord, all on its downbeat.
            n.start_tick -= n.start_tick % (2 * BEAT);
        }
        app.place_clip(2, chords);
        app.nav.open_clip_view(0, 0);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        // The lead's rows on screen, with three tracks above the roll, so
        // the note the playhead strikes is in view.
        app.nav.clip_view.piano_roll.view_bottom_note = 59;
        app.nav.motion.level = level;
        app.engine.transport.play();
        let per_ms = BEAT as f64 * 2.0 / 1000.0;
        let start = 2 * BEAT - 40;
        for f in 0..=frames {
            let now = 10_000 + f * 16;
            app.engine.transport.set_position(start + (f as f64 * 16.0 * per_ms) as i64);
            let snap = app.engine.transport.snapshot();
            let mut motion = std::mem::take(&mut app.nav.motion);
            motion.follow(&app.nav, &snap, now, 0);
            app.nav.motion = motion;
        }
        app
    }

    /// A window wide enough for the live lanes beside the roll.
    const WIDE: (u16, u16) = (180, 48);

    fn slants(o: &Overlays) -> impl Iterator<Item = &Shape> {
        o.shapes.iter().filter(|s| matches!(s, Shape::Slant { .. }))
    }

    /// A beam: a slanted body lit at its foot and gone at its top.
    fn beams(o: &Overlays) -> usize {
        slants(o).filter(|s| matches!(s, Shape::Slant { shade, round: false, .. } if shade[0].alpha == 0 && shade[1].alpha > 0)).count()
    }

    /// The travelling highlight: the one soft light four hairs soft.
    fn shimmers(o: &Overlays) -> usize {
        o.shapes.iter().filter(|s| matches!(s, Shape::Glow { soft, .. } if *soft == 4.0)).count()
    }

    /// The playhead's rounded body: a round slant as wide at its top as at
    /// its foot, the height of the roll.
    fn rods(o: &Overlays) -> usize {
        slants(o).filter(|s| matches!(s, Shape::Slant { top, bottom, round: true, y, .. } if top == bottom && y[1] - y[0] > 4.0)).count()
    }

    /// The window gets the terminal's very cells while the roll and the
    /// lanes play, at every size, and the terminal keeps no picture.
    #[test]
    fn the_window_keeps_the_terminals_cells_while_the_roll_plays() {
        for (w, h) in [(140, 42), (60, 16), WIDE] {
            let terminal = draw(&mut song_roll(10, Level::Full), w, h);
            assert!(sink_untouched(), "the terminal kept a picture at {w}x{h}");
            let _window = Window::open();
            let (window, pictures) = drawn_in_a_window(&mut song_roll(10, Level::Full), w, h);
            assert!(terminal == window, "{w}x{h}: a window's cells differ from the terminal's");
            assert!(rods(&pictures) > 0, "{w}x{h}: the playhead is no rod");
        }
    }

    /// The lanes are a road of slanted lanes, their notes rounded bars on
    /// it, a beam rising where a note sounds, and the hit line a line.
    #[test]
    fn the_lanes_are_a_road_of_lit_shapes() {
        let _window = Window::open();
        let (_, o) = drawn_in_a_window(&mut song_roll(10, Level::Full), WIDE.0, WIDE.1);
        let road = slants(&o).filter(|s| matches!(s, Shape::Slant { shade, round: false, .. } if shade[0].alpha == 255)).count();
        assert!(road >= 3, "three lanes, a slant each: {road}");
        let bars = slants(&o).filter(|s| matches!(s, Shape::Slant { round: true, top, bottom, .. } if top != bottom)).count();
        assert!(bars >= 6, "the notes coming down are rounded bars: {bars}");
        assert!(beams(&o) > 0, "no beam rises while notes sound");
        // The lanes only draw while playing: at 140 columns there are none.
        let (_, narrow) = drawn_in_a_window(&mut song_roll(10, Level::Full), 140, 42);
        assert_eq!(beams(&narrow), 0);
    }

    /// The motion is a function of the song and the clock: the same frame
    /// reached twice is the same picture, and the next one moves.
    #[test]
    fn each_frame_is_a_function_of_the_song_and_the_clock() {
        let _window = Window::open();
        let frame = |f| drawn_in_a_window(&mut song_roll(f, Level::Full), WIDE.0, WIDE.1).1;
        assert!(frame(10) == frame(10), "the same frame drew two pictures");
        assert!(frame(10) != frame(11), "the next frame did not move");
    }

    /// Stopped, nothing moves: the lanes are gone, the playhead with them,
    /// and however far the clock runs the picture stays the same, so the
    /// window rests.
    #[test]
    fn a_stopped_song_draws_nothing_new() {
        let _window = Window::open();
        let mut app = song_roll(10, Level::Full);
        app.engine.transport.stop();
        // The sparks already thrown finish their flight first.
        app.nav.motion.now_ms += 5_000;
        let (_, first) = drawn_in_a_window(&mut app, WIDE.0, WIDE.1);
        app.nav.motion.now_ms += 5_000;
        let (_, later) = drawn_in_a_window(&mut app, WIDE.0, WIDE.1);
        assert!(first == later, "the picture changed with the song stopped");
        assert_eq!((beams(&first), rods(&first), shimmers(&first)), (0, 0, 0), "a light stayed on with the song stopped");
    }

    /// Calm keeps the light but not the travelling highlight; off keeps
    /// only the playhead, as a rod, nothing lighting it; Paper gets no
    /// halo and no highlight.
    #[test]
    fn calm_is_gentler_off_is_still_and_paper_stays_clean() {
        let _window = Window::open();
        let (_, full) = drawn_in_a_window(&mut song_roll(10, Level::Full), WIDE.0, WIDE.1);
        let (_, calm) = drawn_in_a_window(&mut song_roll(10, Level::Calm), WIDE.0, WIDE.1);
        let (_, off) = drawn_in_a_window(&mut song_roll(10, Level::Off), WIDE.0, WIDE.1);
        assert!(shimmers(&full) > 0, "full runs a highlight");
        assert_eq!(shimmers(&calm), 0, "calm runs none");
        assert!(beams(&calm) > 0, "calm still lights a sounding lane");
        assert_eq!((beams(&off), shimmers(&off)), (0, 0), "off lights nothing");
        assert!(rods(&off) > 0, "off still draws the playhead as a rod");
        crate::theme::set_theme(15);
        let (_, paper) = drawn_in_a_window(&mut song_roll(10, Level::Full), WIDE.0, WIDE.1);
        crate::theme::set_theme(0);
        let halos = slants(&paper).filter(|s| matches!(s, Shape::Slant { shade, round: false, .. } if shade[0].alpha == 0 && shade[1].alpha < 60)).count();
        assert_eq!((shimmers(&paper), halos), (0, 0), "a light theme is lit with no halo and no highlight");
    }

    /// How long a frame of the song's roll takes to draw in a window — the
    /// lanes, the beams and the rods worked out — against a terminal's:
    /// printed, run by hand with `--ignored --nocapture` (in a release
    /// build for the real numbers).
    #[test]
    #[ignore]
    fn time_a_playing_roll_frame() {
        let time = |window: bool, (w, h): (u16, u16)| {
            let _w = window.then(Window::open);
            let mut app = song_roll(10, Level::Full);
            let _ = draw(&mut app, w, h);
            let t = std::time::Instant::now();
            for _ in 0..40 {
                let _ = draw(&mut app, w, h);
                if window {
                    crate::pixels::take(&mut Overlays::new());
                }
            }
            t.elapsed().as_secs_f64() * 1000.0 / 40.0
        };
        for size in [(140, 42), WIDE] {
            println!("roll playing {}x{}: terminal {:.2} ms, window {:.2} ms", size.0, size.1, time(false, size), time(true, size));
        }
    }

    /// Consecutive frames of the roll playing, in a window, for the
    /// screenshots: 140×42, 60×16 and a wide 180×48 (where the live lanes
    /// stand beside the roll), in the default theme, two dark ones and
    /// Paper. `PHOS_PIXELS_DUMP` is the folder; run by hand with
    /// `--ignored`.
    #[test]
    #[ignore]
    fn dump_the_roll_motion_for_the_window() {
        let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
        let _window = Window::open();
        for (theme, tag) in [(0, ""), (2, "-gruvbox"), (10, "-synthwave"), (15, "-paper")] {
            crate::theme::set_theme(theme);
            for f in [2u64, 3, 4, 6, 8, 10, 12, 14, 16] {
                for (w, h) in [(140, 42), (60, 16), (180, 48)] {
                    let (cells, pictures) = drawn_in_a_window(&mut song_roll(f, Level::Full), w, h);
                    save(&dir, &format!("roll-{w}x{h}{tag}-f{f:02}"), &cells, &pictures);
                }
            }
        }
        crate::theme::set_theme(0);
    }
}
