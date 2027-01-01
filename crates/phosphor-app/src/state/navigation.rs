//! NavState methods: navigation.

use super::*;

impl NavState {

    // ── Space menu ──

    /// Toggle the space menu open/closed.
    pub fn toggle_space_menu(&mut self) {
        self.space_menu.toggle();
    }

    /// Handle a key press while the space menu is open.
    /// Returns a SpaceAction if an action should be performed.
    pub fn space_menu_handle(&mut self, ch: char) -> Option<SpaceAction> {
        self.space_menu.open = false;
        match ch {
            // A pane of the song's screen is reached by leaving the
            // playground over it.
            '1' => { self.leave_rooms(); self.focus_pane(Pane::Transport); None }
            '2' => { self.leave_rooms(); self.focus_pane(Pane::Tracks); None }
            '3' => Some(SpaceAction::FocusClipView),
            '4' => Some(SpaceAction::Mixer),
            // Space Space: the transport key every DAW has.
            'p' | ' ' => Some(SpaceAction::PlayPause),
            '0' => Some(SpaceAction::Stop),
            'r' => Some(SpaceAction::ToggleRecord),
            'K' => Some(SpaceAction::KeepPlayed),
            'l' => Some(SpaceAction::ToggleLoop),
            'm' => Some(SpaceAction::ToggleMetronome),
            // Count-in, a capital as K and M are: c is the MIDI map.
            'C' => Some(SpaceAction::CountIn),
            // The punch's edge, a bar standing at the brace.
            '|' => Some(SpaceAction::Punch),
            '!' => Some(SpaceAction::Panic),
            'a' => Some(SpaceAction::AddInstrument),
            's' => Some(SpaceAction::Save),
            'o' => Some(SpaceAction::Open),
            'i' => Some(SpaceAction::Import),
            'd' => Some(SpaceAction::Delete),
            'e' => Some(SpaceAction::EditMode),
            'q' => Some(SpaceAction::Quantize),
            ';' => Some(SpaceAction::Groove),
            // The quote Strudel writes its patterns in.
            '"' => Some(SpaceAction::Pattern),
            'w' => Some(SpaceAction::Presets),
            // A capital, as K and M are: f is the practice room.
            'F' => Some(SpaceAction::Favourites),
            // A capital, as F is: l is the loop. The library is where every
            // sound is, as Live and Bitwig call theirs.
            'L' => Some(SpaceAction::Library),
            'f' => Some(SpaceAction::Fingers),
            'x' => Some(SpaceAction::Playground),
            'c' => Some(SpaceAction::MidiMap),
            'b' => Some(SpaceAction::Export),
            'g' => Some(SpaceAction::AudioSetup),
            't' => Some(SpaceAction::Ruler),
            'u' => Some(SpaceAction::Versions),
            'z' => Some(SpaceAction::UndoHistory),
            'v' => Some(SpaceAction::CycleTheme),
            // A capital, as K is: m is the metronome.
            'M' => Some(SpaceAction::ToggleMouse),
            // The lanes' own keys, the same after Space.
            '#' => Some(SpaceAction::ToggleSnap),
            '`' => Some(SpaceAction::LaneGrid),
            '?' => Some(SpaceAction::ContextMenu),
            'R' => Some(SpaceAction::ReenableAutomation),
            // Beside R, as Ableton puts the two buttons side by side.
            'A' => Some(SpaceAction::WriteAutomation),
            'W' => Some(SpaceAction::WriteMode),
            '=' => Some(SpaceAction::Scope),
            '*' => Some(SpaceAction::Motion),
            'h' => {
                self.space_menu.open = true;
                self.space_menu.section = SpaceMenuSection::Help;
                self.space_menu.cursor = 0;
                None
            }
            _ => None,
        }
    }

    /// Run row `row` of [`SPACE_ACTIONS`], as its letter would.
    fn run_space_row(&mut self, row: usize) -> Option<SpaceAction> {
        // A row run from a search puts the search away: `help`, which keeps
        // the menu open on its topics, would otherwise leave it searching.
        self.space_menu.search = None;
        if let Some((key, _, _)) = SPACE_ACTIONS.get(row) {
            if *key == KEYS_ROW {
                self.space_menu.open = false;
                return Some(SpaceAction::ComputerKeys);
            }
            // Bounce has no Space letter (see `BOUNCE_ROW`): Enter on its
            // row is its only way in from here.
            if *key == BOUNCE_ROW {
                self.space_menu.open = false;
                return Some(SpaceAction::Bounce);
            }
            if *key == CHOP_ROW {
                self.space_menu.open = false;
                return Some(SpaceAction::AutoChop);
            }
            if let Some(ch) = space_key(key).chars().next() {
                return self.space_menu_handle(ch);
            }
        }
        self.space_menu.open = false;
        None
    }

