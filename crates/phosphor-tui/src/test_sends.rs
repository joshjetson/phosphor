//! Sends, returns and the master, driven the way a player drives them:
//! the keys on the track row and in the strips' racks, the files they save
//! to, and what the mixer is told.

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl, screen};
    use crossterm::event::KeyCode;
    use phosphor_core::fx::ReturnSlot;
    use phosphor_core::EngineConfig;

    pub(crate) fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// A directory of this test's own.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-sends-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("song.phos")
    }

    fn row(app: &App, pick: impl Fn(&TrackState) -> bool) -> usize {
        app.nav.tracks.iter().position(pick).expect("no such row")
    }

    /// The cursor on `cell` of row `index`, the row selected.
    fn on_cell(app: &mut App, index: usize, cell: TrackElement) {
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_cursor = index;
        app.nav.track_selected = true;
        app.nav.track_element = cell;
    }

    /// A send turned on the track row reads in percent, from off: `l` is
    /// 1%, `L` 10%, typing sets it exactly, and the hint bar says which
    /// return it feeds.
    #[test]
    fn a_send_turns_in_percent_and_takes_a_typed_amount() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        on_cell(&mut app, track, TrackElement::SendA);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('L'));
        let a = ReturnSlot::at(0);
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 10.0);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 11.0);
        let said = app.live_status().unwrap_or_default();
        assert!(said.starts_with("send A \u{2192} rvb: 11%"), "the step does not name the return: {said}");
        // Typed while held: "3", "5", Enter.
        press(&mut app, KeyCode::Char('3'));
        press(&mut app, KeyCode::Char('5'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 35.0);
        assert!(screen(&app, 60, 16).contains(" 35"), "the 60-column row lost the send");
        // One undo takes the whole ride back.
        app.nav.escape();
        press(&mut app, KeyCode::Char('u'));
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks[track].send(a), 0.0, "undo did not close the send");
    }

    /// Enter on a typed amount is the last word on it: the cell lets go,
    /// so the next `l` walks to the next cell rather than turning the send
    /// the player just set — 30 typed, `l` pressed, used to read 31%.
    #[test]
    fn enter_on_a_typed_send_lets_the_cell_go() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        on_cell(&mut app, track, TrackElement::SendA);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.element_locked, "Enter did not hold the send");
        for key in ['3', '0'] {
            press(&mut app, KeyCode::Char(key));
        }
        press(&mut app, KeyCode::Enter);
        let a = ReturnSlot::at(0);
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 30.0);
        assert!(!app.nav.element_locked, "the send is still held after its amount was typed");
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 30.0, "l turned the typed send");
        // Esc while typing keeps the hold, and the send as it was.
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.nav.track_element, TrackElement::SendA);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('9'));
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.element_locked, "Esc from the typing let go of the cell too");
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 30.0);
    }

    /// Enter on a return's `fx` opens its rack with the reverb in it — the
    /// effect can be opened and turned — and its page says who feeds it.
    #[test]
    fn a_returns_reverb_can_be_opened_and_turned() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        app.nav.tracks[track].sends[0] = phosphor_app::sends::gain(50.0);
        let a = row(&app, |t| t.return_slot() == Some(ReturnSlot::at(0)));
        on_cell(&mut app, a, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.focused_pane, Pane::ClipView);
        assert!(!app.nav.fx_menu.open, "a full rack opened the add menu");
        press(&mut app, KeyCode::Enter); // open the reverb
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
        let before = app.nav.tracks[a].fx_chain[0].params.clone();
        press(&mut app, KeyCode::Char('l'));
        assert_ne!(app.nav.tracks[a].fx_chain[0].params, before, "the reverb did not turn");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Strip);
        press(&mut app, KeyCode::Tab);
        let text = screen(&app, 140, 40);
        assert!(text.contains("fed by 1") && text.contains("50%"), "the return's page does not say who feeds it:\n{text}");
    }

    /// The master's `fx` opens its empty rack with the effects browser on
    /// it, and the MIDI effects there are refused in words; an EQ chosen
    /// goes in and can be opened.
    #[test]
    fn an_eq_on_the_master_can_be_added_opened_and_turned() {
        use phosphor_app::state::fx_browser::Entry;
        let mut app = app();
        let master = row(&app, TrackState::is_master);
        on_cell(&mut app, master, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.fx_menu.open, "the empty master opened without its add menu");
        let arp = app.nav.fx_entry_refusal(Entry::Midi(crate::state::MidiFxType::Arp));
        assert!(arp.is_some(), "a midi effect is offered on the master");
        crate::test_support::pick_fx(&mut app, Entry::Fx(FxType::Eq));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[master].fx_chain.first().map(|f| f.fx_type), Some(FxType::Eq));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx, "the master's eq did not open");
        let before = app.nav.tracks[master].fx_chain[0].params.clone();
        press(&mut app, KeyCode::Char('l'));
        assert_ne!(app.nav.tracks[master].fx_chain[0].params, before, "the master's eq did not turn");
        // A track's menu still has them.
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.open_fx_menu();
        assert!(app.nav.fx_menu.item_count() > FxType::ALL.len() + 1);
    }

    /// **A return is never mistaken for the master.** A player filled a
    /// return believing it was the master and heard nothing, since no
    /// track sent to it. Each strip's tab line now says how sound reaches
    /// it, at 60×16 too; an effect added to a return nothing feeds says so
    /// as it lands; and the return's rack says so for as long as it lasts,
    /// gone the moment a send opens.
    #[test]
    fn a_return_nothing_feeds_says_so_and_never_reads_as_the_master() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        let b = row(&app, |t| t.return_slot() == Some(ReturnSlot::at(1)));
        on_cell(&mut app, b, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        for (w, h) in [(140, 40), (60, 16)] {
            let text = screen(&app, w, h);
            assert!(text.contains("return B"), "{w}x{h}: the return's tab line does not name it:\n{text}");
            assert!(text.contains("nothing sends to B"), "{w}x{h}: the rack does not say nothing reaches it:\n{text}");
        }
        assert!(screen(&app, 140, 40).contains("send bus"), "the return's tab line does not say how sound gets in");

        app.nav.open_fx_menu();
        let tape = FxType::ALL.iter().position(|&f| f == FxType::Tape).unwrap();
        app.nav.fx_menu.cursor = tape;
        app.fx_menu_choose();
        let said = app.live_status().unwrap_or_default().to_string();
        assert_eq!(said, "tape on return B \u{b7} no sends to it yet");
        assert!(screen(&app, 60, 16).contains(&said), "the 60-column status bar cut the warning short");

        // A send resting shut with a lane to open it feeds the return while
        // the song plays, so the warning would be false.
        let send_b = phosphor_app::envelope::Param::Control(phosphor_core::modulation::Target::Send(ReturnSlot::at(1)));
        let lane = phosphor_app::envelope::Lane::on(&app.nav.tracks[track], send_b);
        app.nav.tracks[track].automation.add(lane);
        assert!(app.nav.return_is_fed(ReturnSlot::at(1)), "a send with a lane counted as nothing reaching B");
        app.nav.tracks[track].automation = Default::default();

        // A send opened: the warning goes, and the add says its slot again.
        app.nav.tracks[track].sends[1] = phosphor_app::sends::gain(30.0);
        assert!(!screen(&app, 140, 40).contains("nothing sends to B"), "the warning outlived the send");
        app.nav.track_cursor = b;
        let outcome = app.nav.add_fx(FxType::Delay);
        app.apply_fx_add(outcome);
        assert!(app.live_status().unwrap_or_default().contains("added at slot"), "a fed return still warned");

        // The master says it is the whole mix, and never warns.
        let master = row(&app, TrackState::is_master);
        on_cell(&mut app, master, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        let text = screen(&app, 140, 40);
        assert!(text.contains("MASTER \u{b7} whole mix") && !text.contains("nothing sends"), "the master's tab line:\n{text}");
    }

    /// An effect added to a return goes in 100% wet, on the screen and in
    /// the effect the mixer is sent.
    #[test]
    fn an_effect_added_to_a_return_is_all_wet() {
        let mut app = app();
        let b = row(&app, |t| t.return_slot() == Some(ReturnSlot::at(1)));
        app.nav.track_cursor = b;
        let _ = app.drain_mixer_commands();
        let outcome = app.nav.add_fx(FxType::Reverb);
        let phosphor_app::state::FxAdd::Added { effect, slot, .. } = outcome else { panic!("no reverb") };
        let mix = phosphor_dsp::fx::reverb::PARAM_MIX;
        assert_eq!(effect.get_parameter(mix), 100.0, "the effect the mixer gets is not all wet");
        assert_eq!(app.nav.tracks[b].fx_chain[slot].params[mix], 100.0, "the panel says it is not all wet");
        // On a track it stays an insert's mix.
        app.create_instrument_track(InstrumentType::Synth);
        let phosphor_app::state::FxAdd::Added { effect, .. } = app.nav.add_fx(FxType::Reverb) else { panic!() };
        assert!(effect.get_parameter(mix) < 100.0);
    }

    /// Both returns emptied, saved and opened again stay empty: they used to
    /// come back with the reverb and the delay in them.
    #[test]
    fn emptied_returns_stay_empty_through_a_save() {
        let path = scratch("empty");
        let mut app = app();
        for index in 0..app.nav.tracks.len() {
            if app.nav.tracks[index].return_slot().is_some() {
                app.nav.tracks[index].fx_chain.clear();
            }
        }
        assert!(app.do_save(&path.display().to_string()));
        let mut reopened = self::app();
        reopened.do_load(&path.display().to_string());
        let returns: Vec<_> = reopened.nav.tracks.iter().filter(|t| t.return_slot().is_some()).collect();
        assert_eq!(returns.len(), 2);
        assert!(returns.iter().all(|t| t.fx_chain.is_empty()), "an emptied return came back full");
    }

    /// `a` on the master's row adds return C, under B, its rack open with
    /// the add menu; `Esc` leaves it empty and it is called `ret c`.
    #[test]
    fn a_adds_a_return_and_its_effect_menu_opens() {
        let mut app = app();
        let master = row(&app, TrackState::is_master);
        on_cell(&mut app, master, TrackElement::Label);
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('a'));
        let c = ReturnSlot::at(2);
        let at = app.nav.return_row(c).expect("no return was added");
        assert_eq!(at + 1, row(&app, TrackState::is_master), "the return is not right above the master");
        assert_eq!(app.nav.row_tag(at), "C");
        assert!(app.nav.fx_menu.open && app.nav.focused_pane == Pane::ClipView, "its effect menu did not open");
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, phosphor_core::mixer::MixerCommand::AddTrack { kind, .. } if *kind == phosphor_core::project::TrackKind::Return(ReturnSlot::at(2)))));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.strip_name(at), "ret c");
        // One undo takes it away again; redo puts it back.
        app.nav.focus_pane(Pane::Tracks);
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.return_row(c).is_none(), "undo left the return");
        press_ctrl(&mut app, 'r');
        assert!(app.nav.return_row(c).is_some(), "redo did not bring it back");
    }

    /// Eight is the most, and the ninth is refused in words.
    #[test]
    fn eight_returns_is_the_most() {
        let mut app = app();
        for _ in 0..6 {
            assert!(app.add_return().is_some());
        }
        assert_eq!(app.nav.returns().count(), 8);
        assert!(app.add_return().is_none());
        assert!(app.live_status().unwrap_or_default().starts_with("8 returns is the most"));
    }

    /// Deleting a return asks, says how many tracks send to it, takes the
    /// sends with it — and one `u` brings the return, its effect and every
    /// send back; `Ctrl+R` takes them again.
    #[test]
    fn a_deleted_return_comes_back_with_its_sends() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::DX7);
        let b = ReturnSlot::at(1);
        app.nav.tracks[0].sends[1] = phosphor_app::sends::gain(40.0);
        app.nav.tracks[1].sends[1] = phosphor_app::sends::gain(80.0);
        // An LFO on track 0's send into B, which goes with B.
        let lfo_on_b = phosphor_app::lfo::Lfo::new(phosphor_app::lfo::Target::Send(b), 7);
        app.nav.tracks[0].lfos.add(lfo_on_b);
        let at = app.nav.return_row(b).unwrap();
        // Everything a return is, set, to come back whole.
        {
            let ret = &mut app.nav.tracks[at];
            ret.pan = -0.3;
            ret.pre_fader = true;
            ret.name = "echo".into();
            ret.volume = 0.6;
            ret.muted = true;
        }
        on_cell(&mut app, at, TrackElement::Label);
        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.confirm_modal.open, "the delete did not ask");
        assert!(app.nav.confirm_modal.message.contains("2 tracks send to it"), "{}", app.nav.confirm_modal.message);
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.return_row(b).is_none());
        assert_eq!((app.nav.tracks[0].send(b), app.nav.tracks[1].send(b)), (0.0, 0.0), "the sends outlived their return");
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, phosphor_core::mixer::MixerCommand::RemoveReturn { slot } if *slot == b)));
        assert!(app.nav.tracks[0].lfos.is_empty(), "the LFO on a send to the deleted return stayed");
        // A knob learned onto the send finds no return, and says so.
        app.set_send(0, b, 0.5);
        assert_eq!(app.nav.tracks[0].send(b), 0.0, "a send opened into a deleted return");
        assert!(app.live_status().unwrap_or_default().starts_with("no return B"));
        app.nav.focus_pane(Pane::Tracks);
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('u'));
        let back = app.nav.return_row(b).expect("undo did not bring the return back");
        assert_eq!(back, at, "it came back in another place");
        let ret = &app.nav.tracks[back];
        assert_eq!(ret.fx_chain.first().map(|f| f.fx_type), Some(FxType::Delay), "its delay did not come back");
        assert_eq!((ret.pan, ret.pre_fader, ret.name.as_str(), ret.volume, ret.muted), (-0.3, true, "echo", 0.6, true));
        assert_eq!(app.nav.return_letter(b), Some('B'), "its letter moved");
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[1].send(b)).round(), 80.0, "its sends did not come back");
        assert_eq!(app.nav.tracks[0].lfos.iter().next().map(|(_, l)| l.target), Some(phosphor_app::lfo::Target::Send(b)), "its LFO did not come back");
        // The engine heard all of it: the strip, its routing, its delay and the sends.
        use phosphor_core::mixer::MixerCommand as C;
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, C::AddTrack { kind: phosphor_core::project::TrackKind::Return(s), handle } if *s == b && handle.config.is_muted())));
        assert!(sent.iter().any(|c| matches!(c, C::SetReturn { slot, pre_fader: true, .. } if *slot == b)));
        assert!(sent.iter().any(|c| matches!(c, C::InstallFx { target: phosphor_core::fx::FxTarget::Return(s), .. } if *s == b)));
        assert_eq!(sent.iter().filter(|c| matches!(c, C::SetSends { .. })).count(), 2, "the two sends were not told");
        press_ctrl(&mut app, 'r');
        assert!(app.nav.return_row(b).is_none(), "redo did not delete it again");
        assert!(app.nav.tracks[0].lfos.is_empty(), "redo left the LFO");
        // The master stays.
        let master = row(&app, TrackState::is_master);
        on_cell(&mut app, master, TrackElement::Label);
        press(&mut app, KeyCode::Char('d'));
        assert!(!app.nav.confirm_modal.open);
        assert!(app.live_status().unwrap_or_default().starts_with("the master stays"));
    }

    /// Deleting A re-letters B to A; its sends still go to it, by slot.
    #[test]
    fn deleting_a_letters_b_as_a_and_its_sends_follow() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.tracks[0].sends[1] = phosphor_app::sends::gain(50.0);
        let a = app.nav.return_row(ReturnSlot::at(0)).unwrap();
        on_cell(&mut app, a, TrackElement::Label);
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        let b = app.nav.return_row(ReturnSlot::at(1)).unwrap();
        assert_eq!(app.nav.row_tag(b), "A", "B did not become A");
        assert_eq!(app.nav.return_at_place(0), Some(ReturnSlot::at(1)));
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[0].send(ReturnSlot::at(1))).round(), 50.0);
    }

    /// `n` names a return; the name is kept by the file.
    #[test]
    fn a_return_is_renamed_and_the_name_is_saved() {
        let path = scratch("rename");
        let mut app = app();
        let a = app.nav.return_row(ReturnSlot::at(0)).unwrap();
        on_cell(&mut app, a, TrackElement::Label);
        press(&mut app, KeyCode::Char('n'));
        assert!(app.nav.input_modal.open, "n did not ask for a name");
        for _ in 0..8 {
            press(&mut app, KeyCode::Backspace);
        }
        crate::test_support::type_line(&mut app, "plate");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.strip_name(a), "plate");
        assert!(app.do_save(&path.display().to_string()));
        let mut reopened = self::app();
        reopened.do_load(&path.display().to_string());
        let back = reopened.nav.return_row(ReturnSlot::at(0)).unwrap();
        assert_eq!(reopened.nav.strip_name(back), "plate");
    }

    /// Four returns with a hole — A deleted, C and D added — save and open
    /// as they were: the same slots, the same effects, the same sends.
    #[test]
    fn returns_with_a_hole_round_trip() {
        let path = scratch("hole");
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.add_return();
        app.add_return();
        let a = app.nav.return_row(ReturnSlot::at(0)).unwrap();
        on_cell(&mut app, a, TrackElement::Label);
        app.delete_return_here();
        let d = ReturnSlot::at(3);
        app.nav.track_cursor = app.nav.return_row(d).unwrap();
        let _ = app.nav.add_fx(FxType::Tape);
        app.nav.tracks[0].sends[3] = phosphor_app::sends::gain(30.0);
        let slots = |app: &App| app.nav.returns().map(|(_, s)| s.index()).collect::<Vec<_>>();
        assert_eq!(slots(&app), [1, 2, 3]);
        assert!(app.do_save(&path.display().to_string()));
        let mut reopened = self::app();
        reopened.do_load(&path.display().to_string());
        assert_eq!(slots(&reopened), [1, 2, 3], "the returns did not open in their slots");
        let row = reopened.nav.return_row(d).unwrap();
        assert_eq!(reopened.nav.tracks[row].fx_chain.first().map(|f| f.fx_type), Some(FxType::Tape));
        assert_eq!(phosphor_app::sends::percent(reopened.nav.tracks[0].send(d)).round(), 30.0);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("\"send_a\""), "a new song wrote the old fields");
    }

    /// A song from before returns could be added — two sends per track and
    /// the `send_a`/`send_b` chains — opens with A and B in slots 0 and 1,
    /// their chains, levels and mutes, and every track's two sends.
    #[test]
    fn an_old_song_opens_with_its_two_returns() {
        let path = scratch("old");
        let json = r#"{
            "version": 2,
            "transport": { "tempo_bpm": 120.0, "loop_enabled": false, "loop_start_bar": 1, "loop_end_bar": 5, "metronome": false },
            "tracks": [ { "name": "lead", "instrument_type": "synth", "synth_params": [], "muted": false, "soloed": false,
                          "armed": false, "volume": 0.75, "color_index": 0, "clips": [], "send_a": 0.5, "send_b": 0.25 } ],
            "buses": { "send_a": [ { "kind": "tape" } ], "send_b": [], "return_a": 0.5, "mute_b": true }
        }"#;
        std::fs::write(&path, json).unwrap();
        let mut app = app();
        app.do_load(&path.display().to_string());
        let (a, b) = (app.nav.return_row(ReturnSlot::at(0)).unwrap(), app.nav.return_row(ReturnSlot::at(1)).unwrap());
        assert_eq!(app.nav.tracks[a].fx_chain.first().map(|f| f.fx_type), Some(FxType::Tape));
        assert!(app.nav.tracks[b].fx_chain.is_empty() && app.nav.tracks[b].muted);
        assert_eq!(app.nav.tracks[a].volume, 0.5);
        let track = &app.nav.tracks[0];
        assert_eq!((track.send(ReturnSlot::at(0)), track.send(ReturnSlot::at(1))), (0.5, 0.25), "the old sends were not read");
    }

    /// The sends block at the foot of a track's rack: a row a return, h/l
    /// and H/L turn the send, a digit types it, d closes it, and `+ new
    /// return` makes a return with the cursor on this track's send into it.
    #[test]
    fn the_sends_block_turns_types_and_adds_a_return() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        on_cell(&mut app, track, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.rack_slot_at(app.nav.clip_view.fx_cursor), Some(RackSlot::Send(ReturnSlot::at(0))));
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Char('l'));
        let a = ReturnSlot::at(0);
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 21.0);
        let text = screen(&app, 140, 40);
        assert!(text.contains("A rvb") && text.contains("21%"), "the sends block does not read:\n{text}");
        press(&mut app, KeyCode::Char('4'));
        press(&mut app, KeyCode::Char('0'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(a)).round(), 40.0);
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(app.nav.tracks[track].send(a), 0.0);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.rack_slot_at(app.nav.clip_view.fx_cursor), Some(RackSlot::NewReturn));
        press(&mut app, KeyCode::Enter);
        let c = ReturnSlot::at(2);
        assert!(app.nav.return_row(c).is_some(), "+ new return made nothing");
        assert_eq!(app.nav.rack_slot_at(app.nav.clip_view.fx_cursor), Some(RackSlot::Send(c)), "the cursor is not on the new send");
        press(&mut app, KeyCode::Char('l'));
        assert!(app.nav.tracks[track].send(c) > 0.0);
        // y copies the sends, p puts them on another track.
        press(&mut app, KeyCode::Char('y'));
        app.create_instrument_track(InstrumentType::DX7);
        let other = app.nav.track_cursor;
        on_cell(&mut app, other, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(app.nav.tracks[other].sends, app.nav.tracks[track].sends, "the sends did not paste");
    }

    /// The mouse on the sends: a click on a send's row in the rack picks
    /// it, the wheel turns it, a double click types it; the track row's
    /// send cell drags, and a double click there types too.
    #[test]
    fn the_mouse_picks_turns_and_types_a_send() {
        use crate::test_mouse::{click, double_click, frame, mouse, spot};
        use crate::ui::hit::{Control, Target};
        use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};
        let mut app = crate::test_mouse::app();
        let track = app.nav.track_cursor;
        let b = ReturnSlot::at(1);
        on_cell(&mut app, track, TrackElement::Fx);
        press(&mut app, KeyCode::Enter);
        frame(&mut app);
        click(&mut app, Target::Control(Control::Send(b)));
        assert_eq!(app.nav.rack_slot_at(app.nav.clip_view.fx_cursor), Some(RackSlot::Send(b)), "the click did not pick send B");
        let at = spot(&app, Target::Control(Control::Send(b)));
        for _ in 0..3 {
            mouse(&mut app, MouseEventKind::ScrollUp, at, KeyModifiers::NONE);
        }
        assert_eq!(phosphor_app::sends::percent(app.nav.tracks[track].send(b)).round(), 3.0, "the wheel did not turn the send");
        frame(&mut app);
        double_click(&mut app, Target::Control(Control::Send(b)));
        assert!(matches!(app.nav.input_modal.kind, InputModalKind::SendAmount { .. }) && app.nav.input_modal.open, "a double click did not type");
        press(&mut app, KeyCode::Esc);
        // The track row's cell: a drag up turns send A.
        app.nav.focus_pane(Pane::Tracks);
        frame(&mut app);
        let cell = spot(&app, Target::Track(track, TrackElement::SendA));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), cell, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (cell.0 + 4, cell.1), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (cell.0 + 4, cell.1), KeyModifiers::NONE);
        assert!(app.nav.tracks[track].send(ReturnSlot::at(0)) > 0.0, "a drag on the send cell did not turn it");
        frame(&mut app);
        // On the header a double click puts the send off, as it puts the
        // level and the pan back — the mixer's rule; a digit types it.
        double_click(&mut app, Target::Track(track, TrackElement::SendA));
        assert!(!app.nav.input_modal.open, "the header's double click asked for a number");
        assert_eq!(app.nav.tracks[track].send(ReturnSlot::at(0)), 0.0, "a double click did not put send A off");
    }

    /// The track row's routing line says itself: the pan as `<C>`, each
    /// send under its return's letter — a small bar when open, `A··` when
    /// off, the number with the cursor on it — and `+1` for a send past B,
    /// which Enter or a click opens onto the sends block.
    #[test]
    fn the_track_rows_sends_wear_their_letters_and_more_opens_the_block() {
        use crate::test_mouse::{click, frame};
        use crate::ui::hit::Target;
        let mut app = crate::test_mouse::app();
        let track = app.nav.track_cursor;
        app.nav.tracks[track].sends[0] = phosphor_app::sends::gain(12.0);
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = false;
        let shown = screen(&app, 60, 16);
        // 12% of a two-cell bar is two eighths of the first cell.
        assert!(shown.contains("<C> A\u{258E}\u{00b7}"), "no pan or lettered bar on the row:\n{shown}");
        assert!(shown.contains("B\u{00b7}\u{00b7}"), "an off send is not B··:\n{shown}");
        on_cell(&mut app, track, TrackElement::SendA);
        assert!(screen(&app, 60, 16).contains("A12"), "the cursor on the send does not read its number");
        // A third return, sent to: `+1`, past B.
        let c = app.create_return().unwrap();
        app.nav.track_cursor = track;
        app.nav.tracks[track].sends[c.index()] = phosphor_app::sends::gain(30.0);
        app.nav.escape();
        app.nav.focus_pane(Pane::Tracks);
        let shown = screen(&app, 140, 40);
        assert!(shown.contains("+1"), "no +1 for the send past B:\n{shown}");
        on_cell(&mut app, track, TrackElement::SendB);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_element, TrackElement::MoreSends, "the cursor does not stop on +1");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.rack_slot_at(app.nav.clip_view.fx_cursor), Some(RackSlot::Send(c)), "+1 did not open onto send C");
        // The mouse does the same.
        app.nav.focus_pane(Pane::Tracks);
        app.nav.clip_view.fx_cursor = 0;
        frame(&mut app);
        click(&mut app, Target::Track(track, TrackElement::MoreSends));
        assert_eq!(app.nav.rack_slot_at(app.nav.clip_view.fx_cursor), Some(RackSlot::Send(c)), "a click on +1 did not open the block");
        // A track sending nowhere past B has no such cell to stop on.
        app.nav.tracks[track].sends[c.index()] = 0.0;
        on_cell(&mut app, track, TrackElement::SendB);
        press(&mut app, KeyCode::Char('l'));
        assert_ne!(app.nav.track_element, TrackElement::MoreSends);
    }

    /// A return's routing line: its pan turns as a track's does, Enter on
    /// `pst` throws it to `pre`, each one undo step, both told to the
    /// engine and kept by the file.
    #[test]
    fn a_returns_pan_and_pre_post_turn_undo_and_save() {
        let path = scratch("prepost");
        let mut app = app();
        let b = ReturnSlot::at(1);
        let row = app.nav.return_row(b).unwrap();
        on_cell(&mut app, row, TrackElement::Label);
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.track_element, TrackElement::Pan, "the cursor did not reach the return's pan");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        assert!(app.nav.tracks[row].pan > 0.0, "the return's pan did not turn");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_element, TrackElement::PrePost);
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.tracks[row].pre_fader);
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c,
            phosphor_core::mixer::MixerCommand::SetReturn { slot, pre_fader: true, .. } if *slot == b)), "the engine was not told");
        assert!(screen(&app, 60, 16).contains("pre"), "the cell does not read pre");
        assert!(app.do_save(&path.display().to_string()));
        press(&mut app, KeyCode::Char('u'));
        assert!(!app.nav.tracks[row].pre_fader, "undo did not throw it back");
        let mut reopened = self::app();
        reopened.do_load(&path.display().to_string());
        let back = reopened.nav.return_row(b).unwrap();
        assert!(reopened.nav.tracks[back].pre_fader && reopened.nav.tracks[back].pan > 0.0, "the file lost the return's routing");
    }

    /// The rows wear the right letters: returns their own, the master M;
    /// a return has no solo and refuses one in words.
    #[test]
    fn returns_wear_their_letters_and_refuse_solo() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let a = row(&app, |t| t.return_slot() == Some(ReturnSlot::at(0)));
        // Tracks are numbered, returns lettered: track 1 and return A can
        // never be taken for each other.
        assert_eq!(app.nav.row_tag(0), "1");
        assert_eq!(app.nav.row_tag(a), "A", "return A is not lettered A");
        assert_eq!(app.nav.row_tag(a + 1), "B");
        assert_eq!(app.nav.row_tag(a + 2), "M");
        on_cell(&mut app, a, TrackElement::Mute);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_element, TrackElement::Pan, "the cursor stepped onto a solo a return has not got");
        press(&mut app, KeyCode::Char('s'));
        assert!(!app.nav.tracks[a].soloed);
        assert!(app.live_status().unwrap_or_default().contains("always heard"), "{:?}", app.live_status());
    }
}
