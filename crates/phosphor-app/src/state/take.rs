//! NavState methods: a take landing — a recording pass's commit, or a
//! capture kept with Space+K — merged onto its track as one undo step.

use super::*;

impl NavState {
    /// Whether a take from the engine lands now. When NOT recording and no
    /// grace remains, it is a stale commit from a panic or reset that
    /// would re-add deleted notes or make a phantom clip. Accepted while
    /// recording, or while the grace counter lasts (the final commits of
    /// tracks that just stopped recording).
    #[must_use]
    pub fn accepts_take(&self, is_recording: bool) -> bool {
        is_recording || self.recording_grace > 0
    }

    /// Receive a clip snapshot from the audio thread and add it to the
    /// corresponding TUI track's clip list.
    /// `is_recording` = true when transport is actively recording (snapshots are fresh overdubs).
    /// When NOT recording, snapshots matching the viewed clip are stale (from panic/reset) and ignored.
    /// Returns (mixer_id, count_absorbed) so caller can send RemoveClip commands to audio.
    pub fn receive_clip_snapshot(&mut self, mut snap: phosphor_core::clip::ClipSnapshot, is_recording: bool) -> Option<(usize, usize)> {
        tracing::debug!(
            "clip received: track={} events={} notes={} ticks={}..{} recording={}",
            snap.track_id, snap.event_count, snap.notes.len(),
            snap.start_tick, snap.start_tick + snap.length_ticks, is_recording,
        );

        if !self.accepts_take(is_recording) {
            tracing::debug!("IGNORED: snapshot while not recording (stale from panic/reset)");
            return None;
        }
        // Decrement grace after accepting a post-recording snapshot
        if !is_recording && self.recording_grace > 0 {
            self.recording_grace -= 1;
        }
        // Punched, the take keeps the notes struck inside the brace: the
        // engine records a block either side of it, for the notes it hears
        // a block late. A pass that played nothing inside it lands nothing.
        if let Some(range) = self.landing_punch() {
            super::punch::keep_to(&mut snap, range);
            if snap.notes.is_empty() && snap.controls.is_empty() {
                return None;
            }
        }
        self.land_take(snap)
    }