    /// Back to the song's screen from whichever room covers it: the
    /// playground, the mixer.
    pub fn leave_rooms(&mut self) {
        self.leave_playground();
        self.mixer.open = false;
        self.mixer.held = false;
    }

    // ── Pane focus ──

    pub fn focus_pane(&mut self, pane: Pane) {
        if self.focused_pane == Pane::Tracks { self.track_selected = false; self.element_locked = false; }
        self.focused_pane = pane;
        tracing::debug!("focused pane: {:?}", pane);
    }


    /// Tab: the next pane on the screen. A clip view that is not drawn —
    /// a send bus, the master — is passed over, or the keys would land in
    /// a piano roll nobody can see.
    pub fn focus_next_pane(&mut self) {
        self.focus_pane(self.step_pane(Pane::next));
    }

    /// Shift+Tab: the pane before, by the same rule.
    pub fn focus_prev_pane(&mut self) {
        self.focus_pane(self.step_pane(Pane::prev));
    }

    fn step_pane(&self, step: fn(Pane) -> Pane) -> Pane {
        let pane = step(self.focused_pane);
        // The scope stands where the clip view was drawn: its keys are
        // passed over with it.
        if pane == Pane::ClipView && (!self.clip_view_visible || self.scope_open()) { step(pane) } else { pane }
    }

    // ── Navigation ──


    // ── Navigation ──

    pub fn move_up(&mut self) {
        if self.instrument_modal.open { self.step_add_browser(-1); return; }
        if self.space_menu.open { self.space_menu.move_up(); return; }
        if self.fx_menu.open { self.fx_menu.move_up(); return; }
        match self.focused_pane {
            Pane::Transport => {} // no vertical nav in transport
            Pane::Tracks if !self.track_selected => {
                // Over the rows the pane shows: a folded group's tracks
                // are passed over.
                self.track_anchor = None;
                if let Some(up) = self.prev_shown(self.track_cursor) {
                    self.track_cursor = up;
                    self.keep_cursor_in_view();
                    self.clip_view_follows_cursor();
                }
            }
            Pane::Tracks => {
                if let Some(up) = self.prev_shown(self.track_cursor) {
                    self.select_row(up);
                }
            }
            Pane::ClipView => {
                match self.clip_view.focus {
                    // The instrument tab walks the instrument's own controls,
                    // on the same cursor the narrow panel on the left uses:
                    // two views of one panel, so moving in either is moving
                    // in both.
                    ClipViewFocus::PianoRoll if self.clip_view.clip_tab == ClipTab::InstConfig => {
                        self.step_panel_cursor(false);
                    }
                    ClipViewFocus::PianoRoll if self.clip_view.clip_tab == ClipTab::Settings => {
                        if self.clip_view.piano_roll.settings_cursor > 0 {
                            self.clip_view.piano_roll.settings_cursor -= 1;
                        }
                    }
                    ClipViewFocus::PianoRoll => self.clip_view.piano_roll.move_up(),
                    ClipViewFocus::FxPanel => {
                        if self.synth_column_is_index() {
                            self.jump_section(-1);
                        } else if self.clip_view.fx_panel_tab == FxPanelTab::Synth {
                            self.step_panel_cursor(false);
                        } else if self.clip_view.fx_cursor > 0 {
                            self.clip_view.fx_cursor -= 1;
                        }
                    }
                }
            }
        }
    }


