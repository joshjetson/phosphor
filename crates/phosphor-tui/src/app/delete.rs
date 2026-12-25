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

        // A clip of a frozen track is in its frozen audio.
        let on_clip = matches!(self.nav.track_element, crate::state::TrackElement::Clip(_));
        if self.nav.focused_pane == Pane::Tracks
            && self.nav.track_selected
            && on_clip
            && self.ask_unfreeze_to_edit(self.nav.track_cursor)
        {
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
            if let Some(track) = self.nav.tracks.get(self.nav.track_cursor) {
                if !track.is_bus() {
                    let msg = format!("Delete track '{}'?  y/n", track.name);
                    dbg::user(&format!("delete request: track {}", self.nav.track_cursor));
                    self.nav.confirm_modal.show(ConfirmKind::DeleteTrack, &msg);
                }
            }
        } else if self.nav.focused_pane == Pane::Tracks && !self.nav.track_selected {
            // Track not selected but cursor is on it — delete the track
            if let Some(track) = self.nav.tracks.get(self.nav.track_cursor) {
                if !track.is_bus() {
                    let msg = format!("Delete track '{}'?  y/n", track.name);
                    self.nav.confirm_modal.show(ConfirmKind::DeleteTrack, &msg);
                }
            }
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
            ConfirmKind::ForgetMidiMapping => self.forget_midi_row(),
            ConfirmKind::RemoveLfo => self.remove_lfo_asked(),
            ConfirmKind::ExportMissingSounds => self.export_past_missing_sounds(),
            ConfirmKind::OverwriteExport => self.start_export(),
            ConfirmKind::LoadCrashedPlugin => self.release_crashed_plugin(),
            ConfirmKind::OpenCrashCopy => self.open_crash_copy(),
            ConfirmKind::RestoreVersion => self.restore_pending_version(),
            ConfirmKind::DeleteRulerPoint => self.delete_ruler_point(),
            ConfirmKind::PasteRulerPoints => self.paste_ruler_points(),
            ConfirmKind::StampSection => self.stamp_section_here(),
            ConfirmKind::Ungroup => self.ungroup_here(),
            ConfirmKind::Unfreeze => self.unfreeze_current(),
            ConfirmKind::CancelFreeze => self.cancel_freeze(),
            ConfirmKind::QuitOverChanges | ConfirmKind::Quit => self.quit_past_changes(),
            ConfirmKind::DeleteCircle => self.delete_circle(),
            ConfirmKind::Unlink => self.unlink_circle(),
        }
    }

    pub(crate) fn execute_delete(&mut self, kind: ConfirmKind) {
        use crate::debug_log as dbg;
        match kind {
            ConfirmKind::DeleteTrack => {
                let idx = self.nav.track_cursor;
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
            ConfirmKind::DeleteClip => {
                if let crate::state::TrackElement::Clip(clip_idx) = self.nav.track_element {
                    let track_idx = self.nav.track_cursor;
                    let mut deleted_mixer_id = None;
                    let mut remaining = 0usize;

                    let undo_before = self.nav.undo_checkpoint(
                        crate::state::undo::UndoScope::TrackClips { track_idx },
                    );
                    if let Some(track) = self.nav.tracks.get_mut(track_idx) {
                        if clip_idx < track.clips.len() {
                            // Remove from audio thread
                            if let Some(mixer_id) = track.mixer_id {
                                let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::RemoveClip {
                                    track_id: mixer_id,
                                    clip_index: clip_idx,
                                });
                                deleted_mixer_id = Some(mixer_id);
                            }

                            track.clips.remove(clip_idx);
                            dbg::system(&format!("deleted clip {} on track {}", clip_idx, track_idx));
                            remaining = track.clips.len();
                        }
                    }
                    self.nav.commit_undo(undo_before, "delete clip");

                    // Only proceed if we actually deleted something
                    if deleted_mixer_id.is_some() || remaining > 0 || self.nav.tracks.get(track_idx).map(|t| t.clips.is_empty()).unwrap_or(false) {
                        // Drain pending clip snapshots for the deleted track's mixer
                        // so a recording commit doesn't re-add the clip
                        if let Some(mid) = deleted_mixer_id {
                            let mut keep = Vec::new();
                            while let Ok(snap) = self.clip_rx.try_recv() {
                                if snap.track_id == mid {
                                    dbg::system(&format!("discarded snapshot for track {} after clip delete", snap.track_id));
                                } else {
                                    keep.push(snap);
                                }
                            }
                            let is_recording = self.engine.transport.is_recording();
                            for snap in keep {
                                self.receive_take(snap, is_recording);
                            }
                        }

                        // Select adjacent clip instead of falling back to Label
                        if remaining > 0 && clip_idx < remaining {
                            self.nav.track_element = crate::state::TrackElement::Clip(clip_idx);
                            self.nav.open_clip_view(track_idx, clip_idx);
                        } else if remaining > 0 {
                            let prev = remaining - 1;
                            self.nav.track_element = crate::state::TrackElement::Clip(prev);
                            self.nav.open_clip_view(track_idx, prev);
                        } else {
                            self.nav.track_element = crate::state::TrackElement::Label;
                            self.nav.clip_view_visible = false;
                            self.nav.clip_view_target = None;
                        }
                        self.status_message = Some(("clip deleted (u to undo)".into(), std::time::Instant::now()));
                    }
                }
            }
            // Presets are not part of the project, so they are not deleted
            // here — `execute_confirm` routes them. Named rather than
            // wildcarded so a new confirmation kind has to be placed on
            // purpose instead of quietly doing nothing.
            ConfirmKind::DeletePreset
            | ConfirmKind::OverwritePreset
            | ConfirmKind::OverwriteKit
            | ConfirmKind::DeleteKit
            | ConfirmKind::OverwriteSession
            | ConfirmKind::OpenOverChanges
            | ConfirmKind::DeleteFx
            | ConfirmKind::ReplaceMidiFx
            | ConfirmKind::DeleteSamplerLayer
            | ConfirmKind::DeleteSamplerZone
            | ConfirmKind::ForgetMidiMapping
            | ConfirmKind::RemoveLfo
            | ConfirmKind::ExportMissingSounds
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
            | ConfirmKind::QuitOverChanges
            | ConfirmKind::Quit
            | ConfirmKind::DeleteCircle
            | ConfirmKind::Unlink => {}
        }
    }

    // ── Undo / Redo ──

}