    /// Land a take on its track: record quantize, merged with every clip it
    /// touches, one undo step. Where a recording pass's commit lands, and
    /// where a capture (Space+K, [`crate::capture`]) lands too — one road,
    /// so a kept phrase and a recorded one cannot come out different.
    /// Returns (mixer_id, count_absorbed) for the caller to resync the
    /// audio thread's copy of the track.
    pub fn land_take(&mut self, snap: phosphor_core::clip::ClipSnapshot) -> Option<(usize, usize)> {
        self.ghost_dirty = true;
        // Find the track index (we need it for clip_view_target fixup)
        let track_idx = self.tracks.iter().position(|t| t.mixer_id == Some(snap.track_id))?;

        // Record quantize: the take's notes snap to the chosen grid on the
        // way in, before the player ever sees them — and two hits pulled
        // onto the same line collapse to the harder one, the same rule the
        // editor's quantize obeys.
        //
        // Played against a grooved clip, the take is first taken back
        // through its groove, so the clip plays it where it was heard —
        // and a record quantize then snaps it to the swung grid. Each
        // note keeps where it was played, for a softer quantize later.
        let mut snap = snap;
        let groove = self.take_groove(track_idx, &snap);
        if let Some(g) = groove {
            super::groove::unswing(&g, &mut snap.notes, snap.start_tick, &self.tempo);
        }
        if let Some(grid) = self.clip_view.piano_roll.record_quantize {
            let all: Vec<usize> = (0..snap.notes.len()).collect();
            crate::note_tools::quantize(&mut snap.notes, &all, crate::note_tools::Quantize::of_grid(grid), snap.length_ticks);
        }

        // Every accepted commit is one take on the undo stack — the layer
        // `u` peels while the transport is still recording, and the same
        // layer it peels after the stop. One rule for both, so the habit a
        // player learns while jamming does not change meaning when they
        // stop. Committed below, after the merge.
        // An overdub inside a linked copy is the group's: every copy takes
        // it, in the same undo step.
        let into = self.take_into_link(track_idx, snap.start_tick, snap.start_tick + snap.length_ticks);
        // The linked clips it might land on instead, to say so if it makes
        // one of them a clip of its own.
        let linked = self.linked_on(track_idx);
        let undo_before = self.undo_checkpoint(match into {
            Some((clip_idx, ..)) => self.clip_edit_scope(track_idx, clip_idx),
            None => crate::state::undo::UndoScope::TrackClips { track_idx },
        });

        let mut absorbed_count = 0usize;
        let landed_start;
        {
            let tempo = std::sync::Arc::clone(&self.tempo);
            let track = &mut self.tracks[track_idx];
            let ppq = phosphor_core::transport::Transport::PPQ;
            let snap_end = snap.start_tick + snap.length_ticks;

            // The bars the take will occupy: its own range, widened by every
            // clip it touches. *Overlap*, not containment — recording over
            // half an older clip merges the whole clip, because two clips on
            // the same bars is the one thing the timeline never holds; the
            // move, stretch and paste operations all enforce the same law.
            let touches = |c: &Clip| super::groove::take_touches(c, &snap);
            // A take onto one looped clip and nothing else folds into its
            // loop, the clip starting where it did — when it starts in the
            // clip, or within the same beat's grace `touches` gives. One
            // with a lead-in of its own, or that reaches another clip,
            // lays every loop it touches out first: music outside a loop
            // is not that loop's to fold.
            let mut touched = track.clips.iter().filter(|c| touches(c));
            let fold_into = match (touched.next(), touched.next()) {
                (Some(only), None) if snap.start_tick >= only.start_tick - ppq => {
                    only.loop_ticks.map(|period| (only.start_tick, period))
                }
                _ => None,
            };
            if fold_into.is_none() {
                track.clips.iter_mut().filter(|c| touches(c)).for_each(|c| c.unroll());
            }
            let mut union_start = snap.start_tick;
            let mut union_end = snap_end;
            for c in track.clips.iter().filter(|c| touches(c)) {
                union_start = union_start.min(c.start_tick);
                union_end = union_end.max(c.start_tick + c.length_ticks);
            }
            if let Some((start, _)) = fold_into {
                union_start = start;
            }
            let union_len = (union_end - union_start).max(1);

            // Absorb every touched clip, carrying its notes — and the notes
            // it was hiding under a trim, and its recorded controllers —
            // into the union's coordinates.
            let mut all_notes = Vec::new();
            let mut all_hidden = Vec::new();
            let mut all_controls = Vec::new();
            track.clips.retain(|c| {
                if !touches(c) {
                    return true;
                }
                tracing::debug!(
                    "  absorbing clip #{}: tick {}..{} into union {}..{}",
                    c.number, c.start_tick, c.start_tick + c.length_ticks,
                    union_start, union_end
                );
                // Merged into the groove they all play, the notes stay as
                // drawn; merged straight, each clip's are written in as
                // they were heard. Either way the clip sounds as they did.
                let notes = if groove.is_some() { std::borrow::Cow::Borrowed(c.notes.as_slice()) } else { c.heard_notes(&tempo) };
                for n in notes.iter() {
                    let mut n = n.clone();
                    n.start_tick += c.start_tick - union_start;
                    all_notes.push(n);
                }
                for mut n in c.hidden_notes.clone() {
                    n.start_tick += c.start_tick - union_start;
                    all_hidden.push(n);
                }
                for mut e in c.controls.clone() {
                    e.tick += c.start_tick - union_start;
                    all_controls.push(e);
                }
                absorbed_count += 1;
                false
            });

            // The take's own notes and controllers, into the same
            // coordinates — folded into the loop when there is one.
            let shift = snap.start_tick - union_start;
            let take_notes: Vec<_> = snap.notes.into_iter().map(|mut n| {
                n.start_tick += shift;
                n
            }).collect();
            let take_controls: Vec<_> = snap.controls.into_iter().map(|mut e| {
                e.tick += shift;
                e
            }).collect();

            // One clip for the whole union.
            let beats = (union_len as f64 / ppq as f64).ceil() as u16;
            tracing::debug!(
                "  take clip: tick {} len {} ({} notes, absorbed {})",
                union_start, union_len, all_notes.len() + take_notes.len(), absorbed_count
            );
            track.clips.push(Clip {
                number: track.clips.len() + 1,
                width: beats.max(2),
                has_content: true,
                start_tick: union_start,
                length_ticks: union_len,
                notes: all_notes,
                hidden_notes: all_hidden,
                controls: all_controls,
                audio: None,
                loop_ticks: fold_into.map(|(_, period)| period),
                link: into.filter(|&(_, span, _)| span == (union_start, union_len)).map(|(.., id)| id),
                groove,
                // A take on a pattern clip prints it: its notes stay, with
                // the performance over them, and are edited by hand now.
                pattern: None,
            });
            if let Some(clip) = track.clips.last_mut() {
                clip.fold_in(take_notes, take_controls);
            }
            landed_start = union_start;
        }
        // Numbered by where they sit in the song, the new clip among them.
        let reordered = self.order_track_clips(track_idx);

        // Absorption may have shortened the clip list out from under the
        // cursor and the clip view.
        self.clamp_clip_selection(track_idx);
        let clips = &self.tracks[track_idx].clips;
        let landed = clips.iter().position(|c| c.start_tick == landed_start).unwrap_or(clips.len() - 1);
        self.spread_link(track_idx, landed);
        let take = &self.tracks[track_idx].clips[landed];
        self.take_left_link = match take.link {
            Some(_) => None,
            None => super::clip_link::take_left_words(&linked, (take.start_tick, take.start_tick + take.length_ticks)),
        };

        // The take goes on the stack. An empty pass never gets here — the
        // recorder commits nothing when nothing was played — and if one
        // somehow did, the checkpoint would see no change and push nothing.
        self.commit_undo_take(undo_before);

        // Return absorption info so caller can sync removed clips to audio —
        // and a list put in song order, whose engine copy is in the old one.
        if absorbed_count > 0 || reordered {
            Some((snap.track_id, absorbed_count))
        } else {
            None
        }
    }
}