    pub fn move_down(&mut self) {
        if self.instrument_modal.open { self.step_add_browser(1); return; }
        if self.space_menu.open { self.space_menu.move_down(); return; }
        if self.fx_menu.open { self.fx_menu.move_down(); return; }
        match self.focused_pane {
            Pane::Transport => {}
            Pane::Tracks if !self.track_selected => {
                self.track_anchor = None;
                if let Some(down) = self.next_shown(self.track_cursor) {
                    self.track_cursor = down;
                    self.keep_cursor_in_view();
                    self.clip_view_follows_cursor();
                }
            }
            Pane::Tracks => {
                if let Some(down) = self.next_shown(self.track_cursor) {
                    self.select_row(down);
                }
            }
            Pane::ClipView => {
                match self.clip_view.focus {
                    // The panel's own length, which in source mode is the
                    // borrowed instrument's and not the sampler's two —
                    // see `NavState::panel`.
                    ClipViewFocus::PianoRoll if self.clip_view.clip_tab == ClipTab::InstConfig => {
                        self.step_panel_cursor(true);
                    }
                    ClipViewFocus::PianoRoll if self.clip_view.clip_tab == ClipTab::Settings => {
                        const SETTINGS_COUNT: usize = 5; // grid, snap, velocity, rec quantize, follow
                        if self.clip_view.piano_roll.settings_cursor + 1 < SETTINGS_COUNT {
                            self.clip_view.piano_roll.settings_cursor += 1;
                        }
                    }
                    ClipViewFocus::PianoRoll => self.clip_view.piano_roll.move_down(),
                    ClipViewFocus::FxPanel => {
                        if self.synth_column_is_index() {
                            self.jump_section(1);
                        } else if self.clip_view.fx_panel_tab == FxPanelTab::Synth {
                            self.step_panel_cursor(true);
                        } else {
                            let max = self.active_fx_chain_len();
                            if self.clip_view.fx_cursor + 1 < max {
                                self.clip_view.fx_cursor += 1;
                            }
                        }
                    }
                }
            }
        }
    }


    /// The cursor along the row to the next cell the strip has, the way
    /// `onward` goes — past an input on an instrument, a solo on a return
    /// (see [`TrackState::has_cell`]).
    fn step_cell(&mut self, onward: impl Fn(TrackElement) -> TrackElement) {
        // `+n` is only a cell while the track sends past B.
        let skip_more = self.more_sends(self.track_cursor) == 0;
        let onward = |at| match onward(at) {
            TrackElement::MoreSends if skip_more => onward(TrackElement::MoreSends),
            next => next,
        };
        if let Some(track) = self.tracks.get(self.track_cursor) {
            self.track_element = super::strip_cells::next_cell(track, self.track_element, onward);
        }
    }

    /// j/k on a selected row: the row `index`, selected on the same cell —
    /// down a column, as a mixer's strips and an arrangement's headers go
    /// — or the nearest cell to its left that the row has. On a clip, the
    /// clip of the new row at the same time, else the nearest one by its
    /// start; a row of no clips is selected on its name.
    fn select_row(&mut self, index: usize) {
        let element = match self.track_element {
            TrackElement::Clip(at) => {
                let tick = self.current_track().and_then(|t| t.clips.get(at)).map_or(0, |c| c.start_tick);
                let clips = self.tracks.get(index).map_or(&[][..], |t| &t.clips[..]);
                let under = clips.iter().position(|c| (c.start_tick..c.start_tick + c.length_ticks).contains(&tick));
                let nearest = || (0..clips.len()).min_by_key(|&i| (clips[i].start_tick - tick).abs());
                under.or_else(nearest).map_or(TrackElement::Label, TrackElement::Clip)
            }
            other => other,
        };
        self.track_anchor = None;
        self.track_cursor = index;
        self.track_element = element;
        let has = match element {
            TrackElement::Clip(_) => true,
            TrackElement::MoreSends => self.more_sends(index) > 0,
            cell => self.tracks.get(index).is_some_and(|t| t.has_cell(cell)),
        };
        if !has {
            self.step_cell(TrackElement::move_left);
        }
        self.keep_cursor_in_view();
        match self.track_element {
            TrackElement::Clip(idx) => self.open_clip_view(index, idx),
            _ => self.show_current_track_controls(),
        }
    }

    pub fn move_left(&mut self) {
        if self.focused_pane == Pane::Tracks && self.track_selected {
            self.step_cell(TrackElement::move_left);
            // Keep clip view in sync when navigating between clips
            if let TrackElement::Clip(idx) = self.track_element {
                self.open_clip_view(self.track_cursor, idx);
            }
        } else if self.focused_pane == Pane::ClipView {
            match self.clip_view.focus {
                ClipViewFocus::PianoRoll if self.clip_view.clip_tab == ClipTab::InstConfig => {
                    self.adjust_synth_param(-super::params::PANEL_STEP);
                }
                ClipViewFocus::PianoRoll if self.clip_view.clip_tab == ClipTab::Settings => {
                    // h = adjust setting left (prev grid, toggle snap, decrease velocity)
                    self.adjust_setting(-1);
                }
                ClipViewFocus::PianoRoll => {
                    self.clip_view.focus = ClipViewFocus::FxPanel;
                }
                // The index has nothing to its left.
                ClipViewFocus::FxPanel if self.synth_column_is_index() => {}
                ClipViewFocus::FxPanel if self.clip_view.fx_panel_tab == FxPanelTab::Synth => {
                    // h = decrease parameter value
                    self.adjust_synth_param(-super::params::PANEL_STEP);
                }
                _ => {}
            }
        }
    }


