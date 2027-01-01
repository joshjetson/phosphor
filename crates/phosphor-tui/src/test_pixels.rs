//! A window's full-resolution pictures (`pixels`), from the real app's
//! screens: the timeline's audio and note clips, the piano roll while it
//! plays, the mixer's meters, a synth's knobs and the chop screen's
//! waveform each say what they picture — and in a terminal nothing is
//! said, nothing worked out, and the cells a window gets are the very
//! cells the terminal gets.

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use crossterm::event::KeyCode;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_plugin::sample::SamplePcm;
    use ratatui::buffer::Buffer;
    use ratatui::style::Color;

    use crate::app::App;
    use crate::pixels::tests::{sink_untouched, Window};
    use crate::pixels::{self, Overlays, Shape};
    use crate::state::*;
    use crate::test_support::press;

    const BEAT: i64 = Transport::PPQ;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 48_000 }, false, false)
    }

    /// A take of drum hits: a thump every beat, louder on the one, at 120.
    fn drums() -> Arc<SamplePcm> {
        let rate = 48_000.0f32;
        let data = (0..(rate as usize * 8))
            .map(|i| {
                let t = i as f32 / rate;
                let beat = (t * 2.0).floor();
                let since = t - beat / 2.0;
                let gain = if beat as i32 % 4 == 0 { 0.9 } else { 0.5 };
                gain * (std::f32::consts::TAU * 70.0 * since).sin() * (-since / 0.09).exp()
            })
            .collect();
        Arc::new(SamplePcm { data, channels: 1, sample_rate: rate })
    }

    /// Wait for the take's pyramid, made on a worker of its own.
    fn settle_peaks(pcm: &Arc<SamplePcm>) {
        for _ in 0..400 {
            if phosphor_app::audio_track::peaks::of(pcm).is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the take's peaks were never made");
    }

    fn notes(clip_beats: i64) -> Vec<NoteSnapshot> {
        let line = [60u8, 63, 67, 70, 72, 67, 65, 63];
        (0..clip_beats * 2)
            .map(|i| {
                let velocity = 40 + ((i * 37) % 88) as u8;
                NoteSnapshot::new(line[i as usize % line.len()], velocity, i * BEAT / 2, BEAT / 2 - 20)
            })
            .collect()
    }

    fn midi_clip(start: i64, beats: i64) -> Clip {
        let notes = notes(beats);
        Clip {
            number: 1,
            width: beats as u16,
            has_content: true,
            start_tick: start,
            length_ticks: beats * BEAT,
            notes,
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
        }
    }

    /// The timeline: a synth track with a clip of notes, an audio track
    /// with a drum take, the playhead part way through a bar.
    pub(crate) fn timeline() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.place_clip(0, midi_clip(0, 16));
        app.create_audio_track();
        let track = app.nav.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
        let take = drums();
        let audio = AudioClip::of_take(AudioTake { path: PathBuf::from("drums.wav"), pcm: Some(Arc::clone(&take)), skip: 0 });
        app.place_clip(track, Clip::of_audio(0, 16 * BEAT, audio));
        // What the lane draws is what plays.
        let heard = app.nav.tracks[track].clips[0].audio.as_ref().and_then(|a| a.engine()).map(|h| Arc::clone(&h.pcm));
        settle_peaks(&heard.expect("the clip plays nothing"));
        let _ = app.drain_mixer_commands();
        app.engine.transport.play();
        app.engine.transport.set_position(5 * BEAT + BEAT / 3);
        app
    }

    /// The piano roll on a clip of notes at every velocity, a few columns
    /// highlighted, playing part way between two columns.
    pub(crate) fn roll() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.place_clip(0, midi_clip(0, 8));
        app.nav.open_clip_view(0, 0);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        let pr = &mut app.nav.clip_view.piano_roll;
        pr.column = 4;
        pr.start_highlight();
        for _ in 0..3 {
            pr.highlight_right();
        }
        app.engine.transport.play();
        app.engine.transport.set_position(2 * BEAT + BEAT / 5);
        app
    }

    /// The mixer with two loud strips, as it is during playback.
    pub(crate) fn mixer() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_cursor = 0;
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('4'));
        let release = phosphor_core::engine::vu_release(256, 48_000.0);
        for (i, (l, r)) in [(0.5f32, 0.35f32), (0.2, 0.25)].into_iter().enumerate() {
            app.nav.tracks[i].handle.clone().unwrap().vu.publish(l, r, release);
        }
        app.nav.meters.update(&app.nav.tracks, true, 0);
        app.engine.transport.play();
        app
    }

    /// A Juno's face on its filter page: its knobs.
    pub(crate) fn face() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Juno60);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = 0;
        for _ in 0..3 {
            press(&mut app, KeyCode::Char(']'));
        }
        let _ = app.drain_mixer_commands();
        app
    }

    /// The chop screen on a break.
    pub(crate) fn chop() -> App {
        // A folder of its own each time: tests beside this one make theirs.
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = crate::test_chop::tests::scratch(&format!("pixels-{n}"));
        let mut app = crate::test_chop::tests::loaded(&dir);
        press(&mut app, KeyCode::Char('c'));
        assert!(app.nav.chop_here().is_some(), "the chop screen did not open");
        app
    }

    /// A screen's name and how it is made.
    type Scene = (&'static str, fn() -> App);

    pub(crate) const SCENES: [Scene; 5] =
        [("timeline", timeline), ("roll", roll), ("mixer", mixer), ("face", face), ("chop", chop)];

    /// The app drawn at `w` by `h`, as the main loop draws it.
    pub(crate) fn draw(app: &mut App, w: u16, h: u16) -> Buffer {
        app.follow_layout(w, h);
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        let snapshot = app.engine.transport.snapshot();
        let status = app.live_status();
        terminal.draw(|frame| crate::ui::render(frame, &snapshot, &app.nav, status)).unwrap();
        terminal.backend().buffer().clone()
    }

    /// The app drawn in a window: its cells and its pictures.
    pub(crate) fn drawn_in_a_window(app: &mut App, w: u16, h: u16) -> (Buffer, Overlays) {
        let cells = draw(app, w, h);
        let mut shown = Overlays::new();
        pixels::take(&mut shown);
        (cells, shown)
    }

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
        let ringed = count(&o, |s| matches!(s, Shape::Box { hollow, inset, .. } if *hollow > 0.0 && *inset == 0.0));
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

    /// Every screen, drawn in a window and saved as the window's dump
    /// format — cells and pictures — for `phosphor-gui`'s own
    /// `draw_a_terminal_dump` to draw through the GPU. `PHOS_PIXELS_DUMP`
    /// is the folder; run by hand with `--ignored`.
    #[test]
    #[ignore]
    fn dump_every_screen_for_the_window() {
        let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
        let _window = Window::open();
        for (name, scene) in SCENES {
            for (w, h) in [(140, 42), (60, 16)] {
                let (cells, pictures) = drawn_in_a_window(&mut scene(), w, h);
                let colour = |c: Color| match c {
                    Color::Rgb(r, g, b) => format!("{r:02x}{g:02x}{b:02x}"),
                    Color::Reset => "default".into(),
                    other => other.to_string(),
                };
                let rows: Vec<serde_json::Value> = cells
                    .content
                    .iter()
                    .map(|c| {
                        let m = c.modifier;
                        use ratatui::style::Modifier as M;
                        serde_json::json!([
                            c.symbol(), colour(c.fg), colour(c.bg), m.contains(M::BOLD), m.contains(M::ITALIC),
                            m.contains(M::UNDERLINED), m.contains(M::REVERSED), m.bits()
                        ])
                    })
                    .collect();
                let dump = serde_json::json!({ "cols": w, "rows": h, "cells": rows, "overlays": pictures });
                std::fs::write(format!("{dir}/{name}-{w}x{h}.json"), dump.to_string()).unwrap();
            }
        }
    }
}
