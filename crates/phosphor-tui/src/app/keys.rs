//! App methods: keys.

use super::*;

impl App {
    /// One keystroke, and then the bookkeeping that has to happen whichever
    /// way through [`App::dispatch_event`] it went.
    ///
    /// The dispatcher below returns from forty places, which is the right
    /// shape for a key router and the wrong one for "and afterwards, check
    /// this". So the door is here: everything that must be true after *any*
    /// key belongs in this function, where it cannot be skipped by an early
    /// return somebody adds next year.
    pub(crate) fn handle_event(&mut self, event: Event) {
        // A key lets the lanes follow the cursor again after a press on a
        // clip held them still (see `Mouse::hold_view`).
        if matches!(event, Event::Key(_)) {
            self.mouse.hold_view = false;
        }
        // A message belongs to the mode it was said in. The key that leaves
        // that mode takes it away — "h/l move" said by the ruler is wrong
        // over the export panel — unless that key said something new.
        let mode = crate::ui::mode_tag(&self.nav).0;
        let said = self.status_message.as_ref().map(|(_, at)| *at);
        // A key or a click is a hand on a knob: what it turns may be
        // recorded, at the moment it arrived.
        self.open_input(phosphor_midi::clock::now_micros());
        // Only a key that means the same on its own: the second key of a
        // Space-menu or effect-menu chord means something else once the
        // menu is shut, and is never played again.
        let alone = !self.nav.space_menu.open && !self.nav.fx_menu.open;
        self.key_in_hand = match &event {
            Event::Key(key) if key.kind != KeyEventKind::Release && alone => Some(*key),
            _ => None,
        };
        self.take_event(event);
        self.key_in_hand = None;
        self.close_input();
        if crate::ui::mode_tag(&self.nav).0 != mode && self.status_message.as_ref().map(|(_, at)| *at) == said {
            self.status_message = None;
        }
        // The checks after every input — keys here, the deck's own controls
        // in `deck` — live in one place: see `App::after_input`.
        //
        // A sampler audition is a sound the engine holds until it is told to
        // stop, and most of the ways out of the pad map are keys that know
        // nothing about it. Source mode borrows a track's plugin slot, and
        // the keys that can take that track away — delete, undo, a session
        // load — know nothing about the borrow. Root-learn is armed at one
        // zone, and an arming left standing would take the next note played
        // anywhere in the box and retune that zone with it.
        self.after_input();
    }

    /// An event as the terminal sent it, down to one pressed key.
    pub(crate) fn take_event(&mut self, event: Event) {
        // The terminal losing the focus may never send the button coming
        // up: a drag is put down, and a key it is sounding ends.
        if matches!(event, Event::FocusLost) {
            self.let_go();
        }
        // Esc mid-drag calls the drag off, and that is all it does — ahead
        // of the computer keyboard, whose Esc would otherwise take it.
        if let Event::Key(key) = &event {
            if key.code == KeyCode::Esc && key.kind != KeyEventKind::Release && self.cancel_grab() {
                return;
            }
            // ...and a count-in, from anywhere: the bar line is coming,
            // and the way out must not depend on what has the keys.
            if key.code == KeyCode::Esc && key.kind != KeyEventKind::Release && self.cancel_count_in() {
                return;
            }
            // The tour's card has every key while it is up, ahead of the
            // computer keyboard: Ctrl+K pressed to try what a card says
            // must not start playing behind it.
            if key.kind != KeyEventKind::Release && self.tour_key(*key) {
                return;
            }
            // The right-click menu has every key while it is up — Ctrl+X
            // and the computer keyboard's letters too.
            if key.kind != KeyEventKind::Release && self.context_menu_key(*key) {
                return;
            }
            // So does the sidechain source picker.
            if key.kind != KeyEventKind::Release && self.side_picker_key(*key) {
                return;
            }
            // And the list of what `sys` records.
            if key.kind != KeyEventKind::Release && self.source_picker_key(*key) {
                return;
            }
            // And an automation lane's control picker.
            if key.kind != KeyEventKind::Release && self.lane_picker_key(*key) {
                return;
            }
        }
        // Ctrl+K's computer keyboard, ahead of the filter below: a key
        // coming up is when its note ends. See `computer_keys`.
        if self.computer_keys_event(&event) {
            return;
        }
        let key = match event {
            Event::Key(key) => {
                // A drag under way is put down first, so the key acts on
                // what the drag left.
                self.let_go();
                key
            }
            // A click or the wheel, answered through these same doors.
            Event::Mouse(mouse) => return self.handle_mouse(mouse),
            // A paste: a file dropped on the window, or text typed in one go.
            Event::Paste(text) => return self.take_paste(&text),
            _ => return,
        };

        // One keystroke, one trip through everything below.
        //
        // A Unix terminal reports a keystroke once and there is nothing else
        // to report, so this used to be the whole story. The Windows console
        // reports the key going down *and* coming back up — `ReadConsoleInput`
        // hands back both records and crossterm turns the second into
        // `KeyEventKind::Release` — so every action in this function ran
        // twice per key. A note played twice, a selector stepped two
        // positions, and worst of all a toggle flipped and flipped straight
        // back, which reads as a control that does nothing at all.
        //
        // `Repeat` is treated as a press. Holding a key is how a knob gets
        // swept, and a Unix terminal's own auto-repeat already arrives here as
        // a stream of presses; dropping the kind that means the same thing
        // would make a held key worse than it is now. Little emits `Repeat`
        // here — crossterm reports it only for the kitty keyboard protocol,
        // which this application asks for only while the computer keyboard
        // plays, and that takes its keys above — so accepting it costs
        // nothing and keeps held keys working wherever one does arrive.
        //
        // Filtered here rather than beside `event::read`, because this is the
        // door the tests knock on; a filter the tests cannot reach is a filter
        // that gets removed.
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return;
        }

        // Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z and their kin turn into the vim
        // key they stand for here, and go down the same road below — see
        // `standard_keys`.
        let key = super::standard_keys::plain_meaning(key);
        if self.standard_key(key) {
            return;
        }
        self.dispatch_event(key);
    }

    /// One pressed key, down the road every key takes: the questions and
    /// cards that are up first, then the pane with the focus.
    pub(crate) fn dispatch_event(&mut self, key: crossterm::event::KeyEvent) {
        use crate::debug_log as dbg;

        // The what's-new card, shown once after an update. Ctrl+C still
        // quits, but with the card up nothing else reaches the app: Esc or
        // Enter dismisses it (and records the version as seen), j/k scroll it,
        // and every other key is swallowed so a startup card cannot be typed
        // through into the session underneath.
        if self.nav.whats_new.open {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => self.dismiss_whats_new(),
                KeyCode::Char('j') | KeyCode::Down => self.nav.whats_new.scroll_body(1),
                KeyCode::Char('k') | KeyCode::Up => self.nav.whats_new.scroll_body(-1),
                KeyCode::PageDown => self.nav.whats_new.scroll_body(8),
                KeyCode::PageUp => self.nav.whats_new.scroll_body(-8),
                KeyCode::Char('g') | KeyCode::Home => self.nav.whats_new.scroll_body(-9999),
                KeyCode::Char('G') | KeyCode::End => self.nav.whats_new.scroll_body(9999),
                _ => {}
            }
            return;
        }

        // A learn waiting for a controller's knob: Esc calls it off, and so
        // does any other key. The player has moved on, and a learn left
        // standing would bind the next knob touched to something they have
        // stopped looking at. `M` again re-arms it, below.
        if self.nav.midi_learn.armed.is_some() {
            self.cancel_learn();
            if key.code == KeyCode::Esc {
                self.flash("learn cancelled");
                return;
            }
        }

        // Ctrl+S → quick save
        if key.code == KeyCode::Char('s') && key.modifiers.contains(KeyModifiers::CONTROL) {
            dbg::user("Ctrl+S → save");
            self.handle_save();
            return;
        }

        // Undo (u) / Redo (Ctrl+r) — global, like every DAW's.
        //
        // Blocked only where `u` is a letter (text entry) or an answer
        // (menus and modals). A locked fader, a locked sequencer grid and an
        // open effect panel all let it through: none of them bind `u` to
        // anything, and a key that undoes here and does nothing there is a
        // key nobody can trust. Edit mode routes its own `u` so its submodes
        // can decide. Text entry is `NavState::typing`, which covers fields
        // that open inside a pane as well as over it — the search on a
        // plugin's panel is the one that used to undo "tune" as it was typed.
        if key.code == KeyCode::Char('u') {
            dbg::user(&format!("u key received: modifiers={:?} space={} typing={} confirm={} instr={} fx={}",
                key.modifiers, self.nav.space_menu.open, self.nav.typing(),
                self.nav.confirm_modal.open, self.nav.instrument_modal.open, self.nav.fx_menu.open));
        }
        if self.song_keys_reach() && !self.nav.clip_view.piano_roll.edit_mode {
            if key.code == KeyCode::Char('u') && !key.modifiers.contains(KeyModifiers::SHIFT) {
                dbg::user("u → performing undo");
                self.perform_undo();
                return;
            }
            if key.code == KeyCode::Char('r') && key.modifiers.contains(KeyModifiers::CONTROL) {
                self.perform_redo();
                return;
            }
        }

        // The crates.io update notice, when one is up: Esc waves it away, but
        // only at the top level where Esc is otherwise idle — see
        // `update_notice_dismissible`, which is what keeps this from stealing
        // the Esc that backs out of a menu or a mode.
        if self.nav.update_notice().is_some()
            && key.code == KeyCode::Esc
            && self.update_notice_dismissible()
        {
            self.nav.update_dismissed = true;
            return;
        }

        // Confirmation modal — y/n
        if self.nav.confirm_modal.open {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    let kind = self.nav.confirm_modal.kind;
                    self.nav.confirm_modal.close();
                    self.execute_confirm(kind);
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    let kind = self.nav.confirm_modal.kind;
                    self.nav.confirm_modal.close();
                    // Not opening the copy still leaves the crashed plugin
                    // to ask about.
                    if kind == ConfirmKind::OpenCrashCopy {
                        self.ask_about_crashed_plugin();
                    }
                    // No voice track: the vocoder stays, waiting for one.
                    if kind == ConfirmKind::VoiceTrack {
                        self.decline_voice_offer();
                    }
                    // The input stays as it was; the fix is said.
                    if kind == ConfirmKind::BothOnDevice {
                        self.decline_both_on_device();
                    }
                    // Nothing is captured; the next R asks again.
                    if kind == ConfirmKind::ComputerAudio {
                        self.flash("sys waits \u{b7} R asks again");
                    }
                    // The clip keeps its notes; the text typed is back in
                    // its field, not lost.
                    if kind == ConfirmKind::ReplaceWithPattern {
                        self.pattern_no();
                    }
                    // Whatever the answer was about is no longer pending.
                    // The picker underneath, if there is one, is left exactly
                    // as it was — name and all — because "no" means "not that
                    // file", not "start again".
                    self.nav.preset_modal.pending_name.clear();
                    self.nav.favourites_view.pending = None;
                    self.pending_save = None;
                    self.pending_version = None;
                }
                _ => {}
            }
            return;
        }

        // The LFO panel takes every key while it is up, after the questions
        // it raises (remove, unfreeze) and after undo, which works on it.
        if self.nav.lfo.open.is_some() {
            self.handle_lfo_panel_keys(key);
            return;
        }

        // The effects browser takes every key while it is up, over whatever
        // opened it — a track's rack, a circle's, the mixer's — and the
        // plugins' own list, a step down inside it, takes them first.
        if self.nav.fx_menu.open && !self.nav.input_modal.open && !self.nav.file_picker.open {
            if self.nav.plugin_browser().is_some() && self.handle_plugin_browser_key(key) {
                return;
            }
            self.handle_fx_browser_key(key);
            return;
        }

        // Quantize modal — j/k navigate, h/l adjust, Enter applies
        // The practice room's keys, when it is open. Only Space falls
        // through, so the space menu — and the transport through it — stays
        // reachable; any other key would act on the song hidden behind the
        // room, a track muted or a clip deleted out of sight.
        if self.nav.practice.open
            && !self.nav.input_modal.open
            && !self.nav.file_picker.open
            && !self.nav.export.open
            && !self.nav.space_menu.open
            && (self.handle_practice_keys(key) || key.code != KeyCode::Char(' '))
        {
            return;
        }
        // The playground's, the same way: a card or a list opened over it
        // from the Space menu has its own keys while it is up.
        if self.nav.playground_screen.open
            && !self.nav.input_modal.open
            && !self.nav.file_picker.open
            && !self.nav.export.open
            && !self.nav.space_menu.open
            && !self.nav.audio_setup.open
            && !self.nav.versions.open
            && !self.nav.history.open
            && !self.nav.midi_learn.list_open
            && self.handle_playground_keys(key)
        {
            return;
        }
        // The mixer's, the same way.
        if self.nav.mixer.open
            && !self.nav.input_modal.open
            && !self.nav.file_picker.open
            && !self.nav.export.open
            && !self.nav.space_menu.open
            && !self.nav.audio_setup.open
            && !self.nav.versions.open
            && !self.nav.history.open
            && !self.nav.midi_learn.list_open
            && self.handle_mixer_keys(key)
        {
            return;
        }

        // After the input modal's check by way of the guard here: the name
        // prompt opens over the editor, and typing must land in the field.
        if self.nav.prog_editor.open && !self.nav.input_modal.open {
            self.handle_prog_editor_keys(key);
            return;
        }

        // A note tool's card has every key while it is up — see
        // `note_tools`.
        if self.card_key(key) {
            return;
        }

        // Input modal active — capture all keys for text entry
        if self.nav.input_modal.open {
            match key.code {
                KeyCode::Esc => {
                    self.nav.input_modal.close();
                }
                // A pattern that does not read keeps its field open, the
                // clip playing on as it was — see `pattern_ops`.
                KeyCode::Enter if matches!(self.nav.input_modal.kind, InputModalKind::Pattern { .. }) => {
                    if let InputModalKind::Pattern { track, clip } = self.nav.input_modal.kind {
                        self.pattern_enter(track, clip);
                    }
                }
                KeyCode::Enter => {
                    // What was typed, or the suggestion when nothing was —
                    // never a filename the player did not choose.
                    let path = self.nav.input_modal.resolved();
                    let kind = self.nav.input_modal.kind;
                    self.nav.input_modal.close();
                    if !path.is_empty() {
                        match kind {
                            // Whether it landed is the save picker's
                            // business, not this field's: the field is
                            // already closed, and the status bar has said so
                            // either way.
                            InputModalKind::SaveAs => {
                                self.do_save(&path);
                            }
                            InputModalKind::Open => self.request_open(&path),
                            InputModalKind::PresetName => self.request_preset_save(&path),
                            InputModalKind::PresetRename => self.do_rename_preset(&path),
                            InputModalKind::KitName => self.request_kit_save(&path),
                            InputModalKind::RenameTrack => self.do_rename_track(&path),
                            InputModalKind::ProgressionName => {
                                let trimmed = path.trim().to_string();
                                if !trimmed.is_empty() {
                                    self.nav.prog_editor.name = trimmed;
                                }
                            }
                            InputModalKind::SamplePath => self.do_load_sample(&path),
                            InputModalKind::ChopPath => self.do_chop_file(&path),
                            InputModalKind::ImportPath => self.do_import(&path),
                            InputModalKind::RulerValue => self.ruler_value_typed(&path),
                            InputModalKind::LoopTempo => self.loop_tempo_typed(&path),
                            InputModalKind::SectionName => self.section_name_typed(&path),
                            InputModalKind::ControlValue => self.control_value_typed(&path),
                            InputModalKind::CircleName => self.name_circle(&path),
                            InputModalKind::LoopPath => self.add_loop_file(&path),
                            InputModalKind::TablePath => self.import_table_file(std::path::Path::new(&path)),
                            InputModalKind::FrameSize => self.frame_size_typed(&path),
                            InputModalKind::TableName => self.table_name_typed(&path),
                            InputModalKind::RollBar => self.roll_bar_typed(&path),
                            InputModalKind::DreamName { bank } => self.dream_named(bank, &path),
                            InputModalKind::SendAmount { track, slot } => self.send_amount_typed(track, slot, &path),
                            // Taken above, before the field closes.
                            InputModalKind::Pattern { .. } => {}
                        }
                    }
                    if matches!(kind, InputModalKind::ControlValue | InputModalKind::SendAmount { .. }) {
                        self.release_after_typing();
                    }
                }
                KeyCode::Backspace => { self.nav.input_modal.backspace(); }
                KeyCode::Delete => { self.nav.input_modal.delete(); }
                KeyCode::Left => { self.nav.input_modal.move_left(); }
                KeyCode::Right => { self.nav.input_modal.move_right(); }
                KeyCode::Home => { self.nav.input_modal.move_home(); }
                KeyCode::End => { self.nav.input_modal.move_end(); }
                // Held control is a shortcut somebody meant, not a letter:
                // Ctrl+K reaches the field now, and must not type a `k`.
                KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.nav.input_modal.type_char(ch);
                }
                _ => {}
            }
            return;
        }

        // The file picker — the list that opens a project or puts a sound
        // on a pad. Checked after the input modal for the preset browser's
        // reason: `/` swaps the list for a typed path, and while that field
        // is up it has the keys.
        //
        // Nothing falls out of the handler below. Every letter in it is a
        // filter character, and a letter that reached the pane underneath
        // would be a `d` inside a filename deleting something.
        if self.nav.file_picker.open {
            self.handle_file_picker_keys(key);
            return;
        }

        // The export panel, under the picker and the questions it raises:
        // every key is its own while it is up — Esc cancels a render at
        // once, and nothing reaches the song underneath.
        if self.nav.export.open {
            self.handle_export_keys(key);
            return;
        }

        // The audio setup card: its own few keys while it is up.
        if self.nav.audio_setup.open {
            self.handle_audio_setup_keys(key);
            return;
        }

        // Preset browser — j/k navigate, Enter saves or loads, d deletes.
        // Checked after the confirm and input modals, because both of those
        // are raised *from* here: the name prompt and the overwrite/delete
        // questions take the keys while they are up, and the browser is still
        // underneath when they close.
        if self.nav.preset_modal.open {
            use crate::state::PresetRow;
            // While `/` narrows the list every letter types; the arrows
            // move and Esc gives the whole list back.
            if self.nav.preset_modal.filter.is_some() {
                match key.code {
                    KeyCode::Esc => self.nav.preset_modal.clear_filter(),
                    KeyCode::Backspace => self.nav.preset_modal.type_filter(None),
                    KeyCode::Down => self.nav.preset_modal.move_down(),
                    KeyCode::Up => self.nav.preset_modal.move_up(),
                    KeyCode::Enter => match self.nav.preset_modal.row() {
                        PresetRow::Preset(_) | PresetRow::Factory(_) => self.load_selected_preset(),
                        PresetRow::Save => self.request_preset_name(),
                        _ => {}
                    },
                    KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        self.nav.preset_modal.type_filter(Some(ch));
                    }
                    _ => {}
                }
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    dbg::user("preset browser: close");
                    self.nav.preset_modal.close();
                }
                KeyCode::Char('j') | KeyCode::Down => self.nav.preset_modal.move_down(),
                KeyCode::Char('k') | KeyCode::Up => self.nav.preset_modal.move_up(),
                KeyCode::Char('/') => self.nav.preset_modal.start_filter(),
                KeyCode::Char('n') => self.request_preset_rename(),
                KeyCode::Char('*') => self.star_preset_row(),
                KeyCode::Enter => match self.nav.preset_modal.row() {
                    PresetRow::Save => self.request_preset_name(),
                    PresetRow::Preset(_) | PresetRow::Factory(_) => self.load_selected_preset(),
                    PresetRow::SaveKit => self.request_kit_name(),
                    PresetRow::Kit(_) => {
                        if let Some(name) = self.nav.preset_modal.selected_kit() {
                            let name = name.to_string();
                            self.do_load_kit_onto_sampler(&name);
                        }
                    }
                },
                KeyCode::Char('d') => match self.nav.preset_modal.row() {
                    PresetRow::Kit(_) => self.request_kit_delete(),
                    _ => self.request_preset_delete(),
                },
                _ => {}
            }
            return;
        }

        // The favourites, for the preset browser's reason: the remove
        // question is raised from here and takes the keys while it is up.
        if self.nav.favourites_view.open {
            self.handle_favourites_key(key);
            return;
        }

        // The library: a line to type into, so every key is its own.
        if self.nav.library.open {
            self.handle_library_key(key);
            return;
        }

        // The MIDI map's list, for the preset browser's reason: the forget
        // question is raised from here and takes the keys while it is up.
        if self.nav.midi_learn.list_open {
            self.handle_midi_map_keys(key);
            return;
        }

        // The two lists of the song's past: saved versions (whose question
        // about going back is raised from here) and the undo history (whose
        // own u and Ctrl+R keep its cursor on now). Space goes past either to
        // the menu, as it does past the ruler, so Space+U and Space+Z reach
        // one from the other.
        let past_list_keys = !self.nav.space_menu.open && key.code != KeyCode::Char(' ');
        if self.nav.versions.open && past_list_keys {
            self.handle_versions_keys(key);
            return;
        }
        if self.nav.history.open && past_list_keys {
            self.handle_history_key(key);
            return;
        }

        // `'` and a digit: to that section, at the next bar line while the
        // song plays. Ahead of the ruler and every pane, so it works from
        // wherever the player is — except a text field, where `'` is part of
        // a name or a search; Esc lets a waiting jump go.
        if std::mem::take(&mut self.jump_armed) {
            if let KeyCode::Char(c) = key.code {
                if let Some(digit) = c.to_digit(10) {
                    self.jump_to_section(digit);
                    return;
                }
            }
        }
        if key.code == KeyCode::Char('\'') && !self.nav.space_menu.open && !self.nav.typing() {
            self.jump_armed = true;
            self.flash("' then 1-9 jumps to that section \u{00b7} 0 is the tenth");
            return;
        }
        if key.code == KeyCode::Esc && self.engine.transport.pending_jump().is_some() {
            self.cancel_section_jump();
            return;
        }
        // Esc on the freezing track's row, with nothing else open to back
        // out of, asks before stopping the freeze: a freeze half done is
        // work thrown away. Anywhere else Esc does what it always does.
        // Esc while a table imports stops the import: nothing is lost, the
        // oscillator keeps what it had, so there is nothing to ask.
        if key.code == KeyCode::Esc && self.table_importing() {
            self.cancel_table_import();
            return;
        }
        // So does Esc while an audio file imports: nothing of it is kept.
        if key.code == KeyCode::Esc && self.audio_importing() {
            self.cancel_audio_import();
            return;
        }
        // Esc while the master's limiter is aiming stops the aim, wherever
        // the keys are: the gain stays as it was, so nothing is lost.
        if key.code == KeyCode::Esc && self.esc_reaches_aim() {
            self.cancel_aim();
            return;
        }
        // And while the take editor listens to a take: nothing is kept.
        if key.code == KeyCode::Esc && self.esc_reaches_pitch_listen() {
            self.cancel_pitch_listen();
            return;
        }
        if key.code == KeyCode::Esc && self.esc_reaches_freeze() {
            self.nav.confirm_modal.show(ConfirmKind::CancelFreeze, "Cancel the freeze?  y/n");
            return;
        }
        // A clip being played for a chop stops at Esc: nothing is made
        // yet, so nothing is lost and nothing is asked.
        if key.code == KeyCode::Esc && self.esc_stops_note_render() {
            return;
        }
        // A bounce the same way, on its own track's row.
        if key.code == KeyCode::Esc && self.esc_reaches_bounce() {
            let question = if self.joining() { "Cancel the join?  y/n" } else { "Cancel the bounce?  y/n" };
            self.nav.confirm_modal.show(ConfirmKind::CancelBounce, question);
            return;
        }
        if key.code == KeyCode::Esc && self.esc_closes_scope() {
            self.close_scope();
            return self.flash("scope closed");
        }

        // The ruler — its cursor has the keys while the strip is up. Space
        // passes through to the menu, and once the menu is open the key
        // after it is the menu's: play, pause and Space+T to close are
        // where they always are.
        if self.nav.ruler.open && !self.nav.space_menu.open && key.code != KeyCode::Char(' ') {
            self.handle_ruler_key(key);
            return;
        }

        // Loop editor active — controls locked to loop markers
        // BUT Space passes through to open the space menu (so user can
        // play/pause), and the key after it belongs to the menu.
        if self.nav.loop_editor.active
            && !self.nav.space_menu.open
            && key.code != KeyCode::Char(' ')
            && key.code != KeyCode::Tab
            && key.code != KeyCode::BackTab
        {
            self.handle_loop_editor_key(key);
            return;
        }

        // The add browser — Space A, or `i` on a sampler pad.
        if self.nav.instrument_modal.open {
            dbg::user(&format!("add browser: {:?}", key.code));
            self.handle_add_browser_key(key);
            return;
        }

        // A held Space is one Space. With the computer keyboard on, the
        // terminal reports held keys as repeats, and a held Space would
        // open the menu, play, open it, pause. Plain terminals send a held
        // key as presses, which cannot be told apart and are let through.
        if key.code == KeyCode::Char(' ') && key.kind == KeyEventKind::Repeat {
            return;
        }

        // Space menu open
        if self.nav.space_menu.open {
            // A help card takes the keys while it is up: j/k read it, Esc
            // puts it down. The shortcuts underneath do not fire — a page of
            // text is not a menu, and `p` in the middle of one should not
            // start the transport.
            if self.nav.space_menu.topic.is_some() {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.nav.space_menu.close_topic();
                    }
                    KeyCode::Char(' ') => {
                        self.nav.space_menu.close_topic();
                        self.nav.space_menu.open = false;
                    }
                    KeyCode::Char('j') | KeyCode::Down => self.nav.space_menu.scroll_body(1),
                    KeyCode::Char('k') | KeyCode::Up => self.nav.space_menu.scroll_body(-1),
                    KeyCode::PageDown => self.nav.space_menu.scroll_body(8),
                    KeyCode::PageUp => self.nav.space_menu.scroll_body(-8),
                    KeyCode::Char('g') | KeyCode::Home => self.nav.space_menu.scroll_body(-999),
                    KeyCode::Char('G') | KeyCode::End => self.nav.space_menu.scroll_body(999),
                    _ => {}
                }
                return;
            }
            // `/` searches every action and every key in help; while it
            // does, every letter types.
            if self.nav.space_menu.search.is_some() {
                self.handle_space_search_key(key);
                return;
            }
            // Space again is play/pause, as Space is in every other DAW —
            // it falls through to the menu's letters below; Esc closes.
            match key.code {
                KeyCode::Char('/') => self.nav.space_menu.start_search(),
                KeyCode::Esc => {
                    dbg::user("space menu: close");
                    self.nav.space_menu.open = false;
                }
                KeyCode::Char('j') | KeyCode::Down => self.nav.move_down(),
                KeyCode::Char('k') | KeyCode::Up => self.nav.move_up(),
                KeyCode::Tab => self.nav.space_menu.switch_section(),
                KeyCode::Enter => {
                    if let Some(action) = self.nav.enter() {
                        dbg::user(&format!("space menu: Enter → {:?}", action));
                        self.handle_space_action(action);
                    }
                }
                KeyCode::Char(ch) => {
                    dbg::user(&format!("space menu: '{ch}'"));
                    if let Some(action) = self.nav.space_menu_handle(ch) {
                        dbg::system(&format!("space action: {:?}", action));
                        self.handle_space_action(action);
                    }
                }
                _ => {}
            }
            return;
        }

        // A search for a control on a plugin's panel takes every key while it
        // is typed — a space or a hyphen is part of a name, not the menu or
        // the tempo — and `/` on a plugin's panel starts one. See
        // `plugin_panel_keys`.
        if self.nav.control_search.is_some() {
            self.handle_control_search_key(key);
            return;
        }
        if key.code == KeyCode::Char('/') && self.start_control_search() {
            return;
        }

        // Space → open space menu (blocked in edit mode when in clip view,
        // and while source mode has the track's plugin slot on loan).
        //
        // Source mode refuses every other key in words — "source mode is on
        // pad C4 · r records · esc puts the sampler back" — because while it
        // is on the sampler is out of the slot and nothing else on the screen
        // means what it says. The space menu is a door into saving, loading
        // and half the box, and it was the one key that walked straight past
        // the refusal. It is refused here rather than swallowed, and in the
        // mode's own words, so the answer is the same from every tab.
        let in_edit = self.nav.focused_pane == Pane::ClipView && self.nav.clip_view.piano_roll.edit_mode;
        if key.code == KeyCode::Char(' ') && !in_edit {
            if self.in_sampler_source() {
                dbg::user("Space → refused: source mode is on");
                self.flash_sampler_source_keys();
                return;
            }
            dbg::user("Space → open space menu");
            self.nav.toggle_space_menu();
            return;
        }

        // Tab — blocked while piano roll is in column/row editing mode, and
        // while a step grid knob is being held: a locked control takes every
        // key, or "h adjusts" and "h moves" are the same press.
        //
        // The trim strip is blocked on the same grounds, and it is the same
        // stated contract: the strip "owns every key while it is open", so
        // `esc` is the way out of it and Tab is not. A held knob and a mode
        // with its own key table are the same promise from the player's side,
        // and two guards that said different things would be the kind of
        // difference nobody can predict. The chop screen is a third such mode.
        match key.code {
            KeyCode::Tab | KeyCode::BackTab
                if self.nav.focused_pane == Pane::ClipView
                    && (self.nav.tab_holds_a_control()
                        || (self.nav.clip_view.clip_tab == ClipTab::Pads && self.nav.chop_here().is_some())) =>
            {
                return;
            }
            KeyCode::Tab if self.nav.focused_pane == Pane::ClipView
                && (self.nav.clip_view.piano_roll.focus != PianoRollFocus::Navigation
                    || self.nav.clip_view.piano_roll.edit_mode) => {
                // Tab blocked in column/row/edit mode — controls are locked
                return;
            }
            KeyCode::Tab if self.nav.focused_pane == Pane::ClipView => {
                dbg::user("Tab → cycle clip view tab");
                self.nav.cycle_tab();
                return;
            }
            KeyCode::Tab => {
                dbg::user("Tab → next pane");
                self.nav.focus_next_pane();
                return;
            }
            KeyCode::BackTab => {
                dbg::user("Shift+Tab → prev pane");
                self.nav.focus_prev_pane();
                return;
            }
            _ => {}
        }

        // Global BPM adjustment (+/- always work)
        match key.code {
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.nudge_tempo(1.0);
                return;
            }
            KeyCode::Char('-') => {
                self.nudge_tempo(-1.0);
                return;
            }
            _ => {}
        }

        // `M` teaches a controller's knob or pad the control under the
        // cursor, wherever there is one: a panel row, a track's fader, pan or
        // send, a transport switch. See `midi_learn`.
        if key.code == KeyCode::Char('M') {
            if let Some(target) = self.learn_target_here() {
                self.arm_learn(target);
                return;
            }
        }
        // `~` puts an LFO on the same control, or opens the one it has. See
        // `lfo_ops`.
        if key.code == KeyCode::Char('~') && self.lfo_key() {
            return;
        }

        match self.nav.focused_pane {
            Pane::Transport => self.handle_transport_keys(key),
            Pane::Tracks => self.handle_tracks_keys(key),
            // A frozen track's notes, panel and inserts are in its frozen
            // audio: an edit there asks to unfreeze it first. Moving about
            // just moves.
            Pane::ClipView => {
                // `"` and a pattern clip's `c` before the roll's edits,
                // which a pattern clip refuses.
                if self.roll_pattern_key(key) {
                    return;
                }
                if self.only_moves_here(key) || !self.clip_view_edit_refused() {
                    self.handle_clip_view_keys(key);
                }
            }
        }
    }


    pub(crate) fn handle_transport_keys(&mut self, key: crossterm::event::KeyEvent) {
        use crate::debug_log as dbg;

        if self.nav.transport_ui.editing {
            // Controls locked to the current element
            match self.nav.transport_ui.element {
                TransportElement::Bpm => match key.code {
                    KeyCode::Char('l') | KeyCode::Right => {
                        self.nudge_tempo(1.0);
                    }
                    KeyCode::Char('h') | KeyCode::Left => {
                        self.nudge_tempo(-1.0);
                    }
                    KeyCode::Esc | KeyCode::Enter => {
                        dbg::user("transport: release BPM edit");
                        self.nav.transport_ui.editing = false;
                    }
                    _ => {}
                },
                TransportElement::Key => self.handle_key_lock(key),
                // Loop delegates to the loop editor; Record and Metronome
                // have no editing mode. Enter or Esc releases any of them.
                _ => {
                    if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
                        self.nav.transport_ui.editing = false;
                    }
                }
            }
            return;
        }

        // Not editing — navigate between elements
        let tu = &mut self.nav.transport_ui;
        match key.code {
            KeyCode::Char('h') | KeyCode::Left => {
                tu.element = tu.element.move_left();
                dbg::user(&format!("transport: → {}", tu.element.label()));
            }
            KeyCode::Char('l') | KeyCode::Right => {
                tu.element = tu.element.move_right();
                dbg::user(&format!("transport: → {}", tu.element.label()));
            }
            KeyCode::Enter => {
                dbg::user(&format!("transport: Enter on {}", tu.element.label()));
                match tu.element {
                    TransportElement::Bpm => { tu.editing = true; }
                    TransportElement::Key => self.lock_song_key(),
                    TransportElement::Record => self.toggle_record_switch(),
                    TransportElement::Punch => self.step_punch(true),
                    TransportElement::Write => self.toggle_write_arm(),
                    TransportElement::Keep => self.capture_midi(),
                    TransportElement::Loop => {
                        self.nav.loop_editor.focus();
                    }
                    TransportElement::Metronome => self.toggle_metronome(),
                    TransportElement::RecordMode => {
                        self.nav.record_replace = !self.nav.record_replace;
                        self.song_setting_changed();
                        self.flash(if self.nav.record_replace {
                            "take mode: re-record · R clears the loop range first"
                        } else {
                            "take mode: overdub · passes layer up"
                        });
                    }
                    TransportElement::CountIn => self.step_count_in(true),
                }
            }
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Esc => { dbg::user("transport: Esc → deselect"); }
            _ => {}
        }
    }


    pub(crate) fn handle_tracks_keys(&mut self, key: crossterm::event::KeyEvent) {
        use crate::debug_log as dbg;

        // Razor mode: its cut line has the lanes' keys — see `razor`. A cut
        // on a frozen track asks for itself.
        if self.nav.razor.on {
            self.handle_razor_key(key);
            return;
        }
        // The take lanes have the keys while they are open — see `takes`.
        if self.nav.take_lanes.is_open() {
            self.handle_take_key(key);
            return;
        }
        // `A`, and the automation lanes' rows — see `envelope_keys`.
        if self.automation_key(key) {
            return;
        }
        // `#`, the grid's key, `?` and unheld J/K — see `lane_keys`.
        if self.arranger_key(key) {
            return;
        }

        // A frozen track's music, patch and inserts are in its frozen audio:
        // anything but moving about and mixing asks to unfreeze it first.
        if !self.frozen_track_lets(key) && self.ask_unfreeze_to_edit(self.nav.track_cursor) {
            return;
        }

        // ── Element locked mode: Enter was pressed on the selected element ──
        // Clip: h/l = move, Shift+H/L = stretch right edge, Ctrl+H/L = trim
        //       left edge, y/p/d/P = yank/paste/duplicate, o = loop,
        //       Y/D = linked yank/duplicate, c = unlink, Esc = unlock
        // Volume: h/l = fader down/up, Esc or Enter = release
        if self.nav.element_locked {
            // Shift and ←/→ are H and L: a fader's stride, a clip's end.
            let key = capital(key, Arrows::Across);
            // Pan and the sends: the fader's contract on the routing cells.
            // The readout goes to the status bar because the header cell has
            // three characters and a send that reads `-12` is not the same
            // information as "send A, twelve decibels down".
            if matches!(
                self.nav.track_element,
                crate::state::TrackElement::Pan
                    | crate::state::TrackElement::SendA
                    | crate::state::TrackElement::SendB
            ) {
                match key.code {
                    KeyCode::Esc | KeyCode::Enter => self.nav.escape(),
                    KeyCode::Char('h') | KeyCode::Left => self.step_routing(-1),
                    KeyCode::Char('l') | KeyCode::Right => self.step_routing(1),
                    KeyCode::Char('H') => self.stride_routing(false),
                    KeyCode::Char('L') => self.stride_routing(true),
                    // A held send takes an amount typed: "35" is 35%.
                    KeyCode::Char(c) if c.is_ascii_digit() => {
                        if let Some(phosphor_app::midi_learn::Mix::Send(slot)) = self.mix_of(self.nav.track_element) {
                            self.ask_send_amount(self.nav.track_cursor, slot, Some(c));
                        }
                    }
                    _ => {}
                }
                return;
            }
            if self.nav.track_element == crate::state::TrackElement::Volume {
                match key.code {
                    KeyCode::Esc | KeyCode::Enter => {
                        dbg::user("fader: release");
                        self.nav.escape();
                    }
                    KeyCode::Char('h') | KeyCode::Left => self.step_fader(-1),
                    KeyCode::Char('l') | KeyCode::Right => self.step_fader(1),
                    KeyCode::Char('H') | KeyCode::Char('L') => {
                        let up = key.code == KeyCode::Char('L');
                        let steps = self.nav.current_track().map_or(0, |t| t.stride_steps(up));
                        self.step_fader(steps);
                    }
                    _ => {}
                }
                return;
            }
            if let crate::state::TrackElement::Clip(idx) = self.nav.track_element {
                // The fades mode has the clip's keys while it is on.
                if self.fade_mode_key(key) {
                    return;
                }
                let shift = key.modifiers.contains(KeyModifiers::SHIFT);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Esc => {
                        dbg::user("clip locked: Esc → unlock");
                        self.end_clip_ride();
                        self.nav.escape();
                    }
                    // Ctrl+h/l: trim left edge
                    KeyCode::Char('h') | KeyCode::Left if ctrl => {
                        self.move_clip_left_edge(idx, -1);
                    }
                    KeyCode::Char('l') | KeyCode::Right if ctrl => {
                        self.move_clip_left_edge(idx, 1);
                    }
                    // Shift+H/L: stretch/shrink right edge
                    KeyCode::Char('H') | KeyCode::Char('h') | KeyCode::Left if shift => {
                        self.move_clip_right_edge(idx, -1);
                    }
                    KeyCode::Char('L') | KeyCode::Char('l') | KeyCode::Right if shift => {
                        self.move_clip_right_edge(idx, 1);
                    }
                    // Plain h/l: move clip left/right
                    KeyCode::Char('h') | KeyCode::Left => {
                        self.move_clip(idx, -1);
                    }
                    KeyCode::Char('l') | KeyCode::Right => {
                        self.move_clip(idx, 1);
                    }
                    // J/K, and Shift with the arrows: to the track below
                    // or above, as a drag takes it.
                    KeyCode::Char('J') => self.ride_clips(0, 1),
                    KeyCode::Char('K') => self.ride_clips(0, -1),
                    KeyCode::Down if shift => self.ride_clips(0, 1),
                    KeyCode::Up if shift => self.ride_clips(0, -1),
                    // Clip operations
                    KeyCode::Char('y') => { self.yank_clip(idx); }
                    KeyCode::Char('p') => { self.paste_clip_after(idx); }
                    KeyCode::Char('P') => { self.paste_clip_to_track(); }
                    KeyCode::Char('d') => { self.duplicate_clip(idx); }
                    // The linked twins of y and d, and the way out of a link.
                    KeyCode::Char('Y') => { self.yank_linked_clip(idx); }
                    KeyCode::Char('D') => self.duplicate_linked_clip(idx),
                    // `c` takes a layer off a press: the link first, then a
                    // pattern's text (printed to notes).
                    KeyCode::Char('c')
                        if self.nav.link_copies(self.nav.track_cursor, idx).is_empty()
                            && self.clip_is_pattern(self.nav.track_cursor, idx) =>
                    {
                        self.print_pattern((self.nav.track_cursor, idx));
                    }
                    KeyCode::Char('c') => self.unlink_clip(idx),
                    KeyCode::Char('"') => self.open_pattern_field(self.nav.track_cursor, Some(idx)),
                    KeyCode::Char('o') => self.toggle_clip_loop(idx),
                    // The razor: cut it at the playhead, or the mode.
                    KeyCode::Char('S') => self.split_at_playhead(idx),
                    KeyCode::Char('C') => self.chop_clip(idx),
                    KeyCode::Char('t') => self.toggle_razor(),
                    // Joined with the clip after it — see `clip_join`.
                    KeyCode::Char('g') => self.join_key(),
                    // Its fades: the mode, or one straight to the playhead.
                    KeyCode::Char('f') => self.enter_fades(idx),
                    KeyCode::Char('F') => self.fade_to_playhead(idx),
                    // Its takes, a lane each, to comp from.
                    KeyCode::Char('e') => self.toggle_take_lanes(idx),
                    // An audio clip's own: the take it plays, its gain, and
                    // how it follows the tempo.
                    code if self.audio_clip_tempo_key(idx, code) => {}
                    // A MIDI clip has no takes and no gain of its own; a
                    // key that does nothing there says why instead.
                    KeyCode::Char('[' | ']' | 'j' | 'k') | KeyCode::Up | KeyCode::Down
                        if self.audio_clip(idx).is_none() =>
                    {
                        self.flash("takes and gain are for audio clips");
                    }
                    KeyCode::Char('[') => self.step_take(idx, -1),
                    KeyCode::Char(']') => self.step_take(idx, 1),
                    // Up and down for its level, as a fader is; `+`/`-` are
                    // the tempo everywhere.
                    KeyCode::Char('j') | KeyCode::Down => self.step_clip_gain(idx, -1),
                    KeyCode::Char('k') | KeyCode::Up => self.step_clip_gain(idx, 1),
                    _ => {}
                }
            }
            return;
        }

        // ── Normal tracks mode ──
        // The groups' keys work on rows, not on a row's cells.
        if !self.nav.track_selected && self.handle_group_key(key) {
            return;
        }
        // F freezes the row's track from a selected cell as well as from
        // the row, as b bounces it: a held clip's F is its fade, above.
        if key.code == KeyCode::Char('F') {
            self.freeze_or_unfreeze();
            return;
        }
        // b bounces the track, or the clips picked on it, to a new audio
        // track; B replaces the track with its audio, asking.
        if let KeyCode::Char(c @ ('b' | 'B')) = key.code {
            self.bounce_key(c == 'B');
            return;
        }
        match key.code {
            KeyCode::Char('q') if !self.nav.track_selected => {
                dbg::user("q → quit");
                self.request_quit();
            }
            // Several clips selected: Esc lets them go first.
            KeyCode::Esc if self.clear_clip_selection() => {}
            KeyCode::Esc => {
                dbg::user("Esc → back");
                self.nav.track_anchor = None;
                self.nav.escape();
            }
            KeyCode::Char('j') | KeyCode::Down => {
                dbg::user(&format!("j/Down → move down (cursor was {})", self.nav.track_cursor));
                self.nav.clip_marks.clear();
                self.nav.move_down();
            }
            KeyCode::Char('k') | KeyCode::Up => {
                dbg::user(&format!("k/Up → move up (cursor was {})", self.nav.track_cursor));
                self.nav.clip_marks.clear();
                self.nav.move_up();
            }
            // H/L, and Shift with ←/→, on a selected clip: the selection
            // widened to the next clip, as Shift and an arrow widen one in
            // any list.
            KeyCode::Char('H') | KeyCode::Char('L') | KeyCode::Left | KeyCode::Right
                if self.nav.cursor_clip().is_some()
                && (matches!(key.code, KeyCode::Char(_)) || key.modifiers.contains(KeyModifiers::SHIFT)) =>
            {
                self.widen_clip_selection(matches!(key.code, KeyCode::Char('L') | KeyCode::Right));
            }
            KeyCode::Char('y')
                if self.nav.track_selected
                && matches!(self.nav.track_element, crate::state::TrackElement::Clip(_)) =>
            {
                if let crate::state::TrackElement::Clip(idx) = self.nav.track_element {
                    self.yank_clip(idx);
                }
            }
            KeyCode::Char('Y')
                if self.nav.track_selected
                && matches!(self.nav.track_element, crate::state::TrackElement::Clip(_)) =>
            {
                if let crate::state::TrackElement::Clip(idx) = self.nav.track_element {
                    self.yank_linked_clip(idx);
                }
            }
            // On the label, y takes the whole arrangement — every clip with
            // its bars — so P can lay it under another instrument.
            KeyCode::Char('y')
                if self.nav.track_selected
                && self.nav.track_element == crate::state::TrackElement::Label =>
            {
                self.yank_all_clips();
            }
            KeyCode::Char('p')
                if self.nav.track_selected
                && matches!(self.nav.track_element, crate::state::TrackElement::Clip(_)) =>
            {
                if let crate::state::TrackElement::Clip(idx) = self.nav.track_element {
                    self.paste_clip_after(idx);
                }
            }
            // On the label, p lays the clipboard at the playhead.
            KeyCode::Char('p')
                if self.nav.track_selected
                && self.nav.track_element == crate::state::TrackElement::Label =>
            {
                self.paste_at_playhead();
            }
            KeyCode::Char('P')
                if self.nav.track_selected =>
            {
                self.paste_clip_to_track();
            }
            KeyCode::Char('d')
                if self.nav.track_selected
                && matches!(self.nav.track_element, crate::state::TrackElement::Clip(_)) =>
            {
                if let crate::state::TrackElement::Clip(idx) = self.nav.track_element {
                    self.duplicate_clip(idx);
                }
            }
            // The layering gesture's other half: double the whole track —
            // instrument, panel, effects, clips — directly below itself.
            KeyCode::Char('D')
                if self.nav.track_selected =>
            {
                self.duplicate_current_track();
            }
            // On the label, n names the track.
            KeyCode::Char('n')
                if self.nav.track_selected
                && self.nav.track_element == crate::state::TrackElement::Label =>
            {
                self.rename_key();
            }
            // On a return's row, d deletes it, asking; the master says it
            // stays. Selected or not, as Space d is.
            KeyCode::Char('d')
                if self.nav.current_track().is_some_and(crate::state::TrackState::is_bus) =>
            {
                self.request_return_delete();
            }
            // On a return's or the master's row, a adds a return.
            KeyCode::Char('a')
                if self.nav.current_track().is_some_and(crate::state::TrackState::is_bus) =>
            {
                self.add_return();
            }
            // The lanes are a window on the song: z closer, Z further out,
            // [ and ] along it by half a window.
            KeyCode::Char('z') =>self.zoom_lanes(true),
            KeyCode::Char('Z') =>self.zoom_lanes(false),
            KeyCode::Char('[') =>self.nav.timeline.scroll_halves(-1),
            KeyCode::Char(']') =>self.nav.timeline.scroll_halves(1),
            KeyCode::Char('h') | KeyCode::Left => {
                self.nav.clip_marks.clear();
                self.nav.move_left();
            }
            KeyCode::Char('l') | KeyCode::Right => {
                self.nav.clip_marks.clear();
                self.nav.move_right();
            }
            // A clip number being typed: Enter takes it at once, as the
            // bar's `clip:12_` invites, rather than acting on the cell under
            // the cursor while the number waits out its half second.
            KeyCode::Enter if !self.nav.number_buf.display().is_empty() => {
                if let Some(number) = self.nav.number_buf.commit() {
                    self.nav.jump_to_clip(number);
                }
            }
            // The follow cell steps its mode, as the input cell steps its
            // input — but with an undo step and a reason when refused, which
            // are the app's to give.
            KeyCode::Enter
                if self.nav.track_selected && self.nav.track_element == crate::state::TrackElement::Follow =>
            {
                dbg::user("Enter → chord follow");
                self.cycle_follow();
            }
            // A return's pre/post switch, a press a throw.
            KeyCode::Enter
                if self.nav.track_selected && self.nav.track_element == crate::state::TrackElement::PrePost =>
            {
                self.toggle_pre_fader(self.nav.track_cursor);
            }
            // `+n`: the sends block, on the first send past B.
            KeyCode::Enter if self.nav.track_selected && self.nav.track_element == crate::state::TrackElement::MoreSends => {
                self.nav.open_rack_here();
                self.nav.clip_view.fx_cursor = self.nav.sends_start() + 2;
            }
            // The master's mono check.
            KeyCode::Enter if self.nav.track_selected && self.nav.track_element == crate::state::TrackElement::Mono => {
                self.toggle_mono();
            }
            // A hardware synth's sends have no sound to send: said, not
            // held.
            KeyCode::Enter
                if self.nav.track_selected
                    && matches!(self.nav.track_element, crate::state::TrackElement::SendA | crate::state::TrackElement::SendB)
                    && self.nav.current_track().is_some_and(|t| t.external_out().is_some()) =>
            {
                self.flash(phosphor_app::midi_out::NO_SENDS);
            }
            KeyCode::Enter => {
                dbg::user(&format!("Enter → select (track_selected={})", self.nav.track_selected));
                self.nav.enter();
                if self.nav.element_locked
                    && self.nav.track_element == crate::state::TrackElement::Volume
                {
                    let external = self.nav.current_track().is_some_and(|t| t.external_out().is_some());
                    let words = if external {
                        "fader sends the synth CC7 \u{b7} h/l H/L move \u{b7} Esc releases"
                    } else {
                        "fader: h/l 1 dB \u{b7} H/L 6 dB \u{b7} Esc releases"
                    };
                    self.status_message = Some((words.into(), std::time::Instant::now()));
                }
                if self.nav.track_element == crate::state::TrackElement::Input {
                    if let Some(track) = self.nav.current_track() {
                        let message = self.input_words(track);
                        let computer = track.armed && track.input.is_computer();
                        self.flash(message);
                        // Arrived at the computer on an armed track: the
                        // capture starts once the input has rested here a
                        // moment, never as the cycle passes through.
                        self.computer_rest = computer.then(|| (self.nav.track_cursor, std::time::Instant::now()));
                    }
                }
                // An audio clip locks for moving, trimming, its takes and
                // its gain; say which keys, since they are not a roll's.
                if let (true, crate::state::TrackElement::Clip(idx)) =
                    (self.nav.element_locked, self.nav.track_element)
                {
                    if self.audio_clip(idx).is_some() {
                        self.flash("audio clip: hl move \u{b7} f fades \u{b7} [] take \u{b7} jk gain \u{b7} w sync");
                    }
                }
            }
            KeyCode::Char('i')
                if self.nav.current_track().is_some_and(|t| t.is_audio()) =>
            {
                if !self.refuse_computer_monitoring() {
                    self.toggle_monitoring();
                }
            }
            // `o` on an audio track's input: what `sys` records.
            KeyCode::Char('o')
                if self.nav.track_selected
                && self.nav.track_element == crate::state::TrackElement::Input
                && self.nav.current_track().is_some_and(|t| t.is_audio()) =>
            {
                self.computer_source_key();
            }
            // I brings a file in, as Space+I does: a WAV or an MP3 onto
            // this audio track, or a new one; a MIDI file's tracks.
            KeyCode::Char('I') =>{
                dbg::user("I → import");
                self.open_import_picker();
            }
            KeyCode::Char('m') =>{
                dbg::user("m → toggle mute");
                self.nav.toggle_mute();
            }
            KeyCode::Char('s') =>{
                dbg::user("s → toggle solo");
                self.solo_key();
            }
            KeyCode::Char('r') =>{
                dbg::user("r → toggle arm");
                self.arm_key();
            }
            KeyCode::Char('R') =>{
                dbg::user("R → toggle loop record");
                self.toggle_loop_record();
                self.log_transport_state();
            }
            KeyCode::Char(ch @ '0'..='9') if self.nav.track_selected => {
                self.nav.digit_input(ch);
            }
            // The razor: S cuts the clip under the cursor at the playhead,
            // t puts the lanes in razor mode.
            KeyCode::Char('S')
                if self.nav.track_selected
                && matches!(self.nav.track_element, crate::state::TrackElement::Clip(_)) =>
            {
                if let crate::state::TrackElement::Clip(idx) = self.nav.track_element {
                    self.split_at_playhead(idx);
                }
            }
            // C chops a clip onto a sampler, as the pad map's C does.
            KeyCode::Char('C')
                if self.nav.track_selected
                && matches!(self.nav.track_element, crate::state::TrackElement::Clip(_)) =>
            {
                if let crate::state::TrackElement::Clip(idx) = self.nav.track_element {
                    self.chop_clip(idx);
                }
            }
            KeyCode::Char('t') =>self.toggle_razor(),
            // `g` on a clip: the clips selected joined into one — see
            // `clip_join`. (Off a clip, on a row not selected, it groups.)
            KeyCode::Char('g') if self.nav.cursor_clip().is_some() => self.join_key(),
            // `"`: a pattern — for the clip under the cursor, or a new
            // clip on this track. See `pattern_ops`.
            KeyCode::Char('"') => self.pattern_key(),
            _ => {}
        }
    }


    pub(crate) fn handle_clip_view_keys(&mut self, key: crossterm::event::KeyEvent) {
        use crate::debug_log as dbg;
        use crate::state::PianoRollFocus;

        // Edit mode intercepts all keys
        if self.nav.clip_view.piano_roll.edit_mode {
            self.handle_edit_mode_keys(key);
            return;
        }
        // A Dream layer's own rack, while it has the clip view.
        if self.nav.layer_rack().is_some() && self.layer_rack_keys(key) {
            return;
        }

        // The chain list takes its own keys: `b`, `[`, `]`, `d` and `a` mean
        // nothing to a parameter strip and everything to a slot list, and
        // Enter opens a panel rather than adjusting anything.
        // The menu-open case stays INSIDE the handler: skipping the handler
        // while the menu was up sent Enter to the generic panel branch below,
        // and the chosen effect was never added.
        if self.nav.clip_view.focus == ClipViewFocus::FxPanel
            && self.nav.clip_view.fx_panel_tab == FxPanelTab::TrackFx
            && self.handle_fx_chain_keys(key)
        {
            return;
        }

        // If we're in the FX panel side, use the old synth/fx controls
        if self.nav.clip_view.focus == ClipViewFocus::FxPanel {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.nav.escape(),
                KeyCode::Char('j') | KeyCode::Down => self.nav.move_down(),
                KeyCode::Char('k') | KeyCode::Up => self.nav.move_up(),
                KeyCode::Char('h') | KeyCode::Left => {
                    let before = self.nav.program_before_turn();
                    self.nav.move_left();
                    self.send_synth_param_update();
                    self.say_program_turn(before, false, false);
                }
                KeyCode::Char('l') | KeyCode::Right => {
                    let before = self.nav.program_before_turn();
                    self.nav.move_right();
                    self.send_synth_param_update();
                    self.say_program_turn(before, true, false);
                }
                // The stride, as on the [inst] tab: the next bank on a
                // program control. The index's rows are places, not knobs.
                KeyCode::Char(c @ ('H' | 'L'))
                    if self.nav.clip_view.fx_panel_tab == FxPanelTab::Synth && !self.nav.synth_column_is_index() =>
                {
                    self.stride_synth(c == 'L');
                }
                // The panel's sound keys, as on the [inst] tab: this column
                // is the same panel, and where Space 3 lands.
                KeyCode::Char('w' | 'W' | '*')
                    if self.nav.clip_view.fx_panel_tab == FxPanelTab::Synth && !self.nav.synth_column_is_index() =>
                {
                    self.sound_keys(key);
                }
                // A sampler's panel is also where sounds go on — and this
                // strip is where a fresh, clipless track lands, so the
                // gesture works from the first moment the track exists.
                // A no-op on every other instrument.
                KeyCode::Char('a') => self.open_sample_prompt(),
                _ => {}
            }
            return;
        }

        // An effect's panel takes its own keys, for the same reason the step
        // grid does: every one of h, j, k, l, Enter and the digits means
        // something different on a grid of bands.
        if self.nav.clip_view.focus == ClipViewFocus::PianoRoll
            && self.nav.clip_view.clip_tab == ClipTab::Fx
        {
            self.handle_fx_panel_keys(key);
            return;
        }
        // A return's, the master's or a group's own page.
        if self.nav.clip_view.focus == ClipViewFocus::PianoRoll && self.nav.clip_view.clip_tab == ClipTab::Strip {
            self.handle_strip_page_keys(key);
            return;
        }

        // The step grid takes its own keys. Checked before the tabs below it
        // because every one of them — j, k, h, l, Enter, the digits — means
        // something different on a step grid, and a key that falls through to
        // the piano roll from here would move a cursor nobody can see.
        if self.nav.clip_view.focus == ClipViewFocus::PianoRoll
            && self.nav.clip_view.clip_tab == ClipTab::Sequencer
        {
            self.handle_sequencer_keys(key);
            return;
        }

        // The pad map takes its own keys, for the step grid's reason: h, l,
        // the digits and Enter all mean something different on a keyboard
        // full of pads, and a key that fell through from here would move a
        // cursor nobody can see.
        if self.nav.clip_view.focus == ClipViewFocus::PianoRoll
            && self.nav.clip_view.clip_tab == ClipTab::Pads
        {
            self.handle_sampler_keys(key);
            return;
        }

        // The instrument tab is the instrument's own panel, so it takes the
        // keys the panel takes. Without this the tab rendered controls and
        // the keys fell through to the piano roll underneath it, which is
        // what made it feel like a mock-up: it looked like a panel and
        // nothing typed into it arrived anywhere.
        //
        // In source mode this is the *borrowed* instrument's panel — see
        // `NavState::panel` — and the keys are the same keys, deliberately.
        // `Esc` included: on this tab it means "out of the panel" on every
        // track in the box, and a second meaning here would be the one key
        // that tore a mode down from a place that never says the mode is on.
        // The mode's own `Esc` is on the pads tab, where the banner offering
        // it is.
        if self.nav.clip_view.focus == ClipViewFocus::PianoRoll
            && self.nav.clip_view.clip_tab == ClipTab::InstConfig
        {
            self.handle_inst_panel_keys(key);
            return;
        }

        // Settings tab — route directly to nav methods which handle settings internally
        if self.nav.clip_view.focus == ClipViewFocus::PianoRoll
            && self.nav.clip_view.clip_tab == ClipTab::Settings
        {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.nav.escape(),
                KeyCode::Char('j') | KeyCode::Down => self.nav.move_down(),
                KeyCode::Char('k') | KeyCode::Up => self.nav.move_up(),
                KeyCode::Char('h') | KeyCode::Left => self.nav.move_left(),
                KeyCode::Char('l') | KeyCode::Right => self.nav.move_right(),
                _ => {}
            }
            return;
        }

        // An audio track has no notes to edit: its clip view is the clip's
        // takes and gain, and takes those keys alone.
        if self.nav.clip_view.focus == ClipViewFocus::PianoRoll && self.nav.clip_view_is_audio() {
            // The take editor, while it is open over the panel.
            if self.pitch_key(key) {
                return;
            }
            let clip = self.nav.clip_view_target.map(|(_, clip)| clip);
            match (key.code, clip) {
                (KeyCode::Esc | KeyCode::Char('q'), _) => self.nav.escape(),
                (KeyCode::Enter, Some(clip)) => self.open_pitch(clip),
                (code, Some(clip)) if self.audio_clip_tempo_key(clip, code) => {}
                (KeyCode::Char('['), Some(clip)) => self.step_take(clip, -1),
                (KeyCode::Char(']'), Some(clip)) => self.step_take(clip, 1),
                (KeyCode::Char('j') | KeyCode::Down, Some(clip)) => self.step_clip_gain(clip, -1),
                (KeyCode::Char('k') | KeyCode::Up, Some(clip)) => self.step_clip_gain(clip, 1),
                (KeyCode::Backspace | KeyCode::Delete, Some(clip)) => self.reset_clip_gain(clip),
                (KeyCode::Char('h') | KeyCode::Left, _) => self.nav.move_left(),
                (KeyCode::Char('i'), _) => self.toggle_monitoring(),
                // What the panel offers when there is no clip yet, for the
                // track the panel shows.
                (KeyCode::Char('r'), _) => {
                    self.toggle_arm_at(self.nav.clip_view_target.map_or(self.nav.track_cursor, |(t, _)| t));
                }
                (KeyCode::Char('R'), _) => {
                    self.toggle_loop_record();
                    self.log_transport_state();
                }
                _ => {}
            }
            return;
        }

        // Piano roll side — route by focus level
        // Read focus level and state before any mutable borrows
        let focus = self.nav.clip_view.piano_roll.focus;
        let col = self.nav.clip_view.piano_roll.column;
        let cursor_note = self.nav.clip_view.piano_roll.cursor_note;

        match focus {
            // Browsing: h/l navigates columns, Enter selects a column
            PianoRollFocus::Navigation => {
                let shift = key.modifiers.contains(KeyModifiers::SHIFT);

                // The lane under the notes has the keys — see `roll_lane`.
                if self.nav.clip_view.piano_roll.automation_focus {
                    self.lane_key(key);
                    return;
                }

                // Highlight-locked stretch mode: Enter was pressed while highlights
                // were active. h/l adjusts left edge, H/L adjusts right edge.
                if self.nav.clip_view.piano_roll.highlight_locked {
                    let step = self.nav.clip_view.piano_roll.grid
                        .step_ticks(phosphor_core::transport::Transport::PPQ);
                    match key.code {
                        KeyCode::Esc => {
                            self.nav.clip_view.piano_roll.highlight_locked = false;
                            dbg::user("piano roll: stretch unlocked");
                        }
                        KeyCode::Char('h') | KeyCode::Left if !shift => {
                            self.stretch_highlighted_notes(-step, false);
                        }
                        KeyCode::Char('l') | KeyCode::Right if !shift => {
                            self.stretch_highlighted_notes(step, false);
                        }
                        KeyCode::Char('H') | KeyCode::Char('h') | KeyCode::Left if shift => {
                            self.stretch_highlighted_notes(-step, true);
                        }
                        KeyCode::Char('L') | KeyCode::Char('l') | KeyCode::Right if shift => {
                            self.stretch_highlighted_notes(step, true);
                        }
                        KeyCode::Char('d') => {
                            let col_range = self.nav.clip_view.piano_roll.highlight_range();
                            let row_range = self.nav.clip_view.piano_roll.row_highlight_range();
                            self.delete_highlighted_notes(col_range, row_range);
                        }
                        _ => {}
                    }
                    return;
                }

                // Zoom, the whole clip, a bar, the next clip, the ends and
                // the pages — see `roll_nav`.
                if self.roll_nav_key(key) {
                    return;
                }
                // Quantize, groove, duplicate, chop, fit, legato, the notes
                // menu — see `note_tools`.
                if self.note_tool_key(key) {
                    return;
                }

                // Shift and ←/→ highlight as H and L do; Shift and ↑/↓
                // already do as J and K.
                match capital(key, Arrows::Across).code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        let pr = &self.nav.clip_view.piano_roll;
                        if pr.highlight_start.is_some() || pr.row_highlight_low.is_some() {
                            self.nav.clip_view.piano_roll.clear_all_highlights();
                        } else {
                            self.nav.escape();
                        }
                    }
                    KeyCode::Char('J') | KeyCode::Down if shift => {
                        // Shift+j or Shift+Down: start or expand row highlight downward
                        self.nav.clip_view.piano_roll.highlight_down();
                        dbg::user(&format!("piano roll: row highlight {:?}", self.nav.clip_view.piano_roll.row_highlight_range()));
                    }
                    KeyCode::Char('K') | KeyCode::Up if shift => {
                        // Shift+k or Shift+Up: start or expand row highlight upward
                        self.nav.clip_view.piano_roll.highlight_up();
                        dbg::user(&format!("piano roll: row highlight {:?}", self.nav.clip_view.piano_roll.row_highlight_range()));
                    }
                    KeyCode::Char('j') | KeyCode::Down => {
                        let has_highlights = self.nav.clip_view.piano_roll.has_highlights();
                        if has_highlights {
                            // Down a semitone — folded, a step of the key.
                            if !self.notes_by_scale_step(false) {
                                self.move_highlighted_notes(0, -1);
                            }
                        } else {
                            self.nav.clip_view.piano_roll.move_down();
                        }
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        let has_highlights = self.nav.clip_view.piano_roll.has_highlights();
                        if has_highlights {
                            // Up a semitone — folded, a step of the key.
                            if !self.notes_by_scale_step(true) {
                                self.move_highlighted_notes(0, 1);
                            }
                        } else {
                            self.nav.clip_view.piano_roll.move_up();
                        }
                    }
                    KeyCode::Char('H') if shift => {
                        // Shift+h: start or expand highlight left
                        self.nav.clip_view.piano_roll.start_highlight();
                        self.nav.clip_view.piano_roll.highlight_left();
                        dbg::user(&format!("piano roll: highlight left, range {:?}", self.nav.clip_view.piano_roll.highlight_range()));
                    }
                    KeyCode::Char('L') if shift => {
                        // Shift+l: start or expand highlight right
                        self.nav.clip_view.piano_roll.start_highlight();
                        self.nav.clip_view.piano_roll.highlight_right();
                        dbg::user(&format!("piano roll: highlight right, range {:?}", self.nav.clip_view.piano_roll.highlight_range()));
                    }
                    KeyCode::Char('h') | KeyCode::Left => {
                        let has_highlights = self.nav.clip_view.piano_roll.has_highlights();
                        if has_highlights {
                            self.move_highlighted_notes(-1, 0);
                        } else {
                            self.nav.clip_view.piano_roll.move_column_left();
                            dbg::user(&format!("piano roll: col {}", self.nav.clip_view.piano_roll.column_display()));
                        }
                    }
                    KeyCode::Char('l') | KeyCode::Right => {
                        let has_highlights = self.nav.clip_view.piano_roll.has_highlights();
                        if has_highlights {
                            self.move_highlighted_notes(1, 0);
                        } else {
                            self.nav.clip_view.piano_roll.move_column_right();
                            dbg::user(&format!("piano roll: col {}", self.nav.clip_view.piano_roll.column_display()));
                        }
                    }
                    KeyCode::Char('d') => {
                        // Delete notes in highlighted region (columns, rows, or both)
                        let col_range = self.nav.clip_view.piano_roll.highlight_range();
                        let row_range = self.nav.clip_view.piano_roll.row_highlight_range();
                        if col_range.is_some() || row_range.is_some() {
                            self.delete_highlighted_notes(col_range, row_range);
                        }
                    }
                    KeyCode::Char('y') => {
                        // Yank notes in highlighted region
                        let col_range = self.nav.clip_view.piano_roll.highlight_range();
                        let row_range = self.nav.clip_view.piano_roll.row_highlight_range();
                        if col_range.is_some() || row_range.is_some() {
                            self.yank_selected_notes(col_range, row_range);
                            self.nav.clip_view.piano_roll.clear_all_highlights();
                            dbg::user("piano roll: yanked highlighted notes");
                        }
                    }
                    KeyCode::Char('p') => {
                        // Paste yanked notes at highlighted position or cursor
                        let col_start = self.nav.clip_view.piano_roll.highlight_range()
                            .map(|(s, _)| s)
                            .unwrap_or(self.nav.clip_view.piano_roll.column);

                        // Row offset: shift yanked notes so the highest yanked note
                        // lands on the highest highlighted row (or cursor note)
                        let yank_buf = &self.nav.clip_view.piano_roll.yank_buffer;
                        let yank_max = yank_buf.iter().map(|n| n.note).max().unwrap_or(60);
                        let target_note = self.nav.clip_view.piano_roll.row_highlight_range()
                            .map(|(_, hi)| hi)
                            .unwrap_or(self.nav.clip_view.piano_roll.cursor_note);
                        let row_offset = target_note as i16 - yank_max as i16;

                        self.paste_selected_notes(col_start, Some(row_offset));
                        self.nav.clip_view.piano_roll.clear_all_highlights();
                        self.send_clip_update();
                        dbg::user(&format!("piano roll: pasted notes (shift={row_offset})"));
                    }
                    KeyCode::Char('n') => {
                        self.draw_note(col, cursor_note);
                        self.send_clip_update();
                        dbg::user(&format!("piano roll: toggle note {} at col {}", cursor_note, col + 1));
                    }
                    KeyCode::Char('X') => {
                        self.clear_clip_controls();
                    }
                    // Velocity, as edit mode rides it — see `velocity`.
                    KeyCode::Char(',') => self.velocity_grid_nudge(-8),
                    KeyCode::Char('.') => self.velocity_grid_nudge(8),
                    KeyCode::Char('<') => self.velocity_grid_nudge(-24),
                    KeyCode::Char('>') => self.velocity_grid_nudge(24),
                    KeyCode::Char('f') => self.toggle_roll_fold(),
                    KeyCode::Char('#') => self.toggle_roll_snap(),
                    KeyCode::Char('A') => {
                        self.toggle_automation_lane();
                    }
                    // Coarse vertical: a whole octave a press, for reaching a
                    // bass note or a lead line without walking every semitone.
                    KeyCode::Char('}') => {
                        self.nav.clip_view.piano_roll.jump_octave_up();
                    }
                    KeyCode::Char('{') => {
                        self.nav.clip_view.piano_roll.jump_octave_down();
                    }
                    // Snap to the nearest pitch that has a note, so editing an
                    // existing note never means scrolling to find it.
                    KeyCode::Char(']') => {
                        self.snap_note_up();
                    }
                    // Go to the playhead: the column the music is on right
                    // now, which is where the note that just sounded wrong
                    // lives.
                    KeyCode::Char('g') => {
                        self.jump_to_playhead();
                    }
                    KeyCode::Char('[') => {
                        self.snap_note_down();
                    }
                    KeyCode::Enter => {
                        let has_highlights = self.nav.clip_view.piano_roll.has_highlights();
                        if has_highlights {
                            // Lock highlights for stretching (Right-Left-Trick on highlighted group)
                            self.nav.clip_view.piano_roll.highlight_locked = true;
                            self.status_message = Some(("stretch mode: h/l=left edge, H/L=right edge, Esc=unlock".into(), std::time::Instant::now()));
                            dbg::user("piano roll: Enter → highlight locked for stretching");
                        } else {
                            let indices = self.note_indices_in_column(col);
                            dbg::user(&format!("piano roll: Enter → column {} selected ({} notes)", self.nav.clip_view.piano_roll.column_display(), indices.len()));
                            self.nav.clip_view.piano_roll.enter(indices);
                        }
                    }
                    KeyCode::Char(ch @ '0'..='9') => {
                        if self.nav.clip_view.piano_roll.type_digit(ch) {
                            dbg::user(&format!("piano roll: jump to col {}", self.nav.clip_view.piano_roll.column_display()));
                        }
                    }
                    _ => {}
                }
            }

            // Column selected (Right Left Trick):
            //   h/l = adjust LEFT edge of ALL notes in column
            //   H/L = adjust RIGHT edge of ALL notes in column
            //   j/k = go deeper → individual note (Row mode)
            //   Esc = back to Browsing
            PianoRollFocus::Selected => {
                let shift = key.modifiers.contains(KeyModifiers::SHIFT);
                let step = self.nav.clip_view.piano_roll.grid
                    .step_ticks(phosphor_core::transport::Transport::PPQ);
                match key.code {
                    KeyCode::Esc => {
                        dbg::user("piano roll: Esc → browsing");
                        self.nav.clip_view.piano_roll.escape();
                    }
                    KeyCode::Char('h') | KeyCode::Left if !shift => {
                        self.adjust_column_edges(-step, false);
                        self.send_clip_update();
                        dbg::user("piano roll: col left edge \u{2190}");
                    }
                    KeyCode::Char('l') | KeyCode::Right if !shift => {
                        self.adjust_column_edges(step, false);
                        self.send_clip_update();
                        dbg::user("piano roll: col left edge \u{2192}");
                    }
                    KeyCode::Char('H') | KeyCode::Char('h') | KeyCode::Left => {
                        self.adjust_column_edges(-step, true);
                        self.send_clip_update();
                        dbg::user("piano roll: col right edge \u{2190}");
                    }
                    KeyCode::Char('L') | KeyCode::Char('l') | KeyCode::Right => {
                        self.adjust_column_edges(step, true);
                        self.send_clip_update();
                        dbg::user("piano roll: col right edge \u{2192}");
                    }
                    KeyCode::Char('j') | KeyCode::Down => {
                        // Enter row mode starting at the top of the visible area
                        let pr = &mut self.nav.clip_view.piano_roll;
                        pr.cursor_note = pr.view_top();
                        pr.enter_row();
                        dbg::user(&format!("piano roll: → row at note {}", pr.cursor_note));
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        let pr = &mut self.nav.clip_view.piano_roll;
                        pr.cursor_note = pr.view_top();
                        pr.enter_row();
                        dbg::user(&format!("piano roll: → row at note {}", pr.cursor_note));
                    }
                    _ => {}
                }
            }

            // Row selected (Right Left Trick on single note):
            //   h/l = adjust LEFT edge of this note
            //   H/L = adjust RIGHT edge of this note
            //   j/k = move to next/prev note in column
            //   Esc = back to Column (column-level control restored)
            PianoRollFocus::Row => {
                let shift = key.modifiers.contains(KeyModifiers::SHIFT);
                let step = self.nav.clip_view.piano_roll.grid
                    .step_ticks(phosphor_core::transport::Transport::PPQ);
                match key.code {
                    KeyCode::Esc => {
                        dbg::user("piano roll: Esc → column mode");
                        self.nav.clip_view.piano_roll.escape();
                    }
                    KeyCode::Char('h') | KeyCode::Left if !shift => {
                        self.adjust_note_edge(col, cursor_note, -step, false);
                        self.send_clip_update();
                        dbg::user("piano roll: note left edge \u{2190}");
                    }
                    KeyCode::Char('l') | KeyCode::Right if !shift => {
                        self.adjust_note_edge(col, cursor_note, step, false);
                        self.send_clip_update();
                        dbg::user("piano roll: note left edge \u{2192}");
                    }
                    KeyCode::Char('H') | KeyCode::Char('h') | KeyCode::Left => {
                        self.adjust_note_edge(col, cursor_note, -step, true);
                        self.send_clip_update();
                        dbg::user("piano roll: note right edge \u{2190}");
                    }
                    KeyCode::Char('L') | KeyCode::Char('l') | KeyCode::Right => {
                        self.adjust_note_edge(col, cursor_note, step, true);
                        self.send_clip_update();
                        dbg::user("piano roll: note right edge \u{2192}");
                    }
                    KeyCode::Char('j') | KeyCode::Down => {
                        self.nav.clip_view.piano_roll.move_down();
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        self.nav.clip_view.piano_roll.move_up();
                    }
                    KeyCode::Char('n') => {
                        self.draw_note(col, cursor_note);
                        self.send_clip_update();
                        dbg::user(&format!("piano roll: draw note {} at col {}", cursor_note, col + 1));
                    }
                    _ => {}
                }
            }
        }
    }
}