    pub fn move_right(&mut self) {
        if self.focused_pane == Pane::Tracks && self.track_selected {
            let num_clips = self.current_track().map(|t| t.clips.len()).unwrap_or(0);
            self.step_cell(|e| e.move_right(num_clips));
            // Keep clip view in sync when navigating between clips
            if let TrackElement::Clip(idx) = self.track_element {
                self.open_clip_view(self.track_cursor, idx);
            }
        } else if self.focused_pane == Pane::ClipView {
            match self.clip_view.focus {
                ClipViewFocus::PianoRoll if self.clip_view.clip_tab == ClipTab::InstConfig => {
                    self.adjust_synth_param(super::params::PANEL_STEP);
                }
                ClipViewFocus::PianoRoll if self.clip_view.clip_tab == ClipTab::Settings => {
                    // l = adjust setting right (next grid, toggle snap, increase velocity)
                    self.adjust_setting(1);
                }
                // From the index, `l` goes into the panel it indexes.
                ClipViewFocus::FxPanel if self.synth_column_is_index() => {
                    self.clip_view.focus = ClipViewFocus::PianoRoll;
                }
                ClipViewFocus::FxPanel if self.clip_view.fx_panel_tab == FxPanelTab::Synth => {
                    // l = increase parameter value
                    self.adjust_synth_param(super::params::PANEL_STEP);
                }
                ClipViewFocus::FxPanel => {
                    self.clip_view.focus = ClipViewFocus::PianoRoll;
                }
                _ => {}
            }
        }
    }

    /// Adjust the currently selected setting in the Settings tab.
    pub fn adjust_setting(&mut self, direction: i32) {
        match self.clip_view.piano_roll.settings_cursor {
            0 => {
                // Grid resolution
                if direction > 0 {
                    self.clip_view.piano_roll.grid = self.clip_view.piano_roll.grid.next();
                } else {
                    self.clip_view.piano_roll.grid = self.clip_view.piano_roll.grid.prev();
                }
                self.clip_view.piano_roll.update_column_count();
            }
            1 => {
                // Snap on/off
                self.clip_view.piano_roll.snap_enabled = !self.clip_view.piano_roll.snap_enabled;
            }
            2 => {
                // Default velocity
                let v = self.clip_view.piano_roll.default_velocity as i32 + direction * 5;
                self.clip_view.piano_roll.default_velocity = v.clamp(1, 127) as u8;
            }
            3 => {
                // Record quantize: off, and the three grids a take is worth
                // snapping to. Off by default — what was played is what
                // lands, until the player asks the grid to catch it.
                let order = [
                    None,
                    Some(GridResolution::ThirtySecond),
                    Some(GridResolution::Sixteenth),
                    Some(GridResolution::Eighth),
                ];
                let cur = order
                    .iter()
                    .position(|&g| g == self.clip_view.piano_roll.record_quantize)
                    .unwrap_or(0) as i32;
                let next = (cur + direction).rem_euclid(order.len() as i32) as usize;
                self.clip_view.piano_roll.record_quantize = order[next];
            }
            4 => {
                // Following the playhead: the roll turns its pages with it
                // while the song plays. On by default, as in every DAW.
                let pr = &mut self.clip_view.piano_roll;
                pr.follow = !pr.follow;
                pr.follow_paused = false;
            }
            _ => {}
        }
    }

