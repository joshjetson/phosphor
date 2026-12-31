//! NavState methods: params.
//!
//! # Whose panel the clip view is showing
//!
//! Normally the track under the cursor: its instrument, its `synth_params`.
//! While source mode has that track's plugin slot on loan, the slot holds
//! the instrument a pad is being recorded from, and the panel has to show
//! *that* — see [`crate::sampler::capture::SourceMode`] and the front end's
//! `sampler_source`. Every route into the panel asks [`NavState::panel`]
//! rather than reaching for `synth_params`, because a panel that draws one
//! instrument and edits another is a mislabeled control: turning the
//! sampler's `level` over a borrowed slot sent `SetParameter(0)` to the
//! synth, which on most instruments is the patch selector.

use super::*;

/// One press of `h`/`l` on an instrument panel, in knob travel.
pub const PANEL_STEP: f32 = 0.05;
/// A stride, `H`/`L`: a quarter of the travel, five presses.
pub const PANEL_STRIDE: f32 = 0.25;
/// A stride along a selector: ten waves, ten destinations. A program
/// control strides by bank instead — see `crate::program_bank`.
const SELECTOR_STRIDE: usize = 10;

/// What the instrument panel is pointed at: an instrument, and the block of
/// values the controls draw and edit.
///
/// A borrow rather than a copy — the block is up to eighty-four floats and
/// the renderer reads it every frame.
pub struct PanelView<'a> {
    pub instrument: InstrumentType,
    pub params: &'a [f32],
    /// The live plugin behind the panel, when the instrument is a plugin
    /// loaded here — what its values are read in the plugin's own words from.
    pub plugin: Option<u64>,
}

/// The instrument whose knobs a track's panel is, when it has knobs. A
/// Dream Synth has none to turn: its controls are worked out from its
/// patch (see [`crate::dream`]), and a knob turned on them would play a
/// sound the song's copy does not hold. Its panel is its own.
fn knob_panel(track: &TrackState) -> Option<InstrumentType> {
    track.instrument_type.filter(|i| *i != InstrumentType::Dream)
}

impl NavState {

    // ── Whose panel ──

    /// The source mode borrowing the cursor track's plugin slot, if one is.
    ///
    /// Filtered by the cursor: a mode running on another track has no say
    /// over what this one's panel draws.
    #[must_use]
    pub fn panel_source(&self) -> Option<&crate::sampler::capture::SourceMode> {
        self.sampler_source.as_deref().filter(|mode| mode.track_idx == self.track_cursor)
    }

