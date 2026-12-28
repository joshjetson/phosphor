//! Journeys with a generic controller: MIDI learn, end to end.
//!
//! The controller here is software, but its messages take the hardware's
//! road: parsed as the MIDI layer parses bytes, routed by the function the
//! MIDI callback calls ([`phosphor_app::midi_learn::route::route_from_port`]),
//! on a port numbered the way the callback's port is numbered, and handed to
//! the app through the tap. What the instrument would have heard is what
//! that routing let through.

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;

    use crossterm::event::KeyCode;

    use phosphor_app::midi_learn::route::route_from_port;
    use phosphor_app::midi_learn::{Button, Mix, Style, Target, NO_PORT};
    use phosphor_app::state::{ClipTab, ClipViewFocus, ConfirmKind, InstrumentType, Pane, TrackElement};
    use phosphor_app::surface::layout::ControlId as C;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;
    use phosphor_midi::{MidiMessage, MidiMessageType};

    use crate::app::App;
    use crate::deck_sim::DeckSim;
    use crate::test_support::{press, press_shift, screen};

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-learn-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// A controller plugged in on a port called `name`. The automation
    /// recording journeys play one too.
    pub(crate) struct Controller {
        port: u8,
    }

    impl Controller {
        pub(crate) fn plug(app: &App, name: &str) -> Self {
            Self { port: app.learn_route.port(name) }
        }

        /// Three bytes off the wire. Answers what the instrument heard.
        fn send(&self, app: &mut App, bytes: [u8; 3]) -> Option<MidiMessageType> {
            let message = MidiMessage::from_bytes(&bytes).unwrap();
            let routed = route_from_port(message, self.port, false, &app.deck_pads, &app.learn_route);
            app.handle_tap(routed.app);
            routed.engine.map(|m| m.message_type)
        }

        pub(crate) fn cc(&self, app: &mut App, number: u8, value: u8) -> Option<MidiMessageType> {
            self.send(app, [0xB0, number, value])
        }

        /// A pad on channel 10, hit and let go.
        fn hit(&self, app: &mut App, note: u8) -> (Option<MidiMessageType>, Option<MidiMessageType>) {
            (self.send(app, [0x99, note, 100]), self.send(app, [0x89, note, 0]))
        }
    }

    /// The first control on `instrument`'s panel that is a knob rather than
    /// a selector.
    fn first_knob(instrument: InstrumentType) -> usize {
        (0..phosphor_app::preset::param_names(instrument).len())
            .find(|&i| !phosphor_app::discrete::is_discrete(instrument, i))
            .unwrap()
    }

    /// A DX7 track with the `[inst]` tab open and the cursor on its first
    /// knob, set to half way.
    fn panel_app() -> (App, usize) {
        let mut app = app();
        app.create_instrument_track(InstrumentType::DX7);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        let param = first_knob(InstrumentType::DX7);
        app.nav.clip_view.synth_param_cursor = param;
        app.nav.current_track_mut().unwrap().synth_params[param] = 0.5;
        let _ = app.drain_mixer_commands();
        (app, param)
    }

    fn value(app: &App, param: usize) -> f32 {
        app.nav.current_track().unwrap().synth_params[param]
    }

    fn flash(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    /// `M` on the cursor's control, a knob turned, and the knob is that
    /// control: picked up rather than jumped to, sent to the instrument,
    /// shown on the panel, and undone in one step.
    #[test]
    fn a_knob_learned_onto_a_panel_control_moves_it() {
        let (mut app, param) = panel_app();
        let knobs = Controller::plug(&app, "Test Knobs");
        press_shift(&mut app, 'M');
        let target = Target::Instrument { instrument: InstrumentType::DX7, param };
        assert_eq!(app.nav.midi_learn.armed, Some(target));
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("-- LEARN --"), "{shown}");
        assert!(shown.contains("move a knob or press a pad on your controller"), "{shown}");

        knobs.cc(&mut app, 74, 10);
        assert_eq!(app.nav.midi_learn.armed, None, "the knob did not answer the learn");
        assert!(flash(&app).starts_with("CC 74 on Test Knobs \u{2192} DX7 "), "{}", flash(&app));
        assert_eq!(value(&app, param), 0.5, "the learning turn moved the control");

        // Below the value and moving up: nothing until it gets there.
        knobs.cc(&mut app, 74, 40);
        assert_eq!(value(&app, param), 0.5, "a knob far from the value made it jump");
        assert!(flash(&app).contains("turn up to pick it up"), "{}", flash(&app));
        knobs.cc(&mut app, 74, 70);
        knobs.cc(&mut app, 74, 90);
        let moved = value(&app, param);
        assert!((moved - 90.0 / 127.0).abs() < 1e-6, "the knob did not take over: {moved}");
        let sent = app.drain_mixer_commands();
        assert!(
            sent.iter().any(|c| matches!(c, MixerCommand::SetParameter { param_index, value, .. }
                if *param_index == param && (*value - moved).abs() < 1e-6)),
            "the instrument was never told"
        );
        let percent = format!("{:.0}%", moved * 100.0);
        assert!(screen(&app, 140, 40).contains(&percent), "the panel does not show {percent}");

        // The whole sweep is one undo step, back to where it started.
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(value(&app, param), 0.5, "undo did not put the sweep back");
        // ...and the knob has to catch the restored value again rather than
        // throw it back to where the knob is.
        knobs.cc(&mut app, 74, 91);
        assert_eq!(value(&app, param), 0.5, "after undo the knob jumped the value back");
    }

    /// A knob learned onto a Drum Rack's kit selector sweeps the kits the
    /// keys reach, in order, and never the retired jazz, funk and studio
    /// slots: one rung per kit the player can choose.
    #[test]
    fn a_learned_knob_sweeps_the_kits_past_the_retired_ones() {
        use phosphor_dsp::drum_rack::{discrete_label, knob_kits, KIT_LABELS, P_KIT};
        let mut app = app();
        app.create_instrument_track(InstrumentType::DrumRack);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = P_KIT;
        let knobs = Controller::plug(&app, "Test Knobs");
        press_shift(&mut app, 'M');
        knobs.cc(&mut app, 21, 0);
        let mut seen: Vec<&str> = Vec::new();
        for position in 0..=127u8 {
            knobs.cc(&mut app, 21, position);
            let kit = discrete_label(P_KIT, value(&app, P_KIT)).unwrap();
            if seen.last() != Some(&kit) {
                seen.push(kit);
            }
        }
        let reached: Vec<&str> = knob_kits().map(|k| KIT_LABELS[k]).collect();
        assert_eq!(seen, reached, "the sweep did not walk the reachable kits in order");
    }

    /// A learned knob is the app's alone; the mod wheel still reaches the
    /// instrument as it always did.
    #[test]
    fn a_learned_knob_no_longer_reaches_the_instrument_but_the_mod_wheel_does() {
        let (mut app, _) = panel_app();
        let knobs = Controller::plug(&app, "Test Knobs");
        assert!(knobs.cc(&mut app, 74, 20).is_some(), "an unlearned CC should reach the instrument");
        press_shift(&mut app, 'M');
        assert!(knobs.cc(&mut app, 1, 20).is_none(), "a waiting learn let a control through");
        assert_eq!(app.nav.midi_learn.armed, None);
        // The mod wheel was the one learned there; teach CC 74 instead.
        press_shift(&mut app, 'M');
        knobs.cc(&mut app, 74, 30);
        assert!(knobs.cc(&mut app, 74, 31).is_none(), "the learned knob also reached the instrument raw");
        assert_eq!(
            knobs.cc(&mut app, 1, 64),
            Some(MidiMessageType::ControlChange { channel: 0, controller: 1, value: 64 }),
            "the mod wheel stopped reaching the instrument"
        );
        assert_eq!(
            knobs.send(&mut app, [0x90, 60, 100]),
            Some(MidiMessageType::NoteOn { channel: 0, note: 60, velocity: 100 }),
            "a key stopped playing"
        );
    }

    /// A pad taught from the list to be play / pause plays and pauses, and
    /// never sounds a note.
    #[test]
    fn a_pad_learned_from_the_list_runs_the_transport() {
        let mut app = app();
        let pads = Controller::plug(&app, "Test Pads");
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('c'));
        assert!(app.nav.midi_learn.list_open, "spc+c did not open the map");
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("midi map") && shown.contains("play / pause"), "{shown}");
        assert_eq!(app.nav.midi_learn.row(), Some(Target::Button(Button::PlayPause)));
        press(&mut app, KeyCode::Enter);
        assert!(screen(&app, 140, 40).contains("move a knob or press a pad\u{2026}"));
        pads.hit(&mut app, 36);
        assert!(app.nav.midi_learn.list_open, "learning closed the list");
        assert!(screen(&app, 140, 40).contains("pad C2 ch 10 on Test Pads"));
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.midi_learn.list_open);

        let (down, up) = pads.hit(&mut app, 36);
        assert!(down.is_none() && up.is_none(), "the play pad also played a note");
        assert!(app.engine.transport.is_playing(), "the pad did not play");
        pads.hit(&mut app, 36);
        assert!(!app.engine.transport.is_playing(), "the pad did not pause");
        assert!(pads.hit(&mut app, 37).0.is_some(), "the pad beside it stopped playing notes");
    }

    /// The switches on the transport pane learn with `M` too, and a pad
    /// refuses to be a knob.
    #[test]
    fn the_metronome_switch_learns_and_a_pad_will_not_be_a_fader() {
        let mut app = app();
        let pads = Controller::plug(&app, "Test Pads");
        app.nav.focus_pane(Pane::Transport);
        app.nav.transport_ui.element = phosphor_app::state::TransportElement::Metronome;
        press_shift(&mut app, 'M');
        pads.hit(&mut app, 40);
        let click = app.engine.transport.is_metronome_on();
        pads.hit(&mut app, 40);
        assert_ne!(app.engine.transport.is_metronome_on(), click, "the pad did not toggle the click");

        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Volume;
        press_shift(&mut app, 'M');
        pads.hit(&mut app, 41);
        assert_eq!(app.nav.midi_learn.armed, Some(Target::Mix(Mix::Volume)), "a pad was bound to a fader");
        assert!(flash(&app).contains("is a pad"), "{}", flash(&app));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.midi_learn.armed, None, "esc did not cancel the learn");
    }

    /// A fader learned onto a track's volume picks up like the deck's.
    #[test]
    fn a_fader_on_the_track_volume_picks_up_then_follows() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let faders = Controller::plug(&app, "Test Faders");
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Volume;
        press_shift(&mut app, 'M');
        faders.cc(&mut app, 7, 0);
        let before = app.nav.current_track().unwrap().volume;
        faders.cc(&mut app, 7, 2);
        faders.cc(&mut app, 7, 30);
        assert_eq!(app.nav.current_track().unwrap().volume, before, "the fader jumped the level");
        for p in 31..=127 {
            faders.cc(&mut app, 7, p);
        }
        let db = app.nav.current_track().unwrap().volume_db().unwrap();
        assert_eq!(db.round() as i32, phosphor_app::surface::fader::TOP_DB, "the fader did not follow to the top");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.current_track().unwrap().volume, before, "the fader's move is not one undo");
    }

    /// A fader learned onto a track volume a lane is riding takes it over
    /// at once, where the fader is, from its first message after the
    /// learn — no pickup to wait for, no message late — and the lane is
    /// overridden, as Ableton's knobs take over automation.
    #[test]
    fn a_fader_on_an_automated_volume_takes_over_at_once() {
        use phosphor_app::envelope::{self, Param};
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let faders = Controller::plug(&app, "Test Faders");
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Volume;
        let t = app.nav.track_cursor;
        let volume = Param::Control(phosphor_app::lfo::Target::Volume);
        let at = envelope::show_param(&mut app.nav.tracks[t], volume).unwrap();
        app.nav.tracks[t].automation.get_mut(at).unwrap().write(0, 0.2);
        app.follow_automation();
        press_shift(&mut app, 'M');
        faders.cc(&mut app, 7, 0);
        let before = app.nav.current_track().unwrap().volume;
        faders.cc(&mut app, 7, 100);
        let after = app.nav.current_track().unwrap().volume;
        assert_ne!(after, before, "the first move waited to pick up");
        assert!(app.nav.tracks[t].automation.get(at).unwrap().overridden, "the lane was not taken over");
        let db = app.nav.current_track().unwrap().volume_db().unwrap().round() as i32;
        assert_eq!(Some(db), phosphor_app::surface::fader::position_db(100), "not where the fader is");
        app.follow_automation();
        assert_eq!(app.nav.current_track().unwrap().volume.to_bits(), after.to_bits(), "the frame moved it off the fader");
    }

    /// An endless encoder is spotted by its repeated bytes and steps.
    #[test]
    fn a_relative_encoder_is_recognised_and_steps_the_pan() {
        let dir = scratch("encoder");
        let mut app = app();
        app.midi_map_file = Some(dir.join("midi-map.json"));
        app.create_instrument_track(InstrumentType::Synth);
        let knobs = Controller::plug(&app, "Test Encoders");
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Pan;
        press_shift(&mut app, 'M');
        knobs.cc(&mut app, 20, 65);
        // The first is read as a position — the centre, where the pan is, so
        // it moves nothing — and the second gives the encoder away.
        for _ in 0..4 {
            knobs.cc(&mut app, 20, 65);
        }
        assert_eq!(app.nav.midi_learn.map.bindings()[0].style, Style::Offset);
        let pan = app.nav.current_track().unwrap().pan;
        assert!((pan - 0.15).abs() < 1e-4, "three clicks right after the tell should be 0.15, not {pan}");
        let saved = std::fs::read_to_string(dir.join("midi-map.json")).unwrap();
        assert!(saved.contains("\"offset\""), "the encoder's style was not kept: {saved}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The deck's port is never learned from — not its faders, not its pads
    /// playing notes — and its controls keep doing what they did.
    #[test]
    fn the_deck_is_never_learned_from() {
        let mut d = DeckSim::new(&scratch("deck"));
        d.app.create_instrument_track(InstrumentType::Synth);
        d.app.arm_learn(Target::Mix(Mix::Pan));
        d.slide(0, 0, 127);
        d.hit(3, 100);
        assert!(d.app.nav.midi_learn.map.is_empty(), "the deck was learned from");
        assert_eq!(d.app.nav.midi_learn.armed, Some(Target::Mix(Mix::Pan)));
        assert!(d.played.iter().any(|m| matches!(m, MidiMessageType::NoteOn { .. })), "the deck's pad stopped playing");
        d.press(C::Play);
        assert!(d.app.engine.transport.is_playing(), "the deck's PLAY stopped working");
        let route = &d.app.learn_route;
        assert!(!route.swallows(NO_PORT, MidiMessageType::ControlChange { channel: 15, controller: 1, value: 1 }));
    }

    /// `d` on a learned row asks first; `n` keeps it, `y` forgets it and the
    /// CC reaches the instrument again.
    #[test]
    fn forgetting_a_mapping_asks_first() {
        let dir = scratch("forget");
        let mut app = app();
        app.midi_map_file = Some(dir.join("midi-map.json"));
        app.create_instrument_track(InstrumentType::Synth);
        let knobs = Controller::plug(&app, "Test Knobs");
        app.arm_learn(Target::Mix(Mix::Volume));
        knobs.cc(&mut app, 7, 100);
        app.open_midi_map();
        let row = app.nav.midi_learn.rows().iter().position(|t| *t == Target::Mix(Mix::Volume)).unwrap();
        for _ in 0..row {
            press(&mut app, KeyCode::Char('j'));
        }
        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.confirm_modal.open);
        assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::ForgetMidiMapping);
        assert!(app.nav.confirm_modal.message.starts_with("Forget this mapping?"), "{}", app.nav.confirm_modal.message);
        press(&mut app, KeyCode::Char('n'));
        assert!(!app.nav.midi_learn.map.is_empty(), "no forgot it anyway");
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.midi_learn.map.is_empty(), "yes did not forget it");
        assert!(knobs.cc(&mut app, 7, 90).is_some(), "a forgotten knob is still held back");
        let saved = std::fs::read_to_string(dir.join("midi-map.json")).unwrap();
        assert!(!saved.contains("mix/volume"), "the forgetting was not saved");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Learned on one run, working on the next — the port plugged in again
    /// after the map was read.
    #[test]
    fn mappings_survive_a_restart() {
        let dir = scratch("restart");
        let path = dir.join("midi-map.json");
        let (mut first, param) = panel_app();
        first.midi_map_file = Some(path.clone());
        let knobs = Controller::plug(&first, "Test Knobs");
        press_shift(&mut first, 'M');
        knobs.cc(&mut first, 74, 64);
        drop(first);

        let (mut second, _) = panel_app();
        second.midi_map_file = Some(path.clone());
        second.load_midi_map();
        assert_eq!(second.nav.midi_learn.map.bindings().len(), 1);
        let knobs = Controller::plug(&second, "Test Knobs");
        assert!(knobs.cc(&mut second, 74, 64).is_none(), "the reloaded knob reached the instrument raw");
        knobs.cc(&mut second, 74, 100);
        assert!((value(&second, param) - 100.0 / 127.0).abs() < 1e-6, "the reloaded knob does nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A map that will not parse is said, ignored, and kept aside when the
    /// next learn saves — never a crash, never the player's file overwritten.
    #[test]
    fn a_broken_map_file_is_reported_and_kept() {
        let dir = scratch("broken");
        let path = dir.join("midi-map.json");
        std::fs::write(&path, "{ not json").unwrap();
        let mut app = app();
        app.midi_map_file = Some(path.clone());
        app.load_midi_map();
        assert!(flash(&app).contains("would not read"), "{}", flash(&app));
        assert!(app.nav.midi_learn.map.is_empty());
        let knobs = Controller::plug(&app, "Test Knobs");
        app.arm_learn(Target::Button(Button::Stop));
        knobs.cc(&mut app, 50, 127);
        // Kept under a stamped name, so a second broken file never lands
        // on the first.
        let kept: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("midi-map.json.unreadable-"))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), "{ not json");
        assert!(phosphor_app::midi_learn::MidiMap::load(&path).is_ok(), "the new map is not readable");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `M` on an effect plugin's control teaches it by the plugin's own id
    /// for it; the knob then turns it, picked up like any other, and the
    /// bottom bar reads it in the plugin's own words.
    #[test]
    fn a_knob_learned_onto_an_effect_plugins_control_turns_it() {
        use crate::test_plugins::tests::fixture_plugin_as;
        use phosphor_app::state::FxType;
        let gain = fixture_plugin_as(phosphor_app::plugins::Format::Clap, phosphor_test_plugin::GAIN_ID, false);
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let outcome = app.nav.add_fx(FxType::Plugin(gain));
        app.apply_fx_add(outcome);
        // Kept, as the engine would keep them: the plugin lives while they do.
        let _engine = app.drain_mixer_commands();
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::Fx;
        app.nav.clip_view.fx.slot = Some(0);
        app.nav.clip_view.fx.band = 0;

        press_shift(&mut app, 'M');
        let target = Target::Plugin { plugin: gain, param: 0 };
        assert_eq!(app.nav.midi_learn.armed, Some(target), "learned by the plugin's own id");
        let knobs = Controller::plug(&app, "Test Knobs");
        knobs.cc(&mut app, 21, 10);
        assert_eq!(app.nav.midi_learn.armed, None);

        // 0 dB of -24..12 is knob position 85: a sweep up through it, then
        // to the top, catches it and takes it to +12 dB.
        for value in [80, 90, 127] {
            knobs.cc(&mut app, 21, value);
        }
        let now = app.nav.current_track().unwrap().fx_chain[0].params[0];
        assert!((now - 12.0).abs() < 1e-4, "the knob did not turn the gain: {now}");
        assert_eq!(flash(&app), "gain: 12.0 dB", "read in the plugin's own words");

        // On a track without the plugin the knob reaches nothing.
        app.create_instrument_track(InstrumentType::Synth);
        knobs.cc(&mut app, 21, 0);
        assert!((app.nav.tracks.iter().find_map(|t| t.fx_chain.first()).unwrap().params[0] - 12.0).abs() < 1e-4);
    }
}