    pub fn enter(&mut self) -> Option<SpaceAction> {
        // Space menu open → select item via space_menu_handle using the key from cursor position
        if self.space_menu.open {
            // A search runs the action it found, or opens the card that
            // explains the key it found.
            if self.space_menu.search.is_some() {
                return match self.space_menu.hit() {
                    Some(SpaceHit::Action(row)) => self.run_space_row(row),
                    Some(SpaceHit::Key { topic, line }) => {
                        self.space_menu.open_key(topic, line);
                        None
                    }
                    None => None,
                };
            }
            match self.space_menu.section {
                SpaceMenuSection::Actions => return self.run_space_row(self.space_menu.cursor),
                SpaceMenuSection::Help => {
                    // Enter reads the topic. It used to resolve a row by
                    // looking up the shortcut printed on it, and a help
                    // topic has no shortcut, so this arm was where Enter
                    // went to do nothing. The tour's row starts the tour
                    // instead: its card only says how, and Space, h,
                    // Enter is the way back to it.
                    if HELP_TOPICS.get(self.space_menu.cursor).is_some_and(|t| t.title == TOUR_TOPIC) {
                        self.space_menu.open = false;
                        return Some(SpaceAction::Tour);
                    }
                    self.space_menu.open_topic();
                    return None;
                }
            }
        }
        // The FX menu is the front end's to answer: choosing an effect
        // builds one and hands it to the audio thread, and that is a command
        // to send rather than a field to set. See `NavState::fx_menu_select`,
        // whose result the caller has to do something with — which is why
        // this cannot quietly call it and throw the answer away.
        if self.fx_menu.open {
            return None;
        }

        match self.focused_pane {
            Pane::Transport => {} // transport elements handled by app
            Pane::Tracks => {
                if !self.track_selected {
                    self.track_selected = true;
                    self.track_element = TrackElement::Label;
                    self.show_current_track_controls();
                } else {
                    self.activate_element();
                }
            }
            Pane::ClipView => {}
        }
        None
    }


    pub fn escape(&mut self) {
        if self.instrument_modal.open {
            // Out of the patches first, then the search, then the browser
            // — which remembers where it was.
            if self.instrument_modal.column == super::add_browser::Column::Patches {
                self.instrument_modal.left();
            } else if self.instrument_modal.filter.is_some() {
                self.instrument_modal.clear_filter();
            } else {
                self.instrument_modal.close();
            }
            return;
        }
        if self.space_menu.open {
            // Out of the card first, then out of the menu.
            if !self.space_menu.close_topic() {
                self.space_menu.open = false;
            }
            return;
        }
        if self.fx_menu.open {
            // Out of the search first, then the browser — which remembers
            // where it was.
            if self.fx_menu.filter.is_some() {
                self.fx_menu.clear_filter();
            } else {
                self.fx_menu.close();
            }
            return;
        }
        match self.focused_pane {
            Pane::Transport => {} // no escape action in transport
            Pane::Tracks => {
                if self.element_locked {
                    // Release the locked element — back to element navigation
                    self.element_locked = false;
                } else if self.track_selected {
                    self.track_selected = false;
                    self.element_locked = false;
                    self.track_element = TrackElement::Label;
                    self.clip_view_visible = false;
                    self.clip_view_target = None;
                }
            }
            Pane::ClipView => self.focus_pane(Pane::Tracks),
        }
    }

