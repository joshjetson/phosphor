//! The real app's screens the window's pictures are checked on
//! (`test_pixels`), and drawn for their screenshots: how each is made, how
//! it is drawn as the main loop draws it, and the dump of its cells and
//! pictures that `phosphor-gui` draws through the GPU.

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
    use crate::pixels::tests::Window;
    use crate::pixels::{self, Overlays};
    use crate::state::*;
    use crate::test_support::press;

    const BEAT: i64 = Transport::PPQ;

    pub(crate) fn app() -> App {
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

    pub(crate) fn midi_clip(start: i64, beats: i64) -> Clip {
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
            pattern: None,
        }
    }

    /// A folder of its own for each sampler scene: tests beside this one
    /// make theirs.
    fn loaded_break(tag: &str) -> App {
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::test_chop::tests::loaded(&crate::test_chop::tests::scratch(&format!("pixels-{tag}-{n}")))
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

    /// The piano roll on a clip of notes at every velocity, its velocity
    /// lane open, a few columns highlighted, playing part way between two
    /// columns.
    pub(crate) fn roll() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.place_clip(0, midi_clip(0, 8));
        app.nav.open_clip_view(0, 0);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        let pr = &mut app.nav.clip_view.piano_roll;
        pr.automation_open = true;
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
        let mut app = loaded_break("chop");
        press(&mut app, KeyCode::Char('c'));
        assert!(app.nav.chop_here().is_some(), "the chop screen did not open");
        app
    }

    /// The sampler's pads with the break on a pad: the small picture under
    /// its knobs.
    pub(crate) fn pads() -> App {
        loaded_break("pads")
    }

    /// The Space menu over the roll.
    pub(crate) fn menu() -> App {
        let mut app = roll();
        press(&mut app, KeyCode::Char(' '));
        assert!(app.nav.space_menu.open, "the menu did not open");
        app
    }

    /// The tour's card over the roll.
    pub(crate) fn tour() -> App {
        let mut app = roll();
        app.nav.tour.start(false);
        app
    }

    /// The Space menu over the lanes' waveforms.
    pub(crate) fn menu_over_waves() -> App {
        let mut app = timeline();
        press(&mut app, KeyCode::Char(' '));
        assert!(app.nav.space_menu.open, "the menu did not open");
        app
    }

    /// The effects browser over the roll.
    pub(crate) fn browser() -> App {
        let mut app = roll();
        app.nav.open_rack_here();
        if !app.nav.fx_menu.open {
            press(&mut app, KeyCode::Char('a'));
        }
        assert!(app.nav.fx_menu.open, "the browser did not open");
        app
    }

    /// A screen's name and how it is made.
    pub(crate) type Scene = (&'static str, fn() -> App);

    pub(crate) const SCENES: [Scene; 10] = [
        ("timeline", timeline),
        ("roll", roll),
        ("mixer", mixer),
        ("face", face),
        ("chop", chop),
        ("pads", pads),
        ("menu", menu),
        ("tour", tour),
        ("browser", browser),
        ("menu-waves", menu_over_waves),
    ];

    /// The screens drawn over pictures, for the themes' pictures.
    pub(crate) const OVER: [Scene; 4] = [("menu", menu), ("tour", tour), ("browser", browser), ("menu-waves", menu_over_waves)];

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

    /// The lanes with a box being drawn across them, as the main loop draws
    /// a frame: the screen, then the mouse's marks over it.
    pub(crate) fn banded(app: &mut App) -> (Buffer, Overlays) {
        use crossterm::event::{Event, MouseButton, MouseEvent, MouseEventKind};
        let _ = draw_with_mouse(app);
        let at = |kind, column, row| Event::Mouse(MouseEvent { kind, column, row, modifiers: crossterm::event::KeyModifiers::NONE });
        app.handle_event(at(MouseEventKind::Down(MouseButton::Left), 110, 5));
        app.handle_event(at(MouseEventKind::Drag(MouseButton::Left), 50, 9));
        let cells = draw_with_mouse(app);
        let mut shown = Overlays::new();
        pixels::take(&mut shown);
        (cells, shown)
    }

    fn draw_with_mouse(app: &mut App) -> Buffer {
        app.follow_layout(140, 42);
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(140, 42)).unwrap();
        let snapshot = app.engine.transport.snapshot();
        terminal
            .draw(|frame| {
                crate::ui::draw(frame, &snapshot, &app.nav, None, &mut app.mouse.hits);
                app.mouse.paint_ghost(frame.buffer_mut());
            })
            .unwrap();
        terminal.backend().buffer().clone()
    }

    pub(crate) fn save(dir: &str, name: &str, cells: &Buffer, pictures: &Overlays) {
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
        let (w, h) = (cells.area.width, cells.area.height);
        let dump = serde_json::json!({ "cols": w, "rows": h, "cells": rows, "overlays": pictures });
        std::fs::write(format!("{dir}/{name}.json"), dump.to_string()).unwrap();
    }

    /// Every screen, drawn in a window and saved as the window's dump
    /// format — cells and pictures — for `phosphor-gui`'s own
    /// `draw_a_terminal_dump` to draw through the GPU: each at 140×42 and
    /// 60×16, the mouse's box over the lanes, and what is drawn over the
    /// pictures in every theme. `PHOS_PIXELS_DUMP` is the folder; run by
    /// hand with `--ignored`.
    #[test]
    #[ignore]
    fn dump_every_screen_for_the_window() {
        let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
        let _window = Window::open();
        for (name, scene) in SCENES {
            for (w, h) in [(140, 42), (60, 16)] {
                let (cells, pictures) = drawn_in_a_window(&mut scene(), w, h);
                save(&dir, &format!("{name}-{w}x{h}"), &cells, &pictures);
            }
        }
        let (cells, pictures) = banded(&mut timeline());
        save(&dir, "band-140x42", &cells, &pictures);
        std::fs::create_dir_all(format!("{dir}/themes")).unwrap();
        for theme in 0..crate::theme::THEME_COUNT {
            crate::theme::set_theme(theme);
            for (name, scene) in OVER {
                let (cells, pictures) = drawn_in_a_window(&mut scene(), 140, 42);
                save(&dir, &format!("themes/{name}-theme{theme:02}"), &cells, &pictures);
            }
        }
        crate::theme::set_theme(0);
    }
}
