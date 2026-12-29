//! Keys → the compressor's panel: its knobs, its key selector, and the key
//! listen that never outlives the panel.

use super::*;

use phosphor_dsp::fx::compressor::{
    auto_release_of, character_params, makeup_db_of, natural_param as comp_param, ratio_to_percent, AutoRelease,
    CHARACTER_COUNT, PARAM_ATTACK_MS, PARAM_AUTO_MAKEUP, PARAM_AUTO_RELEASE, PARAM_CHARACTER, PARAM_KNEE_DB,
    PARAM_MAKEUP_DB, PARAM_MIX as COMP_MIX, PARAM_RATIO, PARAM_RELEASE_MS, PARAM_SC_HPF_HZ, PARAM_SENSE,
    PARAM_THRESHOLD_DB, RATIO_STOPS, SC_HPF_MAX_HZ, SC_HPF_MIN_HZ,
};

use phosphor_plugin::pad_tap::PadRange;

use crate::ui::fx::{COMP_LIST_ORDER, COMP_ROWS, COMP_ROW_KEY, COMP_ROW_KEY_LISTEN};

/// What a loop's compressor's key rows say.
pub(in crate::app) const LOOP_KEY: &str = "a loop's compressor hears the loop \u{b7} keys are a track's";

impl App {
    /// One key, in the compressor's panel.
    ///
    /// The same grammar as the reverb's and the delay's, because it is the
    /// same shape of panel: a column of knobs, `j`/`k` to pick and `h`/`l` to
    /// turn, `enter` to hold so that `j`/`k` stop walking off the control a
    /// hand is in the middle of turning.
    pub(super) fn handle_comp_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('H') => self.adjust_comp_control(-1, true),
            KeyCode::Char('L') => self.adjust_comp_control(1, true),
            KeyCode::Char('h') | KeyCode::Left => self.adjust_comp_control(-1, shift),
            KeyCode::Char('l') | KeyCode::Right => self.adjust_comp_control(1, shift),
            // Down the rows as the panel lists them: the sidechain's three
            // together at the end, the source first.
            KeyCode::Char('j') | KeyCode::Down => self.walk_comp_rows(1),
            KeyCode::Char('k') | KeyCode::Up => self.walk_comp_rows(-1),
            KeyCode::Enter => match self.nav.clip_view.fx.band.min(COMP_ROWS - 1) {
                // On the key-listen row, `enter` is the switch rather than the
                // hold: holding a two-position control so that `h`/`l` can
                // turn it is a keystroke spent on nothing.
                COMP_ROW_KEY_LISTEN => self.toggle_key_listen(),
                // On the source row it opens the list of sources: a long
                // list is chosen from, not stepped through.
                COMP_ROW_KEY => self.open_side_picker(),
                _ => self.toggle_fx_hold(),
            },
            KeyCode::Esc | KeyCode::Char('q') => {
                if self.nav.clip_view.fx.locked {
                    self.nav.clip_view.fx.locked = false;
                    self.status_message = None;
                } else {
                    self.close_comp_panel();
                }
            }
            KeyCode::Char('b') | KeyCode::Char('m') => {
                let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
                self.toggle_fx_bypass(slot);
            }
            _ => {}
        }
    }

    /// The cursor `delta` rows on, in the order the panel lists them. A held
    /// control keeps it, as on every list panel.
    pub(in crate::app) fn walk_comp_rows(&mut self, delta: i32) {
        let fx = &mut self.nav.clip_view.fx;
        if !fx.locked {
            fx.band = COMP_LIST_ORDER.step(fx.band.min(COMP_ROWS - 1), delta, COMP_ROWS);
        }
    }

    /// Leaving the panel puts the monitor back. See
    /// [`App::enforce_key_listen`] for the frame-by-frame version of the same
    /// rule.
    pub(crate) fn close_comp_panel(&mut self) {
        self.close_fx_panel();
        self.set_key_listen(None);
    }

    /// Turn the compressor control under the cursor.
    ///
    /// Every control moves in its own unit and by its own law: decibels in
    /// decibels, times geometrically because the ear hears them that way, the
    /// detector filter along the ISO sixth-octave centres, and the ratio in
    /// *slope* — one point of dB-per-dB at a time, or from one printed ratio
    /// to the next when the press is a stride.
    ///
    /// **Turning a greyed control takes it back.** The makeup and the release
    /// grey out when an automatic owns them; reaching for either one switches
    /// the automatic off and seeds the knob with the value it was already
    /// producing, so the control never jumps and nothing on this panel is ever
    /// simply dead.
    pub(super) fn adjust_comp_control(&mut self, delta: i32, coarse: bool) {
        let control = self.nav.clip_view.fx.band.min(COMP_ROWS - 1);
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);

        // A loop's compressor hears the loop: there is no other track's
        // key to point it at, nor one to listen to.
        if matches!(control, COMP_ROW_KEY | COMP_ROW_KEY_LISTEN) && self.nav.loop_fx().is_some() {
            self.flash(LOOP_KEY);
            return;
        }
        if control == COMP_ROW_KEY {
            self.step_comp_key(delta);
            return;
        }
        if control == COMP_ROW_KEY_LISTEN {
            self.set_key_listen_here(delta > 0);
            return;
        }

        let Some(params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let at = |index: usize| params.get(index).copied().unwrap_or(0.0);

        // The two automatics hand their control back rather than refusing it.
        if control == PARAM_MAKEUP_DB && at(PARAM_AUTO_MAKEUP) >= 0.5 {
            // Seeded with what is heard, so taking it back never moves the
            // level — none, while another track is the key.
            let seeded = makeup_db_of(&params, phosphor_app::sidechain::panel_keyed(&self.nav)) as f32;
            self.set_fx_param_here(slot, PARAM_AUTO_MAKEUP, 0.0);
            self.set_fx_param_here(slot, PARAM_MAKEUP_DB, seeded);
            self.status_message =
                Some((format!("makeup is yours: {seeded:+.1} dB, where the automatic had it"), std::time::Instant::now()));
            return;
        }
        if control == PARAM_RELEASE_MS && auto_release_of(&params) != AutoRelease::Off {
            self.set_fx_param_here(slot, PARAM_AUTO_RELEASE, 0.0);
            self.status_message =
                Some((format!("release is yours: {:.0} ms", at(PARAM_RELEASE_MS)), std::time::Instant::now()));
            return;
        }

        let current = at(control);
        let next = match control {
            PARAM_CHARACTER => step_list(current, delta, CHARACTER_COUNT),
            PARAM_THRESHOLD_DB | PARAM_KNEE_DB => current + delta as f32 * if coarse { 6.0 } else { 1.0 },
            // Linear in slope, which is linear in effect. A stride jumps to
            // the next ratio a manual would print.
            PARAM_RATIO => {
                if coarse {
                    next_ratio_stop(current, delta)
                } else {
                    current + delta as f32
                }
            }
            // Times geometrically: a tenth of a millisecond matters at 1 ms
            // and is invisible at 100.
            PARAM_ATTACK_MS | PARAM_RELEASE_MS => {
                let factor = if coarse { 2.0f32 } else { 1.15 };
                if delta > 0 { current * factor } else { current / factor }
            }
            PARAM_AUTO_RELEASE => step_list(current, delta, AutoRelease::ALL.len()),
            PARAM_MAKEUP_DB => current + delta as f32 * if coarse { GAIN_COARSE } else { GAIN_FINE },
            COMP_MIX => current + delta as f32 * if coarse { 10.0 } else { 1.0 },
            // The two switches turn rather than toggle: right is on, which is
            // what `h`/`l` does to every other control on the panel.
            PARAM_AUTO_MAKEUP | PARAM_SENSE => f32::from(delta > 0),
            PARAM_SC_HPF_HZ => step_sc_hpf(current, delta, coarse),
            _ => current,
        };
        let next = match comp_param(control) {
            Some(info) => next.clamp(info.min, info.max),
            None => next,
        };
        self.set_fx_param_here(slot, control, next);

        // Recalling a character writes all twelve, because a macro that only
        // moved its own selector would be a selector that lies about what is
        // in force. It is done here rather than inside the effect so that one
        // `set_parameter` is always one control — which is what keeps a
        // session load from depending on the order its controls are written.
        if control == PARAM_CHARACTER && next != current {
            self.recall_comp_character(slot, next);
        }
    }

    /// Write a character's whole parameter set, on both sides.
    fn recall_comp_character(&mut self, slot: usize, index: f32) {
        let wanted = character_params(index.round().max(0.0) as usize);
        let writes: Vec<(usize, f32)> = wanted.iter().copied().enumerate().filter(|&(control, _)| control != PARAM_CHARACTER).collect();
        self.recall_fx_params(slot, writes);
        let name = phosphor_app::fx::CHARACTERS[(index.round().max(0.0) as usize).min(CHARACTER_COUNT - 1)];
        self.status_message = Some((format!("{}: {}", name.name, name.note), std::time::Instant::now()));
    }

    /// Whether the strip under the cursor can take a key, saying why not
    /// when it cannot: a group's or a bus's compressor has no track to name.
    pub(crate) fn strip_takes_key(&mut self) -> bool {
        let Some(track) = self.nav.tracks.get(self.nav.track_cursor) else { return false };
        if phosphor_app::sidechain::keys(track) {
            return true;
        }
        let what = if track.is_group() { "a group" } else { "a bus" };
        self.flash(format!("{what} can't be sidechained \u{b7} put it on a track"));
        false
    }

    /// Step the source: off, then every other track, each followed by its
    /// pads when it has them — the picker's list, a line a press. A frozen
    /// track's pads are stepped past: they cannot key now.
    ///
    /// The list is made every press rather than kept, so a track or a pad
    /// added or deleted while the panel is open never leaves the source
    /// pointing into a stale list.
    fn step_comp_key(&mut self, delta: i32) {
        if !self.strip_takes_key() {
            return;
        }
        let here = self.nav.track_cursor;
        let choices = phosphor_app::sidechain::choices(&self.nav, here);
        let mut at = phosphor_app::sidechain::position(&self.nav, here, &choices) as i32;
        loop {
            at = (at + delta.signum()).clamp(0, choices.len() as i32 - 1);
            let choice = &choices[at as usize];
            if choice.refused.is_none() || at == 0 || at == choices.len() as i32 - 1 {
                break;
            }
        }
        let Some(choice) = choices.get(at as usize).filter(|c| c.refused.is_none()) else { return };
        let (source, pad) = choice.source.map_or((None, None), |(id, pad)| (Some(id), pad));
        self.set_key(here, source, pad);
    }

    /// Point a track's sidechain at another track, or one pad of it, as one
    /// undo step, and say what it keys off now.
    pub(crate) fn set_key(&mut self, track_index: usize, source: Option<usize>, pad: Option<PadRange>) {
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: track_index });
        self.write_key_source(track_index, source, pad);
        self.nav.commit_undo(before, "sidechain source");
        let label = phosphor_app::sidechain::label(&self.nav, track_index);
        self.flash(if source.is_some() {
            format!("sidechain \u{25B8} {label} ducks this track")
        } else {
            "sidechain off \u{b7} the compressor hears this track".to_string()
        });
    }

    /// [`Self::set_key`] without the undo step or the words: what
    /// undo, a track coming back and a session load set a key through.
    pub(crate) fn write_key_source(&mut self, track_index: usize, source: Option<usize>, pad: Option<PadRange>) {
        let name = source.and_then(|id| self.nav.tracks.iter().find(|t| t.mixer_id == Some(id)).map(|t| t.name.clone()));
        let Some(track) = self.nav.tracks.get_mut(track_index) else { return };
        let Some(track_id) = track.mixer_id else { return };
        track.key_source = source;
        track.key_pad = pad.filter(|_| source.is_some());
        // Remembered only so a key whose track is later deleted can name it.
        if source.is_some() {
            track.key_source_name = name;
        }
        let pad = track.key_pad;
        self.send_built(|out| phosphor_app::engine_build::key(track_id, source, pad, out));
    }

    // ── Key listen ──

    /// Put the key on the monitor path in place of this track's output, or
    /// take it off again.
    ///
    /// One at a time, and the type is what says so: `key_listen` is an
    /// `Option`, on this side and on the audio thread's, so arming a second
    /// one disarms the first without anybody having to remember to.
    pub(crate) fn set_key_listen(&mut self, track_id: Option<usize>) {
        if self.nav.key_listen == track_id {
            return;
        }
        self.nav.key_listen = track_id;
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetKeyListen { track: track_id });
    }

    /// Arm or disarm the key listen on the strip under the cursor.
    fn set_key_listen_here(&mut self, on: bool) {
        let Some(track) = self.nav.current_track() else { return };
        if !matches!(track.kind, TrackKind::Instrument | TrackKind::Audio) {
            self.status_message = Some((
                format!("{} has no key to listen to", if track.is_group() { "a group" } else { "a bus" }),
                std::time::Instant::now(),
            ));
            return;
        }
        let Some(id) = track.mixer_id else { return };
        let name = track.name.clone();
        self.set_key_listen(on.then_some(id));
        self.status_message = Some((
            if on {
                format!("key listen: {name} is playing its key \u{2014} esc puts it back")
            } else {
                "key listen off".to_string()
            },
            std::time::Instant::now(),
        ));
    }

    fn toggle_key_listen(&mut self) {
        if self.nav.loop_fx().is_some() {
            return self.flash(LOOP_KEY);
        }
        let armed = self.nav.current_track().and_then(|t| t.mixer_id).is_some_and(|id| self.nav.key_listen == Some(id));
        self.set_key_listen_here(!armed);
    }

    /// **Key listen never outlives the panel it was armed from.**
    ///
    /// Called every frame, so that every way out of the panel is covered by
    /// one rule rather than by a clear on each of them: closing it, opening a
    /// different slot, deleting the compressor, switching tracks, loading a
    /// session. If the compressor whose panel armed it is not still open on
    /// the track it names, the monitor goes back.
    ///
    /// The transport's stop is handled on the other side, by the mixer itself,
    /// so that a front end which has stopped answering cannot leave a mix with
    /// a hole in it either.
    pub(crate) fn enforce_key_listen(&mut self) {
        let Some(id) = self.nav.key_listen else { return };
        let still_open = self.nav.clip_view.fx.slot.is_some_and(|slot| {
            self.nav.current_track().is_some_and(|track| {
                track.mixer_id == Some(id) && track.fx_chain.get(slot).is_some_and(|s| s.fx_type == FxType::Compressor)
            })
        });
        if !still_open {
            self.set_key_listen(None);
        }
    }
}

/// The next ratio a manual would print, in the direction of travel.
fn next_ratio_stop(percent: f32, delta: i32) -> f32 {
    let here = f64::from(percent);
    if delta > 0 {
        RATIO_STOPS.iter().map(|r| f64::from(ratio_to_percent(*r))).find(|stop| *stop > here + 0.01).unwrap_or(100.0) as f32
    } else {
        RATIO_STOPS.iter().rev().map(|r| f64::from(ratio_to_percent(*r))).find(|stop| *stop < here - 0.01).unwrap_or(0.0)
            as f32
    }
}

/// The detector high-pass, along the ISO sixth-octave centres, with `off` one
/// press below the bottom of the travel.
fn step_sc_hpf(current: f32, delta: i32, coarse: bool) -> f32 {
    if current < SC_HPF_MIN_HZ {
        return if delta > 0 { SC_HPF_MIN_HZ } else { 0.0 };
    }
    let hz = iso_step(current, delta, coarse);
    if hz < SC_HPF_MIN_HZ {
        // One press below the bottom is off, which is where the control
        // ships and where an external key usually wants it.
        return 0.0;
    }
    hz.min(SC_HPF_MAX_HZ)
}
