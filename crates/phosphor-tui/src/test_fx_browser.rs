//! The effects browser, driven the way a player drives it: `a` in a rack,
//! the keys, Enter — and drawn at the sizes a terminal comes in.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crossterm::event::KeyCode;
    use phosphor_app::state::fx_browser::catalog::{entry_at, section_of, ENTRY_COUNT};
    use phosphor_app::state::fx_browser::{Entry, FxColumn, Process, Section};
    use phosphor_core::EngineConfig;
    use phosphor_plugin::sample::SamplePcm;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{pick_fx, press, screen, type_line};

    const RATE: u32 = 48_000;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false)
    }

    /// One synth track, its rack open with the browser over it.
    fn synth() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_cursor = 0;
        open(&mut app);
        app
    }

    /// The rack under the cursor, and `a` in it.
    fn open(app: &mut App) {
        app.nav.open_rack_here();
        if !app.nav.fx_menu.open {
            press(app, KeyCode::Char('a'));
        }
        assert!(app.nav.fx_menu.open, "the browser did not open");
    }

    /// Walk to `entry` by the keys alone, and check it got there.
    fn walk_to(app: &mut App, entry: Entry) {
        pick_fx(app, entry);
        assert_eq!(app.nav.fx_menu.section, section_of(entry));
        if entry != Entry::Plugins {
            assert_eq!(app.nav.fx_menu.entry(), entry);
        }
    }

    /// Every effect and every MIDI effect is reached by the keys, and Enter
    /// puts it on the track as one undo step.
    #[test]
    fn every_effect_is_reached_by_the_keys_and_added() {
        for i in 0..ENTRY_COUNT {
            let entry = entry_at(i).unwrap();
            if matches!(entry, Entry::Plugins | Entry::Process(_)) {
                continue;
            }
            let mut app = synth();
            walk_to(&mut app, entry);
            let steps = app.nav.undo_stack.done().len();
            press(&mut app, KeyCode::Enter);
            assert!(!app.nav.fx_menu.open, "{entry:?}: the browser stayed open");
            let track = &app.nav.tracks[0];
            match entry {
                Entry::Fx(fx) => assert!(track.fx_chain.iter().any(|s| s.fx_type == fx), "{fx:?} was not added"),
                Entry::Midi(m) => assert!(track.midi_fx.iter().any(|s| s.fx_type == m), "{m:?} was not added"),
                _ => unreachable!(),
            }
            assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "{entry:?}: not one undo step");
            assert_eq!(app.nav.fx_menu.recent(1), Some(entry), "{entry:?} is not the first recent");
        }
    }

    /// On the master the MIDI effects stay listed, dimmed, their reason in
    /// place of their words, and Enter on one says it and adds nothing.
    #[test]
    fn a_refused_row_is_listed_with_its_reason_and_adds_nothing() {
        let mut app = app();
        app.nav.track_cursor = app.nav.tracks.iter().position(|t| t.is_master()).unwrap();
        open(&mut app);
        walk_to(&mut app, Entry::Midi(MidiFxType::Arp));
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("midi effects need an instrument track"), "the reason is not on the row:\n{shown}");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.fx_menu.open, "a refused row closed the browser");
        assert!(app.live_status().unwrap_or_default().contains("instrument track"));
        let master = app.nav.tracks.iter().find(|t| t.is_master()).unwrap();
        assert!(master.midi_fx.is_empty());
    }

    /// `/` and a few letters find an effect in any section; Enter adds it.
    /// Then `1` adds the last one again from a fresh opening.
    #[test]
    fn the_search_finds_and_a_recent_adds_again() {
        let mut app = synth();
        press(&mut app, KeyCode::Char('/'));
        type_line(&mut app, "verb");
        assert_eq!(app.nav.fx_menu.entry(), Entry::Fx(FxType::Reverb));
        assert_eq!(app.nav.fx_menu.section, Section::Space);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.tracks[0].fx_chain.iter().any(|s| s.fx_type == FxType::Reverb));
        open(&mut app);
        assert!(app.nav.fx_menu.filter.is_none(), "the search came back");
        press(&mut app, KeyCode::Char('1'));
        let reverbs = app.nav.tracks[0].fx_chain.iter().filter(|s| s.fx_type == FxType::Reverb).count();
        assert_eq!(reverbs, 2, "1 did not add the recent");
    }

    /// Esc out of a search puts the browser back; a second Esc closes it,
    /// and the next opening stands where it was left.
    #[test]
    fn esc_backs_out_a_step_at_a_time_and_it_reopens_where_left() {
        let mut app = synth();
        walk_to(&mut app, Entry::Fx(FxType::Tape));
        press(&mut app, KeyCode::Char('/'));
        type_line(&mut app, "arp");
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.fx_menu.open && app.nav.fx_menu.filter.is_none());
        assert_eq!(app.nav.fx_menu.entry(), Entry::Fx(FxType::Tape));
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.fx_menu.open);
        open(&mut app);
        assert_eq!(app.nav.fx_menu.entry(), Entry::Fx(FxType::Tape), "it did not reopen where it was left");
    }

    /// `*` stars a row; the Favourites section lists it.
    #[test]
    fn a_star_puts_it_in_the_favourites() {
        let mut app = synth();
        walk_to(&mut app, Entry::Fx(FxType::Delay));
        press(&mut app, KeyCode::Char('*'));
        walk_to(&mut app, Entry::Fx(FxType::Delay));
        press(&mut app, KeyCode::Char('h'));
        for _ in 0..Section::ALL.len() {
            press(&mut app, KeyCode::Char('k'));
        }
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.fx_menu.section, Section::Favourites);
        assert_eq!(app.nav.fx_menu.items(), vec![Entry::Fx(FxType::Delay)]);
    }

    /// The Plugins section opens the plugins' own list, and Esc comes back
    /// to the sections.
    #[test]
    fn the_plugins_section_opens_their_list_and_esc_comes_back() {
        let mut app = synth();
        walk_to(&mut app, Entry::Plugins);
        assert!(app.nav.plugin_browser().is_some(), "l on Plugins did not open their list");
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.fx_menu.open && app.nav.plugin_browser().is_none());
        assert_eq!(app.nav.fx_menu.column, FxColumn::Sections);
    }

    /// The browser at every size a terminal comes in: its tag, its
    /// sections, the row under the cursor and what Enter does — and nothing
    /// past an edge.
    #[test]
    fn it_draws_at_every_size() {
        let app = synth();
        for (w, h) in [(140, 40), (100, 26), (99, 25), (60, 16), (30, 8), (20, 6), (10, 3)] {
            let shown = screen(&app, w, h);
            if w >= 60 {
                assert!(shown.contains(" FX "), "{w}x{h}: no tag\n{shown}");
                assert!(shown.contains("eq"), "{w}x{h}: the cursor's row is not on screen\n{shown}");
                assert!(shown.contains("enter"), "{w}x{h}: what Enter does is not said\n{shown}");
            }
        }
        let wide = screen(&app, 140, 40);
        for section in Section::ALL {
            assert!(wide.contains(section.label()), "{} is not listed:\n{wide}", section.label());
        }
        assert!(wide.contains("adds eq"), "the sentence row does not say what Enter adds:\n{wide}");
        let small = screen(&app, 60, 16);
        assert!(small.contains("EQ/filter"), "the short section names are not used at 60x16:\n{small}");
    }

    /// Auto chop from the browser, on an audio clip under the cursor: the
    /// chop screen, on a new sampler under the track — as `C` gives it.
    #[test]
    fn auto_chop_from_the_browser_opens_the_chop_on_a_new_sampler() {
        let mut app = app();
        app.create_audio_track();
        let index = app.nav.tracks.iter().position(|t| t.is_audio()).unwrap();
        app.nav.tracks[index].name = "vox".into();
        let data: Vec<f32> = (0..RATE as usize * 2).map(|i| if i % 12_000 < 600 { 0.8 } else { 0.0 }).collect();
        let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: RATE as f32 });
        let take = AudioTake { path: "audio-1.wav".into(), pcm: Some(pcm), skip: 0 };
        app.nav.tracks[index].clips = vec![Clip::of_audio(0, 3840, AudioClip::of_take(take))];
        app.nav.track_cursor = index;
        open(&mut app);
        walk_to(&mut app, Entry::Process(Process::AutoChop));
        assert!(screen(&app, 140, 40).contains("chops vox's clip at bar 1"), "{}", screen(&app, 140, 40));
        let tracks = app.nav.tracks.len();
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks.len(), tracks + 1, "no sampler was made");
        assert!(app.nav.chop_here().is_some(), "the chop screen did not open");
        assert_eq!(app.nav.fx_menu.recent(1), Some(Entry::Process(Process::AutoChop)));
    }

    /// On a synth with no clip, auto chop is listed and says what it needs.
    #[test]
    fn auto_chop_without_a_clip_says_what_it_needs() {
        let mut app = synth();
        walk_to(&mut app, Entry::Process(Process::AutoChop));
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.fx_menu.open);
        assert!(app.live_status().unwrap_or_default().contains("clip"), "{:?}", app.live_status());
    }
}
