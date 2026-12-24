//! App methods: the MIDI-effect slots — install, remove, switch, adjust.
//!
//! The same discipline as the audio inserts: the front-end mirror is
//! written first, the command is sent from what the mirror then holds, and
//! every user-facing door takes an undo step while the `write_` half is the
//! one undo itself applies a captured chain through.

use super::*;
use crate::state::{MidiFxInstance, MidiFxType};
use phosphor_core::midi_fx::MAX_MIDI_FX_SLOTS;

impl App {
    /// Put a fresh effect of `fx_type` in its place in the track's MIDI
    /// rack.
    pub(crate) fn add_midi_fx(&mut self, track_index: usize, fx_type: MidiFxType) {
        if self.place_midi_fx(track_index, MidiFxInstance::new(fx_type), "add midi effect") {
            self.flash(format!("{} added \u{00b7} plays live and on playback", fx_type.label()));
        }
    }

    /// Why `fx_type` cannot join the track's rack, in words, or `None`.
    fn midi_fx_refusal(&self, track_index: usize, fx_type: MidiFxType) -> Option<String> {
        let track = self.nav.tracks.get(track_index)?;
        if let Some(why) = track.midi_fx_refusal(fx_type) {
            return Some(why);
        }
        if track.mixer_id.is_none() {
            return Some("midi fx live on instrument tracks".to_string());
        }
        if track.midi_fx.iter().any(|s| s.fx_type == fx_type) {
            return Some(format!("this track already has a {}", fx_type.label()));
        }
        (track.midi_fx.len() >= MAX_MIDI_FX_SLOTS).then(|| "the midi rack is full".to_string())
    }