    /// The instrument and values the `[inst]` tab and the narrow strip draw.
    ///
    /// `None` on a track with no instrument at all, which is every bus.
    #[must_use]
    pub fn panel(&self) -> Option<PanelView<'_>> {
        if let Some(mode) = self.panel_source() {
            return Some(PanelView { instrument: mode.instrument, params: &mode.params, plugin: None });
        }
        let track = self.tracks.get(self.track_cursor)?;
        let plugin = track.plugin.as_ref().and_then(|p| p.live);
        Some(PanelView { instrument: knob_panel(track)?, params: &track.synth_params, plugin })
    }

    /// Whether the instrument's panel has the keys — either view of it, the
    /// strip on the left or the `[inst]` tab.
    #[must_use]
    pub fn panel_has_keys(&self) -> bool {
        let view = &self.clip_view;
        self.focused_pane == Pane::ClipView
            && match view.focus {
                // Beside the [inst] tab the column is the sections' index,
                // whose rows are places to go rather than controls.
                ClipViewFocus::FxPanel => view.fx_panel_tab == FxPanelTab::Synth && !self.synth_column_is_index(),
                ClipViewFocus::PianoRoll => view.clip_tab == ClipTab::InstConfig && !view.piano_roll.edit_mode,
            }
    }

    /// How many controls the panel has. Zero when there is no panel.
    #[must_use]
    pub fn panel_len(&self) -> usize {
        self.panel().map_or(0, |view| view.params.len())
    }

    /// The same block, to write into.
    fn panel_mut(&mut self) -> Option<(InstrumentType, &mut Vec<f32>)> {
        if self.panel_source().is_some() {
            let mode = self.sampler_source.as_deref_mut()?;
            return Some((mode.instrument, &mut mode.params));
        }
        let track = self.tracks.get_mut(self.track_cursor)?;
        Some((knob_panel(track)?, &mut track.synth_params))
    }

    /// Put the panel cursor back inside the panel.
    ///
    /// Called whenever the panel changes under it — source mode starting on
    /// a two-knob sampler and handing over an eighty-four control DX7, and
    /// the same swap back on the way out. A cursor left at forty over a
    /// panel of two is a highlight nobody can see and a `k` that has to be
    /// pressed thirty-eight times before anything moves.
    pub fn clamp_panel_cursor(&mut self) {
        let last = self.panel_len().saturating_sub(1);
        if self.clip_view.synth_param_cursor > last {
            self.clip_view.synth_param_cursor = last;
        }
        self.clip_view.on_bank &= self.bank_row_here() == Some(self.clip_view.synth_param_cursor);
    }

    /// Adjust the currently selected synth parameter by delta.
    /// Returns the (mixer_id, param_index, new_value) if changed, for sending to audio.
    ///
    /// Every route to an instrument's controls comes through here — the
    /// narrow strip, the `[inst]` tab, the test actions — so this is also
    /// where the edit lands on the undo stack. Coalesced per panel: a sweep
    /// is one step, and a patch flick through six programs undoes back to
    /// the one the player started from in one press.
    pub fn adjust_synth_param(&mut self, delta: f32) -> Option<(usize, usize, f32)> {
        self.turn_synth_param(delta, false)
    }

    /// [`Self::adjust_synth_param`], or with `coarse` the stride key's
    /// turn, which on a program control is the bank's.
    fn turn_synth_param(&mut self, delta: f32, coarse: bool) -> Option<(usize, usize, f32)> {
        // Source mode's panel is not the track's. It is the mode's working
        // copy of the instrument in the borrowed slot, and it reaches the
        // undo stack in one step when it is written back to the pad it
        // belongs to — see `App::commit_source_panel`. Checkpointing here
        // would photograph the sampler's two globals, which this key does not
        // touch, and commit nothing.
        if self.panel_source().is_some() {
            return self.adjust_synth_param_inner(delta, coarse);
        }
        let track_idx = self.track_cursor;
        let param = self.clip_view.synth_param_cursor;
        let before = self.undo_checkpoint(self.panel_undo_scope(track_idx, Some(param)));
        let kit = self.rows_kit(track_idx);
        let result = self.adjust_synth_param_inner(delta, coarse);
        self.follow_kit_rows(track_idx, kit);
        self.commit_undo_coalesced(
            before,
            "adjust instrument",
            undo::UndoGesture::SynthPanel { track_idx },
        );
        result
    }

    /// A stride of the control under the cursor: a quarter of a knob's
    /// travel, ten places along a selector — ten waves — or, on a program
    /// control, the next bank on the same program number (see
    /// [`crate::program_bank`]). The capital of the turning key, `H`/`L`.
    /// One undo step like any sweep, since it is the same gesture.
    pub fn stride_synth_param(&mut self, up: bool) -> Option<(usize, usize, f32)> {
        let (instrument, index) = (self.panel()?.instrument, self.clip_view.synth_param_cursor);
        let sign = if up { 1.0 } else { -1.0 };
        if crate::program_bank::turn(instrument, index, up, true).is_some() {
            return self.turn_synth_param(sign * PANEL_STEP, true);
        }
        if crate::discrete::is_discrete(instrument, index) {
            let mut last = None;
            for _ in 0..SELECTOR_STRIDE {
                last = self.adjust_synth_param(sign * PANEL_STEP).or(last);
            }
            last
        } else {
            self.adjust_synth_param(sign * PANEL_STRIDE)
        }
    }

    /// Set control `param` of the panel to the knob position `value` (0-1):
    /// a learned knob on a controller, turned. The undo is the keys' — the
    /// same scope, coalesced as the same gesture — so a sweep on the
    /// controller is one press of `u` exactly as a sweep of `l` is.
    ///
    /// A selector is set by the knob position of the choice the caller has
    /// picked ([`crate::discrete::knob_at`]), and carries its whole panel
    /// with it as stepping one does.
    pub fn set_synth_param(&mut self, param: usize, value: f32) -> Option<(usize, usize, f32)> {
        if self.panel_source().is_some() {
            return self.set_synth_param_inner(param, value);
        }
        let track_idx = self.track_cursor;
        let before = self.undo_checkpoint(self.panel_undo_scope(track_idx, Some(param)));
        let kit = self.rows_kit(track_idx);
        let result = self.set_synth_param_inner(param, value);
        self.follow_kit_rows(track_idx, kit);
        self.commit_undo_coalesced(
            before,
            "adjust instrument",
            undo::UndoGesture::SynthPanel { track_idx },
        );
        result
    }

    /// Step control `param` by `delta`, as the keys would with the cursor on
    /// it — a relative encoder turned. The cursor is left where it was: the
    /// player is pointing at something else, and a knob turned on the desk
    /// should not move what the screen is pointing at.
    pub fn nudge_synth_param(&mut self, param: usize, delta: f32) -> Option<(usize, usize, f32)> {
        let cursor = std::mem::replace(&mut self.clip_view.synth_param_cursor, param);
        let result = self.adjust_synth_param(delta);
        self.clip_view.synth_param_cursor = cursor;
        result
    }

    /// A new patch on the track's own panel drops the wavetable synth's own
    /// tables: they belonged to the patch being left, and a patch playing a
    /// table its name does not describe is a sound nobody chose — Serum and
    /// Vital replace the whole oscillator on a preset too. Done inside the
    /// step the patch change makes (its slice holds the tables), so one `u`
    /// brings back the old patch and its tables together. A sampler slot's
    /// borrowed panel has no tables of its own and is left alone.
    ///
    /// A patch recalled is no hand on a knob either: the track's lanes
    /// forget what they saw, so the controls the patch moved stay theirs,
    /// as in Ableton (see `envelope::follow`).
    ///
    /// And the panel is no longer the user preset it was loaded from: it
    /// reads as the factory patch it is now on, and `W` asks for a name.
    fn patch_recalled(&mut self, instrument: InstrumentType) {
        if self.panel_source().is_none() {
            self.recall_patch_on(self.track_cursor, instrument);
        } else if let Some(track) = self.tracks.get_mut(self.track_cursor) {
            track.automation.forget_seen();
        }
    }

    /// What a factory patch recalled onto track `track_idx`'s own panel
    /// does to the track beyond its knobs: the lanes let the patch's
    /// controls be, the preset's name goes, and a wavetable synth's own
    /// tables go with the patch they belonged to.
    pub fn recall_patch_on(&mut self, track_idx: usize, instrument: InstrumentType) {
        let Some(track) = self.tracks.get_mut(track_idx) else { return };
        track.automation.forget_seen();
        track.preset = None;
        if instrument == InstrumentType::Wavetable {
            track.user_tables = Default::default();
        }
    }

    fn set_synth_param_inner(&mut self, param: usize, value: f32) -> Option<(usize, usize, f32)> {
        // A Drum Rack's kit knob set onto a machine puts down the player's
        // own kit, as stepping onto a machine does in `step_user_kit`.
        let puts_kit_down = self.panel_source().is_none()
            && param == phosphor_dsp::drum_rack::P_KIT
            && self.tracks.get(self.track_cursor).is_some_and(|t| t.takes_user_kits());
        let (instrument, params) = self.panel_mut()?;
        if param >= params.len() {
            return None;
        }
        params[param] = value.clamp(0.0, 1.0);
        let reloaded = crate::discrete::reload_panel_for_selector(instrument, params, param);
        // A kit knob set from outside — a learned controller swept across
        // it — lands on LinnDrum where a retired kit's slot is.
        crate::discrete::retire(instrument, params);
        let value = params[param];
        if reloaded {
            self.patch_recalled(instrument);
        }
        let track = self.tracks.get_mut(self.track_cursor)?;
        if puts_kit_down {
            track.kit = None;
        }
        Some((track.mixer_id?, param, value))
    }

    /// The user drum kit the panel's kit knob is showing, when the panel is
    /// a Drum Rack's own and it has stepped past the machines — what the
    /// knob's label reads instead of a machine's name.
    #[must_use]
    pub fn panel_user_kit(&self) -> Option<&std::sync::Arc<crate::kits::UserKit>> {
        if self.panel_source().is_some() {
            return None;
        }
        self.tracks.get(self.track_cursor)?.user_kit()
    }

    /// A step of the kit knob on a Drum Rack's own panel: through the
    /// machines and on into the player's kits.
    ///
    /// `None` when the cursor is not on that knob of that panel, so the
    /// ordinary road takes it. The knob's own position changes only when a
    /// machine is chosen — a user kit leaves it where it was, so the
    /// selector's meaning, and every session that stored it, is untouched.
    /// What the engine needs to hear about a user kit is the front end's
    /// reconcile pass's business, not this one's: undo and session load
    /// change the kit too, and one road for all of them is the road that
    /// cannot be forgotten.
    fn step_user_kit(&mut self, up: bool) -> Option<Option<(usize, usize, f32)>> {
        use phosphor_dsp::drum_rack::{kit_knob, DrumKit, P_KIT};
        if self.panel_source().is_some() || self.clip_view.synth_param_cursor != P_KIT {
            return None;
        }
        let track = self.tracks.get(self.track_cursor)?;
        if !track.takes_user_kits() {
            return None;
        }
        let builtin = DrumKit::from_param(*track.synth_params.get(P_KIT)?).index();
        let choice =
            crate::kits::step(&self.kit_library, builtin, track.user_kit().map(|k| &**k), up);
        let track = &mut self.tracks[self.track_cursor];
        // Another kit is another sound: the preset's name goes with it.
        if choice.is_some() {
            track.preset = None;
        }
        match choice {
            Some(crate::kits::KitChoice::BuiltIn(index)) => {
                track.synth_params[P_KIT] = kit_knob(index);
                track.kit = None;
            }
            Some(crate::kits::KitChoice::User(kit)) => track.kit = Some(kit),
            None => {}
        }
        let value = track.synth_params[P_KIT];
        Some(track.mixer_id.map(|id| (id, P_KIT, value)))
    }

    fn adjust_synth_param_inner(&mut self, delta: f32, coarse: bool) -> Option<(usize, usize, f32)> {
        if let Some(stepped) = self.step_user_kit(delta > 0.0) {
            return stepped;
        }
        let idx = self.clip_view.synth_param_cursor;
        // On the bank row over a program control every turn is a bank's.
        let coarse = coarse || self.on_bank_row();
        let (instrument, params) = self.panel_mut()?;
        if idx >= params.len() {
            return None;
        }
        // A program or bank control steps inside its bank, and loads the
        // program it lands on.
        if crate::program_bank::step(instrument, params, idx, delta > 0.0, coarse) {
            let new_val = params[idx];
            self.patch_recalled(instrument);
            let mixer_id = self.tracks.get(self.track_cursor)?.mixer_id?;
            return Some((mixer_id, idx, new_val));
        }
        // A selector steps by *index* rather than by adding a fraction of the
        // knob's travel: 256 voices, or 56 patches and a three-position range
        // switch, or fifteen kits, are coarse enough that an accumulated
        // rounding error lands on the wrong side of a step boundary, which
        // reads as a keypress that did nothing.
        //
        // Which controls those are is the instrument's own answer — see
        // `crate::discrete`, which is also what the session format stores
        // them through, so the two cannot drift apart.
        let new_val = if crate::discrete::is_discrete(instrument, idx) {
            crate::discrete::step(instrument, idx, params[idx], delta > 0.0)
        } else if let Some(count) = crate::discrete::notches(instrument, idx) {
            // A notched control moves a notch a press, a stride as many as
            // the stride is presses.
            let presses = (delta.abs() / PANEL_STEP).round().max(1.0) as i32;
            crate::discrete::step_notches(params[idx], count, presses * delta.signum() as i32)
        } else {
            (params[idx] + delta).clamp(0.0, 1.0)
        };
        params[idx] = new_val;
        // A preset selector carries the whole panel with it. Which control
        // that is, and what it loads, is `crate::discrete`'s answer for the
        // same reason the stepping above is: the front end's own send has to
        // agree about it or half a patch reaches the audio thread.
        if crate::discrete::reload_panel_for_selector(instrument, params, idx) {
            self.patch_recalled(instrument);
        }

        // The slot the panel is heard through is the cursor track's, source
        // mode or not — that is the whole trick of the mode: the instrument
        // *is* the track.
        let mixer_id = self.tracks.get(self.track_cursor)?.mixer_id?;
        Some((mixer_id, idx, new_val))
    }


    /// Show controls for the currently selected track and route MIDI to it.
    /// For instrument tracks: opens clip view with Synth tab, activates MIDI input.
    /// For a return, the master or a group: its rack (see
    /// [`NavState::open_strip_panel`]), no MIDI.
    /// The live input — a controller, the computer keyboard — goes to the
    /// track under the cursor, and only there: what it plays, and what a
    /// take records on an armed track. The one door for it, so selecting a
    /// track and arming one cannot route the keys two different ways.
    pub fn route_live_input(&mut self) {
        let cursor = self.track_cursor;
        for (index, track) in self.tracks.iter().enumerate() {
            if let Some(ref h) = track.handle {
                let here = index == cursor && track.is_live();
                h.config.midi_active.store(here, std::sync::atomic::Ordering::Relaxed);
            }
        }
        // What the keyboard plays is kept for Space+K against the track it
        // went to — this one, live or not, so a refusal can name it.
        self.capture.set_track(self.tracks.get(cursor).and_then(|t| t.mixer_id));
    }

    pub fn show_current_track_controls(&mut self) {
        self.route_live_input();
        // A control held on the last track's panel is not held on this one.
        self.clip_view.synth_locked = false;
        self.fit_clip_tab();
        let aimed = self.clip_view_target;
        if let Some(track) = self.tracks.get(self.track_cursor) {
            if track.is_live() {
                self.clip_view_visible = true;

                // Use the currently selected clip element, or default to clip 0
                let clip_idx = match self.track_element {
                    super::TrackElement::Clip(i) if i < track.clips.len() => i,
                    _ => 0,
                };
                self.clip_view_target = Some((self.track_cursor, clip_idx));


                // A sequencer track opens on its grid: the pattern is the
                // thing being worked on, and its clips — if it has any — are
                // bounces of it rather than what is playing.
                if track.sequencer.is_some() {
                    self.clip_view.clip_tab = ClipTab::Sequencer;
                    self.clip_view.focus = ClipViewFocus::PianoRoll;
                    self.clip_view.sequencer.focus_band(SeqBand::Grid);
                    // And the keyboard goes with it. The grid displaying in
                    // one pane while the keys land in another is a sequencer
                    // you can see but not touch — the tab and the inner focus
                    // above are only two thirds of "opened on its grid".
                    self.focused_pane = Pane::ClipView;
                } else if track.sampler.is_some() {
                    // A sampler opens on its pads, for the sequencer's
                    // reason: the kit is the thing being worked on, and the
                    // flat panel holds two globals. All four fields again —
                    // the tab, the side of the clip view it is on, the
                    // panel's own cursor, and the pane the keys go to.
                    self.clip_view.clip_tab = ClipTab::Pads;
                    self.clip_view.focus = ClipViewFocus::PianoRoll;
                    self.clip_view.sampler.focus();
                    self.focused_pane = Pane::ClipView;
                } else if track.dream_track().is_some() && track.clips.is_empty() {
                    // A Dream Synth with nothing recorded opens on its
                    // patch: the banks and the layers are what is being
                    // built, and the narrow column only names them.
                    self.clip_view.clip_tab = ClipTab::InstConfig;
                    self.clip_view.focus = ClipViewFocus::PianoRoll;
                } else if !track.clips.is_empty() || track.is_audio() {
                    // An audio track's clip view is its input and its takes,
                    // clips or not.
                    self.clip_view.clip_tab = ClipTab::PianoRoll;
                    self.clip_view.focus = ClipViewFocus::PianoRoll;
                    self.clip_view.piano_roll.focus = PianoRollFocus::Navigation;
                    self.clip_view.piano_roll.column = 0;
                } else {
                    self.clip_view.fx_panel_tab = FxPanelTab::Synth;
                    self.clip_view.focus = ClipViewFocus::FxPanel;
                    self.clip_view.synth_param_cursor = 0;
                }
            } else if super::strip_panel::is_strip(track) {
                // A return, the master or a group: its rack, in the same
                // room a track's effects are in.
                self.open_strip_panel();
            } else {
                // A track the engine has not been given: nothing to show.
                self.clip_view_visible = false;
                self.clip_view_target = None;
            }
        }
        // A new clip is aimed through `target_clip`, so the roll opens on its
        // notes rather than on whatever octave it last showed. The same clip
        // again — recording starting, Space+3 — keeps the player's scroll.
        if self.clip_view_target != aimed {
            if let Some((track, clip)) = self.clip_view_target {
                self.target_clip(track, clip);
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::{drum_rack, dx7, juno, jupiter, rhodes};

    /// A nav state whose selected track is a DX7 at its default parameters.
    fn dx7_track() -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("dx7", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::DX7);
        track.synth_params = dx7::PARAM_DEFAULTS.to_vec();
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav
    }

    fn selected(nav: &NavState) -> (usize, usize) {
        let p = &nav.tracks[0].synth_params;
        (dx7::bank_index(p[dx7::P_BANK]), dx7::patch_index(p[dx7::P_PATCH]))
    }

    #[test]
    fn dx7_selectors_move_one_step_per_keypress() {
        // Both DX7 selectors are discrete: a keypress is one voice or one
        // cartridge, not a fraction of the knob's travel. The patch knob alone
        // would otherwise take 256 presses to cross the factory set.
        let mut nav = dx7_track();
        nav.clip_view.synth_param_cursor = dx7::P_PATCH;
        let (bank, patch) = selected(&nav);
        for step in 1..=5 {
            nav.adjust_synth_param(0.05);
            assert_eq!(selected(&nav), (bank, patch + step), "patch knob step {step}");
        }
        for step in (0..5).rev() {
            nav.adjust_synth_param(-0.05);
            assert_eq!(selected(&nav), (bank, patch + step), "patch knob back to {step}");
        }

        nav.clip_view.synth_param_cursor = dx7::P_BANK;
        for step in 1..dx7::BANK_COUNT {
            nav.adjust_synth_param(0.05);
            assert_eq!(selected(&nav), (step, patch), "bank knob step {step}");
        }
        // ...and the bank comes round from the last cartridge to the first,
        // on the same voice — `crate::program_bank`.
        for _ in 0..4 {
            nav.adjust_synth_param(0.05);
        }
        assert_eq!(selected(&nav), (3, patch));
    }

    /// A nav state whose selected track is a Juno-60 at its default panel.
    fn juno_track() -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("juno", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::Juno60);
        track.synth_params = juno::PARAM_DEFAULTS.to_vec();
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav
    }

    fn juno_patch(nav: &NavState) -> usize {
        juno::patch_index(nav.tracks[0].synth_params[juno::P_PATCH])
    }

    #[test]
    fn juno_selectors_move_one_step_per_keypress() {
        // 56 factory patches: a keypress is one patch, not a fraction of the
        // knob's travel, and the whole bank has to be reachable from either
        // end. The three-position PWM switch is here too, because a switch
        // that gained a position is the one most likely to be stepped by a
        // stale fraction.
        // Stepping stays in the bank of eight it starts in, 11 to 18, and
        // comes round inside it; the stride is the bank, so every patch is
        // reachable — `crate::program_bank`.
        let mut nav = juno_track();
        nav.clip_view.synth_param_cursor = juno::P_PATCH;
        for step in 1..=8 {
            nav.adjust_synth_param(0.05);
            assert_eq!(juno_patch(&nav), step % 8, "patch knob step {step}");
        }
        nav.adjust_synth_param(-0.05);
        assert_eq!(juno_patch(&nav), 7, "patch knob back round to 18");
        for bank in 1..=6 {
            nav.stride_synth_param(true);
            assert_eq!(juno_patch(&nav), bank * 8 + 7, "bank {bank}, patch 8");
        }

        // Selecting a patch loads its panel: 78 SYNTHESIZER DRUM is the one
        // with the filter at self-oscillation and no oscillator at all.
        let panel = &nav.tracks[0].synth_params;
        assert_eq!(juno_patch(&nav), juno::PATCH_COUNT - 1);
        assert!((panel[juno::P_RESO] - 1.0).abs() < 1e-6, "res {}", panel[juno::P_RESO]);

        // A fresh panel, because the switch has to start where 11 STRINGS 1
        // leaves it rather than where the last patch of the sweep did.
        let mut nav = juno_track();
        nav.clip_view.synth_param_cursor = juno::P_PWM_MODE;
        let label = |nav: &NavState| {
            juno::discrete_label(juno::P_PWM_MODE, nav.tracks[0].synth_params[juno::P_PWM_MODE])
        };
        assert_eq!(label(&nav), Some("LFO"));
        let mut seen = Vec::new();
        for _ in 0..3 {
            nav.adjust_synth_param(0.05);
            seen.push(label(&nav));
        }
        assert_eq!(seen, [Some("MAN"), Some("ENV"), Some("ENV")]);
    }

    /// A nav state whose selected track is a Rhodes at its default panel.
    fn rhodes_track() -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("rhode", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::Rhodes);
        track.synth_params = rhodes::PARAM_DEFAULTS.to_vec();
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav
    }

    #[test]
    fn the_rhodes_patch_knob_moves_one_piano_per_keypress() {
        // Twenty-six patches, stepped by index, and selecting one loads its
        // panel. The Rhodes' panel is entirely continuous apart from this
        // knob, so it is the only control here that can stall on a boundary.
        let mut nav = rhodes_track();
        nav.clip_view.synth_param_cursor = rhodes::P_PATCH;
        let patch = |nav: &NavState| {
            rhodes::patch_index(nav.tracks[0].synth_params[rhodes::P_PATCH])
        };
        assert_eq!(rhodes::PATCH_NAMES[patch(&nav)], "MK1 Stage");
        for step in 1..rhodes::PATCH_COUNT {
            nav.adjust_synth_param(0.05);
            assert_eq!(patch(&nav), step, "patch knob step {step}");
        }
        // One bank, so past the last it comes round to the first and back.
        nav.adjust_synth_param(0.05);
        assert_eq!(patch(&nav), 0, "patch knob did not come round");
        nav.adjust_synth_param(-0.05);
        assert_eq!(patch(&nav), rhodes::PATCH_COUNT - 1);
        // ...and the panel that arrived with the last patch is that patch's.
        let panel = &nav.tracks[0].synth_params;
        let want = rhodes::RhodesPiano::params_for_patch(panel[rhodes::P_PATCH]);
        for i in 1..rhodes::PARAM_COUNT {
            assert!(
                (panel[i] - want[i]).abs() < 1e-6,
                "{} came back as {} where the patch says {}",
                rhodes::PARAM_NAMES[i], panel[i], want[i]
            );
        }
        for step in (0..rhodes::PATCH_COUNT - 1).rev() {
            nav.adjust_synth_param(-0.05);
            assert_eq!(patch(&nav), step, "patch knob back to {step}");
        }

        // Every other control is a fader, and moving one moves only it.
        let mut nav = rhodes_track();
        nav.clip_view.synth_param_cursor = rhodes::P_VOICING;
        let before = nav.tracks[0].synth_params.clone();
        nav.adjust_synth_param(0.05);
        let after = &nav.tracks[0].synth_params;
        assert!((after[rhodes::P_VOICING] - (before[rhodes::P_VOICING] + 0.05)).abs() < 1e-6);
        for i in 0..after.len() {
            if i != rhodes::P_VOICING {
                assert_eq!(before[i], after[i], "{} moved with the voicing", rhodes::PARAM_NAMES[i]);
            }
        }
    }

    /// A nav state whose selected track is a Jupiter-8 at its default panel.
    fn jupiter_track() -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("jupiter", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::Jupiter8);
        track.synth_params = jupiter::PARAM_DEFAULTS.to_vec();
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav
    }

    #[test]
    fn jupiter_selectors_move_one_step_per_keypress() {
        // 64 patches and seven switches. The patch knob used to step by
        // 1/(n - 0.01) of the travel, which is a fraction that does not
        // divide the bank: the accumulated error lands on the wrong side of a
        // boundary and the keypress reads as having done nothing.
        let mut nav = jupiter_track();
        nav.clip_view.synth_param_cursor = jupiter::P_PATCH;
        let patch = |nav: &NavState| {
            jupiter::patch_index(nav.tracks[0].synth_params[jupiter::P_PATCH])
        };
        // Every patch of every bank of eight, 11 to 88: through a bank with
        // the key, on to the next with the stride, each landing exactly.
        for bank in 0..8 {
            for slot in 1..=8 {
                nav.adjust_synth_param(0.05);
                assert_eq!(patch(&nav), bank * 8 + slot % 8, "bank {bank} patch knob step {slot}");
            }
            nav.stride_synth_param(true);
        }
        assert_eq!(patch(&nav), 0, "the stride came round from bank 8 to bank 1");
        for slot in (0..8).rev() {
            nav.adjust_synth_param(-0.05);
            assert_eq!(patch(&nav), slot, "patch knob back to {slot}");
        }

        // A fresh panel, because the waveform switch has to start where patch
        // 0 leaves it rather than where the last patch of the sweep did.
        let mut nav = jupiter_track();
        nav.clip_view.synth_param_cursor = jupiter::P_VCO2_WAVE;
        let label = |nav: &NavState| {
            jupiter::discrete_label(
                jupiter::P_VCO2_WAVE,
                nav.tracks[0].synth_params[jupiter::P_VCO2_WAVE],
            )
        };
        assert_eq!(label(&nav), Some("SAW"));
        let mut seen = Vec::new();
        for _ in 0..3 {
            nav.adjust_synth_param(0.05);
            seen.push(label(&nav));
        }
        assert_eq!(seen, [Some("PLS"), Some("NOISE"), Some("NOISE")]);
    }

    /// A nav state whose selected track is a TEO-5 at its default panel.
    fn teo5_track() -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("teo5", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::Teo5);
        track.synth_params = phosphor_dsp::teo5::param_defaults().to_vec();
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav
    }

    /// Both of the TEO-5's preset selectors reload the panel, and its banks
    /// are sixteen of sixteen rather than five of a hundred.
    #[test]
    fn both_teo_five_selectors_load_the_program() {
        use phosphor_dsp::teo5;

        let mut nav = teo5_track();
        let panel = |nav: &NavState| nav.tracks[0].synth_params.clone();
        assert_eq!(panel(&nav), teo5::params_for_program(0.0, 0.0).to_vec());

        nav.clip_view.synth_param_cursor = teo5::P_PROGRAM;
        for step in 1..8 {
            nav.adjust_synth_param(0.05);
            let expected = teo5::params_for_program(
                nav.tracks[0].synth_params[teo5::P_BANK],
                nav.tracks[0].synth_params[teo5::P_PROGRAM],
            );
            assert_eq!(panel(&nav), expected.to_vec(), "program knob step {step}");
            assert_eq!(
                teo5::program_index(
                    nav.tracks[0].synth_params[teo5::P_BANK],
                    nav.tracks[0].synth_params[teo5::P_PROGRAM],
                ),
                step
            );
        }

        nav.clip_view.synth_param_cursor = teo5::P_BANK;
        for bank in 1..teo5::BANK_COUNT {
            nav.adjust_synth_param(0.05);
            let expected = teo5::params_for_program(
                nav.tracks[0].synth_params[teo5::P_BANK],
                nav.tracks[0].synth_params[teo5::P_PROGRAM],
            );
            assert_eq!(panel(&nav), expected.to_vec(), "bank knob step {bank}");
            assert_eq!(
                teo5::program_index(
                    nav.tracks[0].synth_params[teo5::P_BANK],
                    nav.tracks[0].synth_params[teo5::P_PROGRAM],
                ),
                bank * teo5::PROGRAMS_PER_BANK + 7,
                "the bank knob lost the program knob's position"
            );
        }

        nav.clip_view.synth_param_cursor = teo5::P_CUTOFF;
        let before = panel(&nav);
        nav.adjust_synth_param(0.05);
        let after = panel(&nav);
        for (index, (a, b)) in before.iter().zip(&after).enumerate() {
            if index != teo5::P_CUTOFF {
                assert_eq!(a, b, "{} moved with the cutoff", teo5::PARAM_NAMES[index]);
            }
        }
        assert!(after[teo5::P_CUTOFF] > before[teo5::P_CUTOFF]);
    }

    /// A nav state whose selected track is a Prophet-6 at its default panel.
    fn prophet6_track() -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("p6", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::Prophet6);
        track.synth_params = phosphor_dsp::prophet6::param_defaults().to_vec();
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav
    }

    /// Both of the Prophet-6's preset selectors reload the panel.
    ///
    /// It is the second instrument in the rack whose preset is two controls
    /// rather than one — the DX7 was the first — and the first whose *panel*
    /// is loaded from them, so the editor's "index 0 reloads the preset" rule
    /// is not enough on its own: stepping the bank has to reload as well, or
    /// four fifths of the factory set is unreachable from the panel.
    #[test]
    fn both_prophet_six_selectors_load_the_program() {
        use phosphor_dsp::prophet6;

        let mut nav = prophet6_track();
        let panel = |nav: &NavState| nav.tracks[0].synth_params.clone();
        assert_eq!(panel(&nav), prophet6::params_for_program(0.0, 0.0).to_vec());

        // Step the program knob: the whole panel follows it.
        nav.clip_view.synth_param_cursor = prophet6::P_PROGRAM;
        for step in 1..8 {
            nav.adjust_synth_param(0.05);
            let expected = prophet6::params_for_program(
                nav.tracks[0].synth_params[prophet6::P_BANK],
                nav.tracks[0].synth_params[prophet6::P_PROGRAM],
            );
            assert_eq!(panel(&nav), expected.to_vec(), "program knob step {step}");
            assert_eq!(
                prophet6::program_index(
                    nav.tracks[0].synth_params[prophet6::P_BANK],
                    nav.tracks[0].synth_params[prophet6::P_PROGRAM],
                ),
                step
            );
        }

        // Step the bank knob: same, a hundred programs further along each time.
        nav.clip_view.synth_param_cursor = prophet6::P_BANK;
        for bank in 1..prophet6::BANK_COUNT {
            nav.adjust_synth_param(0.05);
            let expected = prophet6::params_for_program(
                nav.tracks[0].synth_params[prophet6::P_BANK],
                nav.tracks[0].synth_params[prophet6::P_PROGRAM],
            );
            assert_eq!(panel(&nav), expected.to_vec(), "bank knob step {bank}");
            assert_eq!(
                prophet6::program_index(
                    nav.tracks[0].synth_params[prophet6::P_BANK],
                    nav.tracks[0].synth_params[prophet6::P_PROGRAM],
                ),
                bank * prophet6::PROGRAMS_PER_BANK + 7,
                "the bank knob lost the program knob's position"
            );
        }

        // And an ordinary knob does not reload anything.
        nav.clip_view.synth_param_cursor = prophet6::P_LP_CUTOFF;
        let before = panel(&nav);
        nav.adjust_synth_param(0.05);
        let after = panel(&nav);
        for (index, (a, b)) in before.iter().zip(&after).enumerate() {
            if index != prophet6::P_LP_CUTOFF {
                assert_eq!(a, b, "{} moved with the cutoff", prophet6::PARAM_NAMES[index]);
            }
        }
        assert!(after[prophet6::P_LP_CUTOFF] > before[prophet6::P_LP_CUTOFF]);
    }

    /// A nav state whose selected track is a drum rack at its default panel.
    fn drum_track() -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("drums", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::DrumRack);
        track.synth_params = drum_rack::PARAM_DEFAULTS.to_vec();
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav
    }

    /// A sequencer's drum child steps its kit by the ordinary selector road
    /// rather than the user-kit one, and that road steps past the retired
    /// kits too; a knob set from outside onto one lands on LinnDrum.
    #[test]
    fn no_road_lands_the_kit_knob_on_a_retired_kit() {
        let mut nav = drum_track();
        nav.tracks[0].sequencer =
            Some(Box::new(crate::sequencer::SequencerState::new(InstrumentType::DrumRack)));
        assert!(!nav.tracks[0].takes_user_kits(), "this is the other road");
        nav.clip_view.synth_param_cursor = drum_rack::P_KIT;
        let kit = |nav: &NavState| {
            drum_rack::discrete_label(drum_rack::P_KIT, nav.tracks[0].synth_params[drum_rack::P_KIT])
        };
        nav.tracks[0].synth_params[drum_rack::P_KIT] = drum_rack::kit_knob(14);
        nav.adjust_synth_param(0.05);
        assert_eq!(kit(&nav), Some("basement"));
        nav.adjust_synth_param(-0.05);
        assert_eq!(kit(&nav), Some("cr-78"));

        for slot in [15, 16, 17] {
            nav.set_synth_param(drum_rack::P_KIT, drum_rack::kit_knob(slot));
            assert_eq!(kit(&nav), Some("linn"), "slot {slot}");
        }
    }

    #[test]
    fn the_drum_kit_selector_moves_one_kit_per_keypress() {
        // Kits stepped by index. This used to add a fraction of the
        // knob's travel per press, which does not divide the selector evenly:
        // the accumulated error lands on the wrong side of a boundary and the
        // keypress reads as having done nothing. The list is driven off
        // `KIT_LABELS` so that adding a kit does not need this test edited.
        let mut nav = drum_track();
        nav.clip_view.synth_param_cursor = drum_rack::P_KIT;
        let kit = |nav: &NavState| {
            drum_rack::discrete_label(drum_rack::P_KIT, nav.tracks[0].synth_params[drum_rack::P_KIT])
        };
        // The retired kits are stepped past, both ways.
        let played: Vec<&str> = drum_rack::knob_kits().map(|kit| drum_rack::KIT_LABELS[kit]).collect();
        let last = *played.last().unwrap();
        assert_eq!(kit(&nav), Some("808"));
        for label in played.iter().skip(1) {
            nav.adjust_synth_param(0.05);
            assert_eq!(kit(&nav), Some(*label));
        }
        nav.adjust_synth_param(0.05);
        assert_eq!(kit(&nav), Some(last), "the kit knob ran off the top");
        for label in played.iter().rev().skip(1) {
            nav.adjust_synth_param(-0.05);
            assert_eq!(kit(&nav), Some(*label));
        }

        // The rest of the panel is continuous, and moving one control moves
        // only that control.
        nav.clip_view.synth_param_cursor = drum_rack::P_BD_DECAY;
        let before = nav.tracks[0].synth_params.clone();
        nav.adjust_synth_param(-0.05);
        let after = &nav.tracks[0].synth_params;
        assert!((after[drum_rack::P_BD_DECAY] - 0.45).abs() < 1e-6);
        for i in 0..after.len() {
            if i != drum_rack::P_BD_DECAY {
                assert_eq!(before[i], after[i], "{} moved with the kick's decay", drum_rack::PARAM_NAMES[i]);
            }
        }
    }

    /// Opening a sampler track lands on its pads, with the keys on them.
    ///
    /// All four fields or none: the tab, the side of the clip view, the
    /// panel's own cursor and the pane the keyboard goes to. Three of four
    /// is a pad map you can see and not touch — the defect the sequencer
    /// arm above this one was written to stop.
    #[test]
    fn a_sampler_track_opens_on_its_pads_with_the_keys_on_them() {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("smplr", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::Sampler);
        track.sampler = Some(Box::new(crate::sampler::SamplerState::new()));
        track.handle =
            Some(std::sync::Arc::new(phosphor_core::project::TrackHandle::new(
                0,
                TrackKind::Instrument,
            )));
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;

        nav.clip_view.sampler.knob = 7;
        nav.clip_view.sampler.locked = true;
        nav.show_current_track_controls();

        assert_eq!(nav.clip_view.clip_tab, ClipTab::Pads);
        assert_eq!(nav.clip_view.focus, ClipViewFocus::PianoRoll);
        assert_eq!(nav.clip_view.sampler.knob, 0);
        assert!(!nav.clip_view.sampler.locked, "the panel opened with a knob still held");
        assert_eq!(nav.focused_pane, Pane::ClipView);

        // A track with no pads does not land there, however many times it
        // is opened.
        nav.tracks[0].sampler = None;
        nav.tracks[0].instrument_type = Some(InstrumentType::Rhodes);
        nav.show_current_track_controls();
        assert_ne!(nav.clip_view.clip_tab, ClipTab::Pads);
    }

    // ── The panel source mode borrows ──

    /// A sampler track at its two globals, with source mode running on it —
    /// the state the front end is in between `i` and `esc`.
    fn source_mode_nav(instrument: InstrumentType) -> NavState {
        let mut nav = NavState::new(super::super::initial_tracks());
        let mut track = TrackState::new("smplr", 0, true, TrackKind::Instrument, vec![]);
        track.instrument_type = Some(InstrumentType::Sampler);
        track.synth_params = phosphor_dsp::sampler::PARAM_DEFAULTS.to_vec();
        track.sampler = Some(Box::new(crate::sampler::SamplerState::new()));
        nav.tracks.insert(0, track);
        nav.track_cursor = 0;
        nav.sampler_source = Some(Box::new(crate::sampler::capture::SourceMode::new(
            0,
            24,
            instrument,
            crate::preset::defaults(instrument),
            crate::sampler::TakeKind::Audio,
        )));
        nav
    }

    /// The globals a sampler track starts with, for the tests that assert
    /// nothing touched them.
    fn globals(nav: &NavState) -> Vec<f32> {
        nav.tracks[0].synth_params.clone()
    }

    /// While the mode has the slot, the panel is the borrowed instrument's:
    /// its controls, its count, its values.
    #[test]
    fn the_panel_draws_whatever_is_in_the_plugin_slot() {
        let nav = source_mode_nav(InstrumentType::Rhodes);
        let view = nav.panel().expect("a track with an instrument in its slot has a panel");
        assert_eq!(view.instrument, InstrumentType::Rhodes);
        assert_eq!(view.params, &crate::preset::defaults(InstrumentType::Rhodes)[..]);
        assert_eq!(nav.panel_len(), rhodes::PARAM_COUNT);
        // ...and it is emphatically not the sampler's two, which is the
        // whole complaint: `level` over a slot holding a Rhodes.
        assert_ne!(nav.panel_len(), phosphor_dsp::sampler::PARAM_NAMES.len());

        // A mode running on some other track has no say over this one.
        let mut elsewhere = source_mode_nav(InstrumentType::Rhodes);
        elsewhere.sampler_source.as_deref_mut().unwrap().track_idx = 2;
        assert!(elsewhere.panel_source().is_none());
        let view = elsewhere.panel().expect("the track still has its own panel");
        assert_eq!(view.instrument, InstrumentType::Sampler);
    }

    /// A knob turned on that panel moves the source's values and leaves the
    /// sampler's globals exactly where they were.
    ///
    /// This is the hazard the panel was built to kill: the slot held the
    /// synth while the panel drew `level`, so turning `level` sent
    /// `SetParameter(0)` — the patch selector on most instruments — to an
    /// instrument nobody was looking at.
    #[test]
    fn a_knob_in_source_mode_moves_the_source_and_not_the_sampler() {
        let mut nav = source_mode_nav(InstrumentType::Rhodes);
        let before_globals = globals(&nav);
        nav.clip_view.synth_param_cursor = rhodes::P_VOICING;
        let was = nav.sampler_source.as_deref().unwrap().params[rhodes::P_VOICING];

        nav.adjust_synth_param(0.05);

        let now = nav.sampler_source.as_deref().unwrap().params[rhodes::P_VOICING];
        assert!((now - (was + 0.05)).abs() < 1e-6, "the source's knob did not move");
        assert_eq!(globals(&nav), before_globals, "the sampler's globals moved with it");
        // And the panel edit is not a step of its own: it reaches the undo
        // stack when it is written back to the pad, which is the front end's
        // door — see `App::commit_source_panel`.
        assert!(!nav.undo_stack.can_undo(), "a knob inside the mode pushed a step");
    }

    /// The patch selector reloads the whole panel here exactly as it does on
    /// a normal track, because both go through the same helper.
    ///
    /// Mirrors `the_rhodes_patch_knob_moves_one_piano_per_keypress`: same
    /// instrument, same assertions, a borrowed slot instead of a track's own.
    /// If the two paths ever stop sharing
    /// [`crate::discrete::reload_panel_for_selector`], one of these two tests
    /// goes red.
    #[test]
    fn the_patch_knob_loads_a_whole_panel_in_source_mode_too() {
        let mut nav = source_mode_nav(InstrumentType::Rhodes);
        let panel = |nav: &NavState| nav.sampler_source.as_deref().unwrap().params.clone();
        let patch =
            |nav: &NavState| rhodes::patch_index(panel(nav)[rhodes::P_PATCH]);
        nav.clip_view.synth_param_cursor = rhodes::P_PATCH;
        assert_eq!(rhodes::PATCH_NAMES[patch(&nav)], "MK1 Stage");

        for step in 1..rhodes::PATCH_COUNT {
            nav.adjust_synth_param(0.05);
            assert_eq!(patch(&nav), step, "patch knob step {step}");
            let now = panel(&nav);
            let want = rhodes::RhodesPiano::params_for_patch(now[rhodes::P_PATCH]);
            for (index, (got, wanted)) in now.iter().zip(want.iter()).enumerate().skip(1) {
                assert!(
                    (got - wanted).abs() < 1e-6,
                    "{} came back as {got} where patch {step} says {wanted}",
                    rhodes::PARAM_NAMES[index],
                );
            }
        }
        // Eight-and-twenty patches later the sampler's own panel has still
        // never been written to.
        assert_eq!(globals(&nav), phosphor_dsp::sampler::PARAM_DEFAULTS.to_vec());
    }

    /// The cursor cannot be left pointing past the end of a panel that
    /// shrank under it — a sampler has two controls and a DX7 has scores.
    #[test]
    fn the_panel_cursor_lands_inside_a_panel_that_shrank() {
        let mut nav = source_mode_nav(InstrumentType::DX7);
        nav.clip_view.synth_param_cursor = dx7::PARAM_COUNT - 1;
        nav.clamp_panel_cursor();
        assert_eq!(nav.clip_view.synth_param_cursor, dx7::PARAM_COUNT - 1, "a valid cursor moved");

        nav.sampler_source = None;
        nav.clamp_panel_cursor();
        assert_eq!(
            nav.clip_view.synth_param_cursor,
            phosphor_dsp::sampler::PARAM_NAMES.len() - 1,
            "the cursor stayed out past the end of the sampler's panel",
        );

        // A track with no panel at all takes the cursor to zero rather than
        // underflowing its way to `usize::MAX`.
        nav.track_cursor = nav.tracks.len() - 1;
        nav.clamp_panel_cursor();
        assert_eq!(nav.clip_view.synth_param_cursor, 0);
    }

    #[test]
    fn the_dx7_bank_knob_is_the_last_parameter() {
        // Sessions store `synth_params` positionally, so the bank selector was
        // appended rather than filed next to the patch selector: inserting it
        // would load every saved value of every existing session one slot out.
        let nav = dx7_track();
        assert_eq!(nav.tracks[0].synth_params.len(), dx7::PARAM_COUNT);
        assert_eq!(dx7::P_BANK, dx7::PARAM_COUNT - 1);
        assert_eq!(dx7::PARAM_NAMES[dx7::P_GAIN], "gain", "index 0-7 must not move");
    }
}