    /// Cycle tabs in the clip view (FX panel or piano roll side).
    /// Cycle through ALL tabs in buffer 3: trk fx → synth → inst config → piano → auto → trk fx...
    pub fn cycle_tab(&mut self) {
        if self.focused_pane != Pane::ClipView { return; }

        // The step grid is only a tab on a track that has one. Everywhere else
        // the cycle steps straight over it, so no key can land on a view with
        // nothing behind it.
        let has_sequencer = self.current_track().is_some_and(|t| t.sequencer.is_some());
        // The pad map is a tab on the same terms, and on the same track
        // never both: a sampler's own editor and a step grid's are the two
        // instruments that have one.
        let has_pads = self.current_track().is_some_and(|t| t.sampler.is_some());

        match (self.clip_view.focus, self.clip_view.fx_panel_tab, self.clip_view.clip_tab) {
            // A strip with no clips has its rack, the effect open from it,
            // and its own page.
            (ClipViewFocus::FxPanel, _, _) if self.strip_view() => {
                let open = self.clip_view.fx.slot.is_some() || self.clip_view.fx.midi_slot.is_some();
                self.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
                self.clip_view.focus = ClipViewFocus::PianoRoll;
                self.clip_view.clip_tab = if open { ClipTab::Fx } else { ClipTab::Strip };
            }
            (ClipViewFocus::PianoRoll, _, ClipTab::Strip) => {
                self.clip_view.focus = ClipViewFocus::FxPanel;
            }
            // FX panel: trk fx → synth
            (ClipViewFocus::FxPanel, FxPanelTab::TrackFx, _) => {
                self.clip_view.fx_panel_tab = FxPanelTab::Synth;
            }
            // FX panel: synth → the step grid, or past it to inst config.
            //
            // The grid sits directly after the child's own panel because that
            // is the pair a sequencer track is worked on: the sound and the
            // pattern driving it, one Tab apart.
            (ClipViewFocus::FxPanel, FxPanelTab::Synth, _) => {
                self.clip_view.focus = ClipViewFocus::PianoRoll;
                if has_sequencer {
                    self.clip_view.clip_tab = ClipTab::Sequencer;
                    self.clip_view.sequencer.focus_band(SeqBand::Grid);
                } else if has_pads {
                    self.clip_view.clip_tab = ClipTab::Pads;
                    self.clip_view.sampler.focus();
                } else {
                    self.clip_view.clip_tab = ClipTab::InstConfig;
                }
            }
            // An effect panel → back to the chain it came from, because
            // that is where its Esc goes too and Tab should not be a
            // different way out of the same room.
            (ClipViewFocus::PianoRoll, _, ClipTab::Fx) => {
                self.clip_view.fx.close();
                self.clip_view.focus = ClipViewFocus::FxPanel;
                self.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
                if self.strip_view() {
                    self.clip_view.clip_tab = ClipTab::Strip;
                }
            }
            // Step grid or pad map → inst config
            (ClipViewFocus::PianoRoll, _, ClipTab::Sequencer | ClipTab::Pads) => {
                self.clip_view.clip_tab = ClipTab::InstConfig;
            }
            // Inst config → piano roll
            (ClipViewFocus::PianoRoll, _, ClipTab::InstConfig) => {
                self.clip_view.clip_tab = ClipTab::PianoRoll;
                self.clip_view.piano_roll.focus = PianoRollFocus::Navigation;
                self.clip_view.piano_roll.column = 0;
            }
            // Piano roll: piano → auto
            (ClipViewFocus::PianoRoll, _, ClipTab::PianoRoll) => {
                self.clip_view.clip_tab = ClipTab::Settings;
            }
            // Piano roll: auto → back to trk fx. The right side goes back to
            // the track's own view as well: left on the settings it would
            // sit beside the chain with no tab lit to say whose it is.
            (ClipViewFocus::PianoRoll, _, ClipTab::Settings) => {
                self.clip_view.focus = ClipViewFocus::FxPanel;
                self.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
                self.clip_view.fx_cursor = 0;
                self.clip_view.clip_tab = if has_sequencer {
                    ClipTab::Sequencer
                } else if has_pads {
                    ClipTab::Pads
                } else {
                    ClipTab::PianoRoll
                };
            }
        }
    }

    /// A tab the cursor's track has not got cannot stay open behind it:
    /// walking from a sampler to a synth, or opening a song whose last
    /// track made was a sampler, would leave the pad map showing with
    /// nothing on it and the mode tag still saying PADS. Such a tab falls
    /// back to the instrument's panel, which every track has.
    /// The clip view, while it is up, onto the track the cursor has moved
    /// to: its tabs, its instrument panel and the keys all speak for the
    /// cursor's track, so the clip it shows has to be that track's too — a
    /// roll still showing the last track under another track's tabs is two
    /// tracks on one screen. Only the clip shown moves: the keys stay in the
    /// tracks pane.
    fn clip_view_follows_cursor(&mut self) {
        if !self.clip_view_visible || self.clip_view_target.is_some_and(|(t, _)| t == self.track_cursor) {
            return;
        }
        self.clip_view_target = self
            .tracks
            .get(self.track_cursor)
            .filter(|t| t.is_live() && !t.clips.is_empty())
            .map(|_| (self.track_cursor, 0));
        self.fit_clip_tab();
    }

    pub fn fit_clip_tab(&mut self) {
        let Some(track) = self.tracks.get(self.track_cursor) else { return };
        // A strip with no clips has its own page and an effect's, and a
        // track never has the strip page.
        let strip = super::strip_panel::is_strip(track);
        let fits = match self.clip_view.clip_tab {
            ClipTab::Pads => track.sampler.is_some(),
            ClipTab::Sequencer => track.sequencer.is_some(),
            ClipTab::Strip => strip,
            ClipTab::Fx => true,
            _ => !strip,
        };
        if !fits {
            self.clip_view.clip_tab = if strip { ClipTab::Strip } else { ClipTab::InstConfig };
        }
    }

}
