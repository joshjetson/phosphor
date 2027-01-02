//! App methods: delete.

use super::*;

impl App {

    // ── Delete ──

    pub(crate) fn handle_delete_request(&mut self) {
        use crate::debug_log as dbg;

        // A group is taken away with G, which keeps its tracks; there is no
        // deleting it with them.
        if self.nav.focused_pane == Pane::Tracks && self.nav.current_track().is_some_and(|t| t.is_group()) {
            self.flash("G takes the group away \u{00b7} its tracks stay");
            return;
        }
        // A return asks, saying who loses it; the master stays.
        if self.nav.focused_pane == Pane::Tracks && self.nav.current_track().is_some_and(|t| t.is_bus()) {
            self.request_return_delete();
            return;
        }

        // A clip of a frozen track is in its frozen audio.
        let on_clip = matches!(self.nav.track_element, crate::state::TrackElement::Clip(_));
        if self.nav.focused_pane == Pane::Tracks
            && self.nav.track_selected
            && on_clip
            && self.ask_unfreeze_to_edit(self.nav.track_cursor)
        {
            return;
        }

        // Several clips selected: all of them, after one question.
        if self.nav.focused_pane == Pane::Tracks && on_clip && self.ask_delete_selected() {
            return;
        }

        // What are we deleting? Depends on context.
        if self.nav.focused_pane == Pane::Tracks && self.nav.track_selected {
            // Check if we're on a clip element
            if let crate::state::TrackElement::Clip(clip_idx) = self.nav.track_element {
                if let Some(track) = self.nav.tracks.get(self.nav.track_cursor) {
                    if clip_idx < track.clips.len() {
                        let msg = format!("Delete clip {} on '{}'?  y/n", clip_idx + 1, track.name);
                        dbg::user(&format!("delete request: clip {} on track {}", clip_idx, self.nav.track_cursor));
                        self.nav.confirm_modal.show(ConfirmKind::DeleteClip, &msg);
                        return;
                    }
                }
            }

            // Otherwise delete the track itself
            dbg::user(&format!("delete request: track {}", self.nav.track_cursor));
            self.ask_delete_track();
        } else if self.nav.focused_pane == Pane::Tracks && !self.nav.track_selected {
            // Track not selected but cursor is on it — delete the track
            self.ask_delete_track();
        }
    }

    /// Ask to delete the track under the cursor — saying which effect
    /// loses its key when another track's compressor or vocoder keys off
    /// it.
    fn ask_delete_track(&mut self) {
        let index = self.nav.track_cursor;
        if self.nav.tracks.get(index).is_none_or(|t| t.is_bus()) {
            return;
        }
        if let Some(question) = phosphor_app::sidechain::delete_question(&self.nav.tracks, index) {
            self.nav.confirm_modal.show(ConfirmKind::DeleteTrack, &question);
        }
    }


    /// Carry out whatever the confirmation modal was asking about.
    ///
    /// One dispatcher rather than a `y` handler that knows every kind: the
    /// modal is shared, and the key routing should not grow a branch each
    /// time something else needs a yes.
    pub(crate) fn execute_confirm(&mut self, kind: ConfirmKind) {
        match kind {
            ConfirmKind::DeleteTrack | ConfirmKind::DeleteClip => self.execute_delete(kind),
            ConfirmKind::DeletePreset => self.do_delete_preset(),
            ConfirmKind::DeleteFx => self.remove_fx_at_cursor(),
            ConfirmKind::ReplaceMidiFx => self.replace_midi_fx(),
            ConfirmKind::ReplaceChain => self.replace_chain(),
            ConfirmKind::DeleteSamplerLayer => self.delete_sampler_layer(),
            ConfirmKind::DeleteSamplerZone => self.delete_zone(),
            ConfirmKind::OverwritePreset => {
                let name = std::mem::take(&mut self.nav.preset_modal.pending_name);
                self.do_save_preset(&name);
            }
            ConfirmKind::OverwriteSession => self.overwrite_from_save_picker(),
            ConfirmKind::OpenOverChanges => self.open_past_changes(),
            ConfirmKind::OverwriteKit => {
                let name = std::mem::take(&mut self.nav.preset_modal.pending_name);
                self.do_save_kit(&name);
            }
            ConfirmKind::DeleteKit => self.do_delete_kit(),
            ConfirmKind::RemoveFavourite => self.do_remove_favourite(),
            ConfirmKind::DreamAsk => self.dream_yes(),
            ConfirmKind::ForgetMidiMapping => self.forget_midi_row(),
            ConfirmKind::RemoveLfo => self.remove_lfo_asked(),
            ConfirmKind::ExportMissingSounds => self.export_past_missing_sounds(),
            ConfirmKind::ExportExternal => self.export_past_external(),
            ConfirmKind::OverwriteExport => self.start_export(),
            ConfirmKind::LoadCrashedPlugin => self.release_crashed_plugin(),
            ConfirmKind::OpenCrashCopy => self.open_crash_copy(),
            ConfirmKind::RestoreVersion => self.restore_pending_version(),
            ConfirmKind::DeleteRulerPoint => self.delete_ruler_point(),
            ConfirmKind::PasteRulerPoints => self.paste_ruler_points(),
            ConfirmKind::StampSection => self.stamp_section_here(),
            ConfirmKind::Ungroup => self.ungroup_here(),
            ConfirmKind::Unfreeze => self.unfreeze_and_replay(),
            ConfirmKind::CancelFreeze => self.cancel_freeze(),
            ConfirmKind::BounceInPlace => self.start_bounce(true),
            ConfirmKind::CancelBounce => self.cancel_bounce(),
            ConfirmKind::QuitOverChanges | ConfirmKind::Quit => self.quit_past_changes(),
            ConfirmKind::DeleteCircle => self.delete_circle(),
            ConfirmKind::Unlink => self.unlink_circle(),
            ConfirmKind::MasterTempo => self.take_master_tempo(),
            ConfirmKind::DeleteReturn => self.delete_return_here(),
            ConfirmKind::AimLimiter => self.start_aim(),
            ConfirmKind::AimSquashed => self.apply_pending_aim(),
            ConfirmKind::ResetPitch => self.reset_all_pitch(),
            ConfirmKind::TakeKey => self.take_key_yes(),
            ConfirmKind::ClearLanePoints => self.clear_lane_points_asked(),
            ConfirmKind::DeleteTake => self.delete_take_asked(),
            ConfirmKind::VoiceTrack => self.accept_voice_offer(),
            ConfirmKind::BothOnDevice => self.accept_both_on_device(),
            ConfirmKind::ComputerAudio => self.agree_to_computer_audio(),
            ConfirmKind::ReplaceWithPattern => self.pattern_yes(),
        }
    }

