//! The usual shortcuts beside the vim keys: Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z,
//! Ctrl+Y and Ctrl+Shift+Z, and Cmd for each. Every one is pressed in every
//! place its letter works, on one copy of a song, and its letter on
//! another: the two must end on the same screen and the same song.

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::transport::Transport;

    use crate::app::standard_keys::Chord;
    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::{self, space};
    use crate::test_support::{press, press_ctrl, press_shift, press_with, screen, type_line};

    const BAR: i64 = 4 * Transport::PPQ;

    /// What a step of a test presses.
    type Keys<'a> = &'a dyn Fn(&mut App);

    fn ch(app: &mut App, c: char) {
        press(app, KeyCode::Char(c));
    }

    fn cmd(app: &mut App, c: char) {
        press_with(app, KeyCode::Char(c), KeyModifiers::SUPER);
    }

    fn said(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    /// The song a key could have changed, beside the screen it shows.
    fn song(app: &App) -> String {
        let tracks: Vec<_> = app
            .nav
            .tracks
            .iter()
            .map(|t| {
                let clips: Vec<_> = t.clips.iter().map(|c| (c.start_tick, c.length_ticks, c.notes.clone())).collect();
                let steps = t.sequencer.as_deref().map(|s| format!("{:?}", s.block(s.selected_slot() as usize)));
                (clips, format!("{:?}", t.lfos), steps)
            })
            .collect();
        let circles: Vec<_> = app.nav.playground.slots.iter().map(|s| s.name.clone()).collect();
        format!("{tracks:?} {circles:?} {:?} {}", app.nav.tempo.tempos(), app.nav.undo_stack.is_changed())
    }

    fn everything(app: &mut App) -> String {
        test_mouse::frame(app);
        format!("{}\n{}\n{}", song(app), test_mouse::state(app), screen(app, 120, 40))
    }

    /// `make` twice: `vim` on one, `usual` on the other, and the same end.
    fn same(make: &dyn Fn() -> App, vim: Keys, usual: Keys) -> App {
        let mut a = make();
        let mut b = make();
        vim(&mut a);
        usual(&mut b);
        let (seen_a, seen_b) = (everything(&mut a), everything(&mut b));
        for (line_a, line_b) in seen_a.lines().zip(seen_b.lines()) {
            assert_eq!(line_a, line_b, "the letter and the shortcut part here");
        }
        assert_eq!(seen_a, seen_b);
        b
    }

    /// Ctrl and Cmd each against the letter.
    fn both_ways(make: &dyn Fn() -> App, vim: Keys, ctrl: Keys, super_: Keys) -> App {
        same(make, vim, super_);
        same(make, vim, ctrl)
    }

    fn note(pitch: u8, start: i64) -> NoteSnapshot {
        NoteSnapshot::new(pitch, 100, start, Transport::PPQ / 2)
    }

    /// Two synth tracks, the first with two clips, standing on its last
    /// clip — so a paste after it has room.
    fn on_a_clip() -> App {
        let mut app = test_mouse::app();
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(1);
        app
    }

    #[test]
    fn a_clip_copies_pastes_and_undoes_the_usual_way() {
        let first = on_a_clip().nav.track_cursor;
        let b = both_ways(
            &on_a_clip,
            &|a| {
                ch(a, 'y');
                ch(a, 'p');
                ch(a, 'u');
                press_ctrl(a, 'r');
            },
            &|a| {
                press_ctrl(a, 'c');
                press_ctrl(a, 'v');
                press_ctrl(a, 'z');
                press_ctrl(a, 'y');
            },
            &|a| {
                cmd(a, 'c');
                cmd(a, 'v');
                cmd(a, 'z');
                press_with(a, KeyCode::Char('z'), KeyModifiers::SUPER | KeyModifiers::SHIFT);
            },
        );
        assert_eq!(b.nav.tracks[first].clips.len(), 3, "the paste did not land, or the redo did not");
        // Ctrl+Shift+Z is the redo too.
        same(
            &on_a_clip,
            &|a| {
                ch(a, 'y');
                ch(a, 'p');
                ch(a, 'u');
                press_ctrl(a, 'r');
            },
            &|a| {
                press_ctrl(a, 'c');
                press_ctrl(a, 'v');
                press_ctrl(a, 'z');
                press_with(a, KeyCode::Char('z'), KeyModifiers::CONTROL | KeyModifiers::SHIFT);
            },
        );
    }

    /// A locked clip, and its cut: copied, then the delete question — whose
    /// yes takes the clip, and Ctrl+V brings it back.
    #[test]
    fn a_locked_clip_cuts_with_the_delete_question() {
        let locked = || {
            let mut app = on_a_clip();
            press(&mut app, KeyCode::Enter);
            app
        };
        let first = locked().nav.track_cursor;
        assert!(locked().nav.element_locked);
        same(&locked, &|a| ch(a, 'y'), &|a| press_ctrl(a, 'c'));
        let b = same(
            &locked,
            &|a| {
                ch(a, 'y');
                space(a, 'd');
            },
            &|a| press_ctrl(a, 'x'),
        );
        assert_eq!(b.nav.confirm_modal.kind, ConfirmKind::DeleteClip, "the cut did not ask: {}", said(&b));
        let b = same(
            &locked,
            &|a| {
                ch(a, 'y');
                space(a, 'd');
                ch(a, 'y');
            },
            &|a| {
                press_ctrl(a, 'x');
                ch(a, 'y');
            },
        );
        assert_eq!(b.nav.tracks[first].clips.len(), 1, "the cut kept the clip");
        assert_eq!(b.yanked_clips.len(), 1, "the cut copied nothing");
    }

    /// A track's name: `y` takes every clip, and Ctrl+V there is the `P`
    /// that lays them on another track.
    #[test]
    fn a_tracks_clips_copy_onto_another_track() {
        let make = || {
            let mut app = test_mouse::app();
            app.nav.track_selected = true;
            app.nav.track_element = TrackElement::Label;
            app
        };
        let b = same(
            &make,
            &|a| {
                ch(a, 'y');
                ch(a, 'j');
                press(a, KeyCode::Enter);
                // On a track's name Ctrl+V is p, as everywhere: the
                // arrangement laid from the playhead.
                ch(a, 'p');
            },
            &|a| {
                press_ctrl(a, 'c');
                ch(a, 'j');
                press(a, KeyCode::Enter);
                press_ctrl(a, 'v');
            },
        );
        let second = b.nav.track_cursor;
        assert_eq!(b.nav.tracks[second].clips.len(), 2, "the arrangement was not laid down");
        // There is no cutting a whole arrangement: it copies and says so.
        let mut app = make();
        press_ctrl(&mut app, 'x');
        assert_eq!(said(&app), "copied \u{b7} a track's clips can't be cut");
        assert_eq!(app.yanked_clips.len(), 2);
    }

    /// A synth track's clip open in the piano roll, three notes in it.
    fn in_the_roll() -> App {
        let mut app = test_mouse::app();
        let t = app.nav.track_cursor;
        app.nav.tracks[t].clips[0].notes = vec![note(60, 0), note(64, Transport::PPQ), note(67, 2 * Transport::PPQ)];
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.focused_pane = Pane::ClipView;
        app.nav.clip_view_visible = true;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.target_clip(t, 0);
        app
    }

    fn highlight(app: &mut App) {
        for _ in 0..4 {
            press_shift(app, 'L');
        }
    }

    fn notes(app: &App) -> usize {
        app.nav.tracks[app.nav.track_cursor].clips[0].notes.len()
    }

    #[test]
    fn highlighted_notes_copy_paste_and_cut() {
        let b = same(
            &in_the_roll,
            &|a| {
                highlight(a);
                ch(a, 'y');
                for _ in 0..8 {
                    ch(a, 'l');
                }
                ch(a, 'p');
            },
            &|a| {
                highlight(a);
                press_ctrl(a, 'c');
                for _ in 0..8 {
                    ch(a, 'l');
                }
                press_ctrl(a, 'v');
            },
        );
        assert!(notes(&b) > 3, "nothing was pasted: {}", said(&b));

        // A cut takes exactly what `y` took, and the highlight with it.
        let mut copied = in_the_roll();
        highlight(&mut copied);
        ch(&mut copied, 'y');
        let mut cut = in_the_roll();
        highlight(&mut cut);
        press_ctrl(&mut cut, 'x');
        assert_eq!(cut.nav.clip_view.piano_roll.yank_buffer, copied.nav.clip_view.piano_roll.yank_buffer);
        assert!(!cut.nav.clip_view.piano_roll.yank_buffer.is_empty());
        assert_eq!(notes(&cut), 3 - cut.nav.clip_view.piano_roll.yank_buffer.len(), "the cut left its notes");
        assert!(!cut.nav.clip_view.piano_roll.has_highlights());
        press_ctrl(&mut cut, 'z');
        assert_eq!(notes(&cut), 3, "Ctrl+Z did not bring the cut notes back");
    }

    /// A sequencer track on its step grid, a step lit under the cursor.
    fn on_a_step() -> App {
        let mut app = test_mouse::app();
        app.create_instrument_track(InstrumentType::Sequencer);
        app.nav.focus_pane(Pane::ClipView);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Sequencer);
        ch(&mut app, 'n');
        app
    }

    #[test]
    fn a_step_copies_pastes_and_cuts() {
        same(
            &on_a_step,
            &|a| {
                ch(a, 'y');
                ch(a, 'l');
                ch(a, 'l');
                ch(a, 'p');
            },
            &|a| {
                press_ctrl(a, 'c');
                ch(a, 'l');
                ch(a, 'l');
                press_ctrl(a, 'v');
            },
        );
        let b = same(
            &on_a_step,
            &|a| {
                ch(a, 'y');
                ch(a, 'x');
            },
            &|a| press_ctrl(a, 'x'),
        );
        assert!(b.seq_step_clip.is_some(), "the cut copied nothing");
    }

    /// The playground's circles: copy, paste, and a cut that asks.
    #[test]
    fn a_circle_copies_pastes_and_cuts() {
        let make = || {
            let mut app = crate::test_playground::song();
            crate::test_playground::with_circles(&mut app);
            app
        };
        let b = same(&make, &|a| {
            ch(a, 'y');
            ch(a, 'p');
        }, &|a| {
            press_ctrl(a, 'c');
            press_ctrl(a, 'v');
        });
        assert_eq!(b.nav.playground.slots.len(), 3);
        let b = same(
            &make,
            &|a| {
                ch(a, 'y');
                ch(a, 'd');
                ch(a, 'y');
            },
            &|a| {
                press_ctrl(a, 'x');
                ch(a, 'y');
            },
        );
        assert_eq!(b.nav.playground.slots.len(), 1, "the cut kept the circle");
    }

    /// An LFO on the chain: copy, paste onto itself, and a cut that asks.
    #[test]
    fn an_lfo_copies_and_cuts_with_its_question() {
        let make = || {
            let mut app = test_mouse::app();
            app.nav.track_selected = true;
            app.nav.track_element = TrackElement::Pan;
            ch(&mut app, '~');
            // Each new LFO draws its own seed; the twins must match.
            let t = app.nav.track_cursor;
            if let Some(lfo) = app.nav.tracks[t].lfos.get_mut(0) {
                lfo.seed = 1;
            }
            app.nav.focus_pane(Pane::ClipView);
            app.nav.clip_view.focus = ClipViewFocus::FxPanel;
            app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
            app.nav.clip_view.fx_cursor = 0;
            app
        };
        assert!(!make().nav.tracks[make().nav.track_cursor].lfos.is_empty(), "no LFO to copy");
        same(&make, &|a| {
            ch(a, 'y');
            ch(a, 'p');
        }, &|a| {
            press_ctrl(a, 'c');
            press_ctrl(a, 'v');
        });
        // The same question as y then d — with its y/n on the bottom row
        // rather than the copy's words.
        let mut a = make();
        ch(&mut a, 'y');
        ch(&mut a, 'd');
        let mut b = make();
        press_ctrl(&mut b, 'x');
        assert_eq!(b.nav.confirm_modal.kind, ConfirmKind::RemoveLfo, "{}", said(&b));
        assert_eq!(a.nav.confirm_modal.message, b.nav.confirm_modal.message);
        assert_eq!(a.nav.lfo.copied, b.nav.lfo.copied);
        assert!(b.nav.lfo.copied.is_some());
        test_mouse::frame(&mut b);
        assert!(screen(&b, 120, 40).contains("y\u{b7}yes"), "the question's keys are not shown");
        ch(&mut a, 'y');
        ch(&mut b, 'y');
        assert_eq!(song(&a), song(&b));
    }

    /// The ruler: bar 1's tempo copied and laid down at bar 7.
    #[test]
    fn a_ruler_point_copies_and_pastes() {
        let make = || {
            let mut app = test_mouse::app();
            space(&mut app, 't');
            assert!(app.nav.ruler.open);
            app
        };
        let b = same(
            &make,
            &|a| {
                ch(a, 'y');
                a.nav.ruler.cursor = 6 * BAR;
                ch(a, 'p');
            },
            &|a| {
                press_ctrl(a, 'c');
                a.nav.ruler.cursor = 6 * BAR;
                press_ctrl(a, 'v');
            },
        );
        assert_eq!(b.nav.tempo.tempos().len(), 2, "{}", said(&b));
    }

    /// The loop brace: a section lifted and stamped, and Ctrl+X is `x`.
    #[test]
    fn the_loop_section_lifts_stamps_and_cuts() {
        let make = || {
            let mut app = in_the_roll();
            app.nav.focused_pane = Pane::Tracks;
            app.nav.loop_editor.set_region(0, BAR);
            app.nav.loop_editor.focus();
            app
        };
        same(&make, &|a| {
            ch(a, 'y');
            ch(a, 'p');
        }, &|a| {
            press_ctrl(a, 'c');
            press_ctrl(a, 'v');
        });
        let b = same(&make, &|a| ch(a, 'x'), &|a| press_ctrl(a, 'x'));
        assert!(b.nav.section_clip.is_some());
        assert_eq!(notes(&b), 0, "the cut kept the notes");
    }

    /// A pad on the sampler: copy, paste on the next key; and a whole pad
    /// copies but is not cut.
    #[test]
    fn a_sampler_pad_copies_and_pastes() {
        let dir = std::env::temp_dir().join(format!("phosphor-standard-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav: PathBuf = dir.join("kick.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&wav, spec).unwrap();
        for i in 0..4_410_i32 {
            w.write_sample((i % 100 - 50) * 200).unwrap();
        }
        w.finalize().unwrap();
        let make = || {
            let mut app = test_mouse::app();
            app.browse_samples = Some(dir.clone());
            app.create_instrument_track(InstrumentType::Sampler);
            app.nav.focused_pane = Pane::ClipView;
            ch(&mut app, 'a');
            ch(&mut app, '/');
            type_line(&mut app, &wav.display().to_string());
            press(&mut app, KeyCode::Enter);
            app
        };
        let b = same(&make, &|a| {
            ch(a, 'y');
            ch(a, 'l');
            ch(a, 'p');
        }, &|a| {
            press_ctrl(a, 'c');
            ch(a, 'l');
            press_ctrl(a, 'v');
        });
        assert!(b.sampler_clip.is_some(), "the pad was not copied: {}", said(&b));
        let mut app = make();
        press_ctrl(&mut app, 'x');
        assert_eq!(said(&app), "copied \u{b7} a whole pad can't be cut");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Nothing to copy: Ctrl+C asks, `n` stays, and Ctrl+C at the question
    /// quits. With changes it is the unsaved-changes question.
    #[test]
    fn ctrl_c_with_nothing_to_copy_asks_to_quit() {
        let mut app = test_mouse::app();
        press_ctrl(&mut app, 'c');
        assert!(app.running);
        assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::Quit);
        assert!(app.nav.confirm_modal.open);
        ch(&mut app, 'n');
        assert!(app.running && !app.nav.confirm_modal.open);
        press_ctrl(&mut app, 'c');
        press_ctrl(&mut app, 'c');
        assert!(!app.running, "Ctrl+C twice did not quit");

        let mut app = test_mouse::app();
        cmd(&mut app, 'c');
        ch(&mut app, 'y');
        assert!(!app.running, "y at Cmd+C's question did not quit");

        let mut app = test_mouse::app();
        ch(&mut app, 'm');
        press_ctrl(&mut app, 'c');
        assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::QuitOverChanges);
        press_ctrl(&mut app, 'c');
        assert!(!app.running);
    }

    /// A copy, then Ctrl+C again: the second asks, so pressing it to get
    /// out of the program still gets out.
    #[test]
    fn the_ctrl_c_after_a_copy_asks_to_quit() {
        let mut app = on_a_clip();
        press_ctrl(&mut app, 'c');
        assert!(!app.nav.confirm_modal.open, "the copy asked to quit");
        assert_eq!(app.yanked_clips.len(), 1);
        press_ctrl(&mut app, 'c');
        assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.kind == ConfirmKind::Quit);
        press_ctrl(&mut app, 'c');
        assert!(!app.running);

        // A key between two copies makes the second a copy again.
        let mut app = on_a_clip();
        press_ctrl(&mut app, 'c');
        ch(&mut app, 'l');
        press_ctrl(&mut app, 'c');
        assert!(!app.nav.confirm_modal.open, "a copy after another key asked to quit");
    }

    /// At any other question Ctrl+C is the no.
    #[test]
    fn ctrl_c_at_a_delete_question_is_no() {
        let mut app = on_a_clip();
        let first = app.nav.track_cursor;
        space(&mut app, 'd');
        assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::DeleteClip);
        press_ctrl(&mut app, 'c');
        assert!(!app.nav.confirm_modal.open && app.running);
        assert_eq!(app.nav.tracks[first].clips.len(), 2, "Ctrl+C deleted the clip");
    }

    /// A name being typed: the shortcuts never copy, paste or undo the
    /// song, never type a letter, and Ctrl+C lets the field go.
    #[test]
    fn a_text_field_keeps_its_typing() {
        let mut app = on_a_clip();
        ch(&mut app, 'm');
        app.nav.track_element = TrackElement::Label;
        ch(&mut app, 'n');
        assert!(app.nav.input_modal.open);
        type_line(&mut app, "ab");
        let typed = app.nav.input_modal.buffer.clone();
        let before = song(&app);
        for c in ['z', 'y', 'v', 'x'] {
            press_ctrl(&mut app, c);
            cmd(&mut app, c);
        }
        assert!(app.nav.input_modal.open);
        assert_eq!(app.nav.input_modal.buffer, typed, "a shortcut typed into the field");
        assert_eq!(song(&app), before, "a shortcut changed the song from inside a name");
        press_ctrl(&mut app, 'c');
        assert!(!app.nav.input_modal.open, "Ctrl+C did not let the field go");
        assert!(app.running);

        // The Space menu's search, the same.
        space(&mut app, '/');
        type_line(&mut app, "lo");
        press_ctrl(&mut app, 'z');
        press_ctrl(&mut app, 'v');
        assert_eq!(song(&app), before);
        assert!(app.nav.space_menu.search.is_some());
    }

    /// The vim keys' own `u` stays out of menus; Ctrl+Z does too.
    #[test]
    fn ctrl_z_stays_out_of_the_menu() {
        let mut app = on_a_clip();
        ch(&mut app, 'm');
        ch(&mut app, ' ');
        assert!(app.nav.space_menu.open);
        let before = song(&app);
        press_ctrl(&mut app, 'z');
        press_ctrl(&mut app, 'y');
        assert_eq!(song(&app), before);
    }

    /// Where `p` is something else, Ctrl+V does not reach it.
    #[test]
    fn ctrl_v_with_no_paste_here_says_so() {
        let mut app = test_mouse::app();
        ch(&mut app, ' ');
        press_ctrl(&mut app, 'v');
        assert_eq!(said(&app), "nothing pastes here \u{b7} Ctrl+V works where p does");
        let mut app = test_mouse::app();
        press_ctrl(&mut app, 'x');
        assert_eq!(said(&app), "nothing to cut here \u{b7} Ctrl+X works where y does");
    }

    /// What crossterm makes of the kitty keyboard protocol's sequences —
    /// `CSI 99;5u` is Ctrl+C, `CSI 99;9u` Cmd+C, `CSI 122;6u` Ctrl+Shift+Z,
    /// `CSI 122;10u` Cmd+Shift+Z: the code point and the modifier bits
    /// (shift 1, alt 2, ctrl 4, super 8, plus one) — and the legacy bytes,
    /// where Ctrl+Shift+Z is Ctrl+Z.
    #[test]
    fn the_shortcuts_are_read_from_ctrl_and_cmd_alike() {
        let key = |c: char, m: KeyModifiers| Chord::of(&KeyEvent::new(KeyCode::Char(c), m));
        let (ctrl, sup, shift, alt) = (KeyModifiers::CONTROL, KeyModifiers::SUPER, KeyModifiers::SHIFT, KeyModifiers::ALT);
        for held in [ctrl, sup] {
            assert_eq!(key('c', held), Some(Chord::Copy));
            assert_eq!(key('x', held), Some(Chord::Cut));
            assert_eq!(key('v', held), Some(Chord::Paste));
            assert_eq!(key('z', held), Some(Chord::Undo));
            assert_eq!(key('y', held), Some(Chord::Redo));
            assert_eq!(key('z', held | shift), Some(Chord::Redo));
            assert_eq!(key('Z', held | shift), Some(Chord::Redo));
            assert_eq!(key('c', held | alt), None, "Alt+Ctrl+C is another key");
        }
        assert_eq!(key('c', KeyModifiers::NONE), None);
        assert_eq!(key('c', alt), None);
        assert_eq!(key('r', ctrl), None, "Ctrl+R is the vim redo, left as it is");
        assert_eq!(key('c', ctrl | sup), None);
    }

    /// Cmd with a key that is not a shortcut is nothing at all — never the
    /// bare letter: Cmd+D does not duplicate, Cmd+Q does not quit.
    #[test]
    fn cmd_with_any_other_key_is_swallowed() {
        for held in [KeyModifiers::SUPER, KeyModifiers::HYPER, KeyModifiers::META] {
            same(
                &on_a_clip,
                &|_| {},
                &|a| {
                    for c in ['d', 'q', 'm', 'p', 'D', 'u'] {
                        press_with(a, KeyCode::Char(c), held);
                    }
                    press_with(a, KeyCode::Enter, held);
                },
            );
        }
    }

    /// With the kitty protocol on (the computer keyboard asks for it),
    /// Ctrl+[, Ctrl+I and Ctrl+M arrive as themselves: they are read as
    /// the Esc, Tab and Enter a plain terminal sends for them.
    #[test]
    fn ctrl_bracket_i_and_m_mean_esc_tab_and_enter() {
        for (c, code) in [('[', KeyCode::Esc), ('i', KeyCode::Tab), ('m', KeyCode::Enter)] {
            same(&on_a_clip, &|a| press(a, code), &|a| press_ctrl(a, c));
        }
    }

    /// The startup card swallows every key; Ctrl+C quits through it as it
    /// always did.
    #[test]
    fn the_whats_new_card_still_lets_ctrl_c_out() {
        let mut app = test_mouse::app();
        app.nav.whats_new.open = true;
        press_ctrl(&mut app, 'z');
        press_ctrl(&mut app, 'v');
        assert!(app.running && app.nav.whats_new.open);
        press_ctrl(&mut app, 'c');
        assert!(!app.running);
    }
}