    /// Install `instance` in its canonical place — the chord device leads,
    /// the chordulator fits what it plays, the arp runs last, whatever
    /// order they were added in — as one undo step. Says why and changes
    /// nothing when the track will not take it. The one door the add menu
    /// and a paste both go through.
    fn place_midi_fx(&mut self, track_index: usize, instance: MidiFxInstance, what: &'static str) -> bool {
        if let Some(why) = self.midi_fx_refusal(track_index, instance.fx_type) {
            self.flash(why);
            return false;
        }
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackMidiFx { track_idx: track_index },
        );
        let slot = {
            let track = &mut self.nav.tracks[track_index];
            let at = instance.fx_type.slot_in(&track.midi_fx);
            track.midi_fx.insert(at, instance);
            at
        };
        self.send_add_midi_fx(track_index, slot);
        self.midi_rack_changed(track_index);
        self.nav.commit_undo(before, what);
        true
    }

    /// After any change to what a rack holds or which of it is live: the
    /// ghost notes redraw, and the engine hears whether a chordulator now
    /// leads the track's follow.
    fn midi_rack_changed(&mut self, track_index: usize) {
        if let Some(track) = self.nav.tracks.get(track_index) {
            track.sync_to_audio();
        }
        self.nav.ghost_dirty = true;
    }

    /// `y` on a MIDI slot: the device and its settings, ready to paste onto
    /// another track's rack.
    pub(crate) fn copy_midi_fx(&mut self, slot: usize) {
        let Some(instance) = self.nav.current_track().and_then(|t| t.midi_fx.get(slot)).cloned() else { return };
        let label = instance.fx_type.label();
        self.nav.midi_fx_copied = Some(instance);
        self.flash(format!("{label} copied \u{00b7} p in another track's rack pastes it"));
    }

    /// `p` in the rack: the copied device onto this track. A track that
    /// already has one of its kind is asked before it is replaced.
    pub(crate) fn paste_midi_fx(&mut self) {
        let Some(copied) = self.nav.midi_fx_copied.clone() else {
            return self.flash("nothing copied \u{00b7} y on a midi effect copies it");
        };
        let track_index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let label = copied.fx_type.label();
        if track.midi_fx.iter().any(|s| s.fx_type == copied.fx_type) {
            if let Some(why) = track.midi_fx_refusal(copied.fx_type) {
                return self.flash(why);
            }
            self.nav.confirm_modal.show(ConfirmKind::ReplaceMidiFx, &format!("replace this track's {label}?"));
            return;
        }
        if self.place_midi_fx(track_index, copied, "paste midi effect") {
            self.flash(format!("{label} pasted \u{00b7} u undoes"));
        }
    }

    /// The answer to "replace …?": the copied device's settings over the
    /// one of its kind this track holds, its place kept, as one undo step.
    pub(crate) fn replace_midi_fx(&mut self) {
        let Some(copied) = self.nav.midi_fx_copied.clone() else { return };
        let track_index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let Some(slot) = track.midi_fx.iter().position(|s| s.fx_type == copied.fx_type) else { return };
        let mut chain = track.midi_fx.clone();
        chain[slot] = copied;
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackMidiFx { track_idx: track_index },
        );
        self.apply_midi_fx_slice(track_index, &chain);
        self.nav.commit_undo(before, "paste midi effect");
        self.flash(format!("{} replaced \u{00b7} u undoes", chain[slot].fx_type.label()));
    }

    /// Take a slot out, on both sides. The audio thread flushes its
    /// note-offs before dropping it.
    pub(crate) fn remove_midi_fx(&mut self, track_index: usize, slot: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        if slot >= track.midi_fx.len() {
            return;
        }
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackMidiFx { track_idx: track_index },
        );
        let track_id = track.mixer_id;
        self.nav.tracks[track_index].midi_fx.remove(slot);
        if let Some(track_id) = track_id {
            let _ = self
                .engine
                .shared
                .mixer_command_tx
                .send(MixerCommand::RemoveMidiFx { track_id, slot });
        }
        self.midi_rack_changed(track_index);
        self.nav.commit_undo(before, "remove midi effect");
    }

    /// One knob movement, one coalesced undo step — the fx-slot contract.
    pub(crate) fn set_midi_fx_param(
        &mut self,
        track_index: usize,
        slot: usize,
        param: usize,
        value: f32,
    ) {
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackMidiFx { track_idx: track_index },
        );
        self.write_midi_fx_param(track_index, slot, param, value);
        self.nav.commit_undo_coalesced(
            before,
            "adjust midi effect",
            crate::state::undo::UndoGesture::MidiFxSlot { track_idx: track_index, slot },
        );
    }

    /// [`Self::set_midi_fx_param`] without the undo step.
    pub(crate) fn write_midi_fx_param(
        &mut self,
        track_index: usize,
        slot: usize,
        param: usize,
        value: f32,
    ) {
        let Some(track) = self.nav.tracks.get_mut(track_index) else { return };
        let Some(track_id) = track.mixer_id else { return };
        let Some(instance) = track.midi_fx.get_mut(slot) else { return };
        let table = instance.fx_type.params();
        // An instance loaded from an older session may hold fewer values
        // than the table now has; grow it to the canonical length so a new
        // knob's setting has somewhere to live in the mirror too.
        while instance.params.len() < table.len() {
            instance.params.push(table[instance.params.len()].default);
        }
        let clamped = table.get(param).map_or(value, |info| value.clamp(info.min, info.max));
        if let Some(stored) = instance.params.get_mut(param) {
            *stored = clamped;
        }
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetMidiFxParam {
            track_id,
            slot,
            param_index: param,
            value: clamped,
        });
        self.nav.ghost_dirty = true;
    }

    /// Throw a slot's switch. Discrete, never coalesced.
    pub(crate) fn set_midi_fx_bypass(&mut self, track_index: usize, slot: usize, bypass: bool) {
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackMidiFx { track_idx: track_index },
        );
        self.write_midi_fx_bypass(track_index, slot, bypass);
        self.nav.commit_undo(before, "bypass midi effect");
    }

    /// [`Self::set_midi_fx_bypass`] without the undo step.
    pub(crate) fn write_midi_fx_bypass(&mut self, track_index: usize, slot: usize, bypass: bool) {
        let Some(track) = self.nav.tracks.get_mut(track_index) else { return };
        let Some(track_id) = track.mixer_id else { return };
        let Some(instance) = track.midi_fx.get_mut(slot) else { return };
        instance.bypass = bypass;
        let _ = self
            .engine
            .shared
            .mixer_command_tx
            .send(MixerCommand::SetMidiFxBypass { track_id, slot, bypassed: bypass });
        self.midi_rack_changed(track_index);
    }

    /// The Tonnetz panel's own keys: `g` back to the start chord, `G` the
    /// chord now as the start (one undo step), `x` a latched chord
    /// stopped. Nothing on another device.
    pub(crate) fn tonnetz_key(&mut self, slot: usize, key: char) {
        use phosphor_core::midi_fx::tonnetz::{walk::Walk, TONNETZ_START_PARAM, TRIAD_LABELS};
        use phosphor_core::midi_fx::MidiFxCue;
        let track_index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let Some(instance) = track.midi_fx.get(slot).filter(|i| i.fx_type == MidiFxType::Tonnetz) else { return };
        if instance.bypass {
            return self.flash("the tonnetz is bypassed \u{00b7} b turns it back on");
        }
        let start = instance.params.get(TONNETZ_START_PARAM).copied().unwrap_or(0.0).round() as usize;
        let word = track.handle.as_ref().map_or(0, |h| h.walk.load(std::sync::atomic::Ordering::Relaxed));
        let cue = |app: &mut Self, cue: MidiFxCue| {
            if let Some(track_id) = app.nav.tracks.get(track_index).and_then(|t| t.mixer_id) {
                let _ = app.engine.shared.mixer_command_tx.send(MixerCommand::CueMidiFx { track_id, slot, cue });
            }
        };
        match key {
            'g' => {
                cue(self, MidiFxCue::Home);
                self.flash(format!("back home to {} \u{00b7} G makes the chord here home", TRIAD_LABELS[start.min(23)]));
            }
            'G' => {
                let Some((walk, _)) = Walk::from_bits(word) else {
                    return self.flash("no walk yet \u{00b7} play a key first");
                };
                let here = walk.chord.index();
                self.set_midi_fx_param(track_index, slot, TONNETZ_START_PARAM, f32::from(here));
                self.flash(format!("start is now {} \u{00b7} g comes back here", TRIAD_LABELS[usize::from(here)]));
            }
            _ => {
                cue(self, MidiFxCue::Silence);
                self.flash("stopped \u{00b7} the next key plays from here");
            }
        }
    }

    /// Install the mirror's whole rack onto the audio thread — session load
    /// and undo's reinstall path.
    pub(crate) fn install_midi_fx(&mut self, track_index: usize) {
        let count = self.nav.tracks.get(track_index).map(|t| t.midi_fx.len()).unwrap_or(0);
        for slot in 0..count {
            self.send_add_midi_fx(track_index, slot);
        }
    }

    /// Empty the rack on both sides.
    pub(crate) fn clear_midi_fx(&mut self, track_index: usize) {
        let Some(track) = self.nav.tracks.get_mut(track_index) else { return };
        let count = track.midi_fx.len();
        track.midi_fx.clear();
        let Some(track_id) = track.mixer_id else { return };
        for slot in (0..count).rev() {
            let _ = self
                .engine
                .shared
                .mixer_command_tx
                .send(MixerCommand::RemoveMidiFx { track_id, slot });
        }
    }

    /// Undo's door: make the track's rack be exactly `chain`.
    pub(crate) fn apply_midi_fx_slice(
        &mut self,
        track_idx: usize,
        chain: &[MidiFxInstance],
    ) {
        let same_shape = self.nav.tracks.get(track_idx).is_some_and(|t| {
            t.midi_fx.len() == chain.len()
                && t.midi_fx.iter().zip(chain).all(|(a, b)| a.fx_type == b.fx_type)
        });
        if same_shape {
            let mut params = Vec::new();
            let mut switches = Vec::new();
            let mut progressions = Vec::new();
            if let Some(track) = self.nav.tracks.get(track_idx) {
                for (slot, wanted) in chain.iter().enumerate() {
                    let current = &track.midi_fx[slot];
                    for (param, &value) in wanted.params.iter().enumerate() {
                        if current.params.get(param).copied() != Some(value) {
                            params.push((slot, param, value));
                        }
                    }
                    if current.bypass != wanted.bypass {
                        switches.push((slot, wanted.bypass));
                    }
                    if current.custom_chords != wanted.custom_chords
                        || current.custom_name != wanted.custom_name
                    {
                        progressions.push((
                            slot,
                            wanted.custom_name.clone(),
                            wanted.custom_chords.clone(),
                        ));
                    }
                }
            }
            for (slot, param, value) in params {
                self.write_midi_fx_param(track_idx, slot, param, value);
            }
            for (slot, bypass) in switches {
                self.write_midi_fx_bypass(track_idx, slot, bypass);
            }
            for (slot, name, chords) in progressions {
                if let Some(track) = self.nav.tracks.get_mut(track_idx) {
                    let track_id = track.mixer_id;
                    if let Some(instance) = track.midi_fx.get_mut(slot) {
                        instance.custom_chords = chords.clone();
                        instance.custom_name = name;
                        if let Some(track_id) = track_id {
                            let _ = self.engine.shared.mixer_command_tx.send(
                                MixerCommand::SetMidiFxProgression { track_id, slot, chords },
                            );
                        }
                    }
                }
                self.nav.ghost_dirty = true;
            }
            return;
        }

        self.clear_midi_fx(track_idx);
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            track.midi_fx = chain.to_vec();
        }
        self.install_midi_fx(track_idx);
        self.midi_rack_changed(track_idx);
    }

    /// Print the rack — and the chord follow in front of it — into the
    /// viewed clip: the notes the track would play become the clip's real,
    /// editable notes, every device is bypassed and following is switched
    /// off, so the sound does not transform twice. One undo step brings
    /// back the played notes, the live rack and the follow mode.
    pub(crate) fn commit_midi_fx(&mut self) {
        let Some((ti, ci)) = self.nav.clip_view_target else {
            self.flash("open a clip first");
            return;
        };
        let Some(track) = self.nav.tracks.get(ti) else { return };
        let follow = self.print_follow(track);
        let rack = track.midi_fx.iter().any(|s| !s.bypass);
        if !rack && follow == phosphor_core::midi_fx::Follow::Off {
            self.flash("nothing to print \u{00b7} no active midi fx or chord follow");
            return;
        }
        let Some(clip) = track.clips.get(ci) else { return };
        if clip.notes.is_empty() && clip.controls.is_empty() {
            self.flash("the clip is empty");
            return;
        }
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::ClipsAndMidiFx { track_idx: ti },
        );
        let rolled = phosphor_app::chance::left_to_chance(&clip.notes);
        let events = crate::state::render_clip_through_rack(
            clip,
            &track.midi_fx,
            (follow, &self.nav.chord_map),
            (clip.start_tick, track.seat(ti)),
            self.engine.config.sample_rate as f32,
            self.engine.transport.tempo_bpm(),
        );
        let notes =
            crate::state::rendered_events_to_notes(events, clip.length_ticks.max(1));
        let count = notes.len();
        // The rack and the follow go off for the whole track, so its clips
        // stop sounding like their linked copies elsewhere: each leaves its
        // group first, and the printed notes stay here.
        let unlinked = self.nav.unlink_track(ti);
        if let Some(clip) = self
            .nav
            .tracks
            .get_mut(ti)
            .and_then(|t| t.clips.get_mut(ci))
        {
            // The print covers the whole span, so a looped clip stops
            // looping: its repeats are printed notes now.
            clip.unroll();
            clip.notes = notes;
        }
        let slots = self.nav.tracks.get(ti).map(|t| t.midi_fx.len()).unwrap_or(0);
        for slot in 0..slots {
            self.write_midi_fx_bypass(ti, slot, true);
        }
        let following = follow != phosphor_core::midi_fx::Follow::Off;
        if following {
            self.write_follow(ti, phosphor_core::midi_fx::Follow::Off);
        }
        self.nav.commit_undo(before, "print into the clip");
        self.send_clip_update();
        let what = match (rack, following) {
            (true, true) => "rack and follow off",
            (true, false) => "rack bypassed",
            _ => "follow off",
        };
        // The rack and the follow are the track's, so turning them off
        // changes every other clip on it too. That is said rather than
        // every clip printed behind the player's back: one print, one
        // clip, and the cost in plain sight.
        let others = self.nav.tracks.get(ti).map_or(0, |t| {
            t.clips.iter().enumerate().filter(|&(i, c)| i != ci && !c.notes.is_empty()).count()
        });
        // A print that took linked clips out of their groups says so in
        // place of the rack's words, keeping the warning that matters most
        // — and short enough to be whole on the smallest screen.
        if unlinked > 0 {
            self.flash(match (rolled, others) {
                (1, _) => "printed, unlinked \u{00b7} 1 chance note rolled".to_string(),
                (r, _) if r > 1 => format!("printed, unlinked \u{00b7} {r} chance notes rolled"),
                (_, 0) => format!("printed, unlinked \u{00b7} {count} notes \u{00b7} u undoes"),
                (_, 1) => "printed, unlinked \u{00b7} 1 other clip changes".to_string(),
                (_, n) => format!("printed, unlinked \u{00b7} {n} other clips change"),
            });
            return;
        }
        // A print is one time through: notes left to chance were thrown
        // as the first pass plays them, and that is the news.
        if rolled > 0 {
            let notes = if rolled == 1 { "chance note" } else { "chance notes" };
            self.flash(format!("printed \u{00b7} {rolled} {notes} rolled as the first pass \u{00b7} {what}"));
            return;
        }
        self.flash(match others {
            0 => format!("printed \u{00b7} {count} notes \u{00b7} {what} \u{00b7} u undoes"),
            1 => format!("printed \u{00b7} {count} notes \u{00b7} {what} \u{00b7} 1 other clip too"),
            n => format!("printed \u{00b7} {count} notes \u{00b7} {what} \u{00b7} {n} other clips too"),
        });
    }

    /// Open the progression editor over a chord slot, seeded from what the
    /// slot already holds and the library on disk.
    pub(crate) fn open_prog_editor(&mut self, slot: usize) {
        let (chords, name) = self
            .nav
            .tracks
            .get(self.nav.track_cursor)
            .and_then(|t| t.midi_fx.get(slot))
            .map(|i| (i.custom_chords.clone(), i.custom_name.clone()))
            .unwrap_or_default();
        let library = phosphor_app::progressions::load_library();
        self.nav.prog_editor.open_for(slot, &chords, &name, library);
        self.flash("progression editor \u{00b7} enter uses it, s saves it");
    }

    /// The editor's keys. Everything stays in the working copy until Enter
    /// (load into the device) or s (save to the library).
    pub(crate) fn handle_prog_editor_keys(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::KeyCode;
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.nav.prog_editor.close(),
            KeyCode::Char('j') | KeyCode::Down => self.nav.prog_editor.move_row(1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.prog_editor.move_row(-1),
            KeyCode::Tab => self.nav.prog_editor.move_col(1),
            KeyCode::Char('h') | KeyCode::Left => self.nav.prog_editor.adjust(-1),
            KeyCode::Char('l') | KeyCode::Right => self.nav.prog_editor.adjust(1),
            KeyCode::Char('a') => {
                if !self.nav.prog_editor.add_chord() {
                    self.flash("seven chords is the walk \u{2014} one per white key");
                }
            }
            KeyCode::Char('d') => {
                if !self.nav.prog_editor.remove_chord() {
                    self.flash("the last chord stays");
                }
            }
            KeyCode::Char('[') => {
                if let Some(name) = self.nav.prog_editor.cycle_library(-1) {
                    self.flash(format!("library: {name}"));
                } else {
                    self.flash("the library is empty \u{2014} s saves this one");
                }
            }
            KeyCode::Char(']') => {
                if let Some(name) = self.nav.prog_editor.cycle_library(1) {
                    self.flash(format!("library: {name}"));
                } else {
                    self.flash("the library is empty \u{2014} s saves this one");
                }
            }
            KeyCode::Char('n') => {
                let current = self.nav.prog_editor.name.clone();
                self.nav.input_modal.open_named(
                    crate::state::InputModalKind::ProgressionName,
                    &current,
                );
            }
            KeyCode::Char('s') => self.save_prog_editor_to_library(),
            KeyCode::Char('r') => {
                if self.nav.prog_editor.toggle_learn() {
                    self.flash("listening \u{2014} play a chord, lift, it lands on this row");
                } else {
                    self.flash("learn off");
                }
            }
            KeyCode::Enter => {
                let slot = self.nav.prog_editor.slot;
                let name = self.nav.prog_editor.name.clone();
                let chords = self.nav.prog_editor.chords.clone();
                self.nav.prog_editor.close();
                self.set_user_progression(self.nav.track_cursor, slot, &name, chords);
            }
            _ => {}
        }
    }

    /// Save the working copy into the library file, replacing by name.
    fn save_prog_editor_to_library(&mut self) {
        let entry = self.nav.prog_editor.to_progression();
        let name = entry.name.clone();
        let mut library = phosphor_app::progressions::load_library();
        let replaced = phosphor_app::progressions::upsert(&mut library, entry);
        match phosphor_app::progressions::save_library(&library) {
            Ok(()) => {
                self.nav.prog_editor.library = library;
                self.flash(format!(
                    "{} \u{201c}{name}\u{201d} in the library",
                    if replaced { "updated" } else { "saved" }
                ));
            }
            Err(e) => self.flash(format!("could not save the library: {e}")),
        }
    }

    /// Keep the piano roll's ghost notes current: what the MIDI rack would
    /// make of the viewed clip, rendered offline through the same engine a
    /// commit prints with. Cheap when nothing changed; cleared when no
    /// device is active so the roll draws nothing stale.
    pub(crate) fn refresh_ghost_notes(&mut self) {
        let target = self.nav.clip_view_target;
        if !self.nav.ghost_dirty && self.nav.ghost_for == target {
            return;
        }
        self.nav.ghost_dirty = false;
        self.nav.ghost_for = target;
        self.nav.ghost_notes.clear();
        let Some((ti, ci)) = target else { return };
        let Some(track) = self.nav.tracks.get(ti) else { return };
        let follow = self.print_follow(track);
        if !track.midi_fx.iter().any(|s| !s.bypass) && follow == phosphor_core::midi_fx::Follow::Off {
            return;
        }
        let Some(clip) = track.clips.get(ci) else { return };
        if clip.notes.is_empty() && clip.controls.is_empty() {
            return;
        }
        // The split trap, said out loud: a left-hand device whose whole
        // clip sits at or above the split hears no left hand, and every knob
        // is silent by construction. One flash per clip, not a storm.
        let split = track.midi_fx.iter().filter(|s| !s.bypass).find_map(|s| {
            let param = s.fx_type.split_param()?;
            Some((s.fx_type, param, s.params.get(param).copied()?))
        });
        if let Some((fx_type, param, split)) = split {
            let all_above =
                !clip.notes.is_empty() && clip.notes.iter().all(|n| f32::from(n.note) >= split);
            if all_above && self.nav.split_warned_for != target {
                self.nav.split_warned_for = target;
                let name = fx_type.value_text(param, split);
                self.flash(format!("{}: no notes below the split ({name}) \u{00b7} no change", fx_type.label()));
            }
        }
        let Some(track) = self.nav.tracks.get(ti) else { return };
        let Some(clip) = track.clips.get(ci) else { return };
        let events = crate::state::render_clip_through_rack(
            clip,
            &track.midi_fx,
            (follow, &self.nav.chord_map),
            (clip.start_tick, track.seat(ti)),
            self.engine.config.sample_rate as f32,
            self.engine.transport.tempo_bpm(),
        );
        self.nav.ghost_notes =
            crate::state::rendered_events_to_notes(events, clip.length_ticks.max(1));
    }

    /// Build the effect from a mirror slot and send it to the audio thread.
    fn send_add_midi_fx(&mut self, track_index: usize, slot: usize) {
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let Some(track_id) = track.mixer_id else { return };
        let Some(instance) = track.midi_fx.get(slot) else { return };
        self.send_built(|out| engine_build::midi_fx_slot(track_id, slot, instance, out));
    }

    /// Load a user progression into a chord slot, on both sides, as one
    /// undo step. The mirror stores the resolved chords and the name, so
    /// the session owns its sound.
    pub(crate) fn set_user_progression(
        &mut self,
        track_index: usize,
        slot: usize,
        name: &str,
        chords: Vec<phosphor_core::midi_fx::UserChord>,
    ) {
        if chords.is_empty() {
            self.flash("the progression is empty");
            return;
        }
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::TrackMidiFx { track_idx: track_index },
        );
        let Some(track) = self.nav.tracks.get_mut(track_index) else { return };
        let Some(track_id) = track.mixer_id else { return };
        let Some(instance) = track.midi_fx.get_mut(slot) else { return };
        instance.custom_chords = chords.clone();
        instance.custom_name = name.to_string();
        let _ = self
            .engine
            .shared
            .mixer_command_tx
            .send(MixerCommand::SetMidiFxProgression { track_id, slot, chords });
        // The knob follows: mode to prog, prog to the user slot.
        self.write_midi_fx_param(track_index, slot, 7, 1.0);
        self.write_midi_fx_param(track_index, slot, 8, 8.0);
        self.nav.ghost_dirty = true;
        self.nav.commit_undo(before, "load progression");
        self.flash(format!("progression: {name}"));
    }
}