    pub(crate) fn execute_delete(&mut self, kind: ConfirmKind) {
        use crate::debug_log as dbg;
        match kind {
            ConfirmKind::DeleteTrack => {
                let idx = self.nav.track_cursor;
                // A knob being recorded on it: the write finished and its
                // step taken first, so the delete keeps a finished write.
                self.nav.end_writes_on_tracks(&[idx]);
                if let Some(track) = self.nav.tracks.get(idx) {
                    if track.is_bus() { return; }

                    // Undo rebuilds the track's plugins from what it captures,
                    // so they are captured as they sound now.
                    let saved = Box::new(track.with_plugins_read());
                    self.remove_track(idx);
                    self.nav.push_undo_step(
                        crate::state::undo::StateSlice::Track { track_idx: idx, track: Some(saved) },
                        crate::state::undo::StateSlice::Track { track_idx: idx, track: None },
                        "delete track",
                    );
                    dbg::system(&format!("deleted track at index {}", idx));

                    self.status_message = Some(("track deleted (u to undo)".into(), std::time::Instant::now()));
                }
            }
            // One clip or several: the one road a delete of clips takes.
            ConfirmKind::DeleteClip => self.delete_selected_clips(),
            // Presets are not part of the project, so they are not deleted
            // here — `execute_confirm` routes them. Named rather than
            // wildcarded so a new confirmation kind has to be placed on
            // purpose instead of quietly doing nothing.
            ConfirmKind::DeletePreset
            | ConfirmKind::OverwritePreset
            | ConfirmKind::OverwriteKit
            | ConfirmKind::DeleteKit
            | ConfirmKind::RemoveFavourite
            | ConfirmKind::DreamAsk
            | ConfirmKind::OverwriteSession
            | ConfirmKind::OpenOverChanges
            | ConfirmKind::DeleteFx
            | ConfirmKind::ReplaceMidiFx
            | ConfirmKind::ReplaceChain
            | ConfirmKind::DeleteSamplerLayer
            | ConfirmKind::DeleteSamplerZone
            | ConfirmKind::ForgetMidiMapping
            | ConfirmKind::RemoveLfo
            | ConfirmKind::ExportMissingSounds
            | ConfirmKind::ExportExternal
            | ConfirmKind::OverwriteExport
            | ConfirmKind::LoadCrashedPlugin
            | ConfirmKind::OpenCrashCopy
            | ConfirmKind::RestoreVersion
            | ConfirmKind::DeleteRulerPoint
            | ConfirmKind::PasteRulerPoints
            | ConfirmKind::StampSection
            | ConfirmKind::Ungroup
            | ConfirmKind::Unfreeze
            | ConfirmKind::CancelFreeze
            | ConfirmKind::BounceInPlace
            | ConfirmKind::CancelBounce
            | ConfirmKind::QuitOverChanges
            | ConfirmKind::Quit
            | ConfirmKind::DeleteCircle
            | ConfirmKind::Unlink
            | ConfirmKind::MasterTempo
            | ConfirmKind::DeleteReturn
            | ConfirmKind::AimLimiter
            | ConfirmKind::AimSquashed
            | ConfirmKind::ResetPitch
            | ConfirmKind::TakeKey
            | ConfirmKind::ClearLanePoints
            | ConfirmKind::DeleteTake
            | ConfirmKind::VoiceTrack
            | ConfirmKind::BothOnDevice
            | ConfirmKind::ComputerAudio
            | ConfirmKind::ReplaceWithPattern => {}
        }
    }

    // ── Undo / Redo ──

}
