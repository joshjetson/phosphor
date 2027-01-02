//! The section clipboard: the loop brace as a pair of scissors.
//!
//! `y` in the loop editor lifts what is between the markers — every
//! instrument track at once, notes and recorded controllers alike — and
//! `p` drops it at the brace, wherever the brace has been moved to since.
//! `x` lifts and removes. The grammar is the app's own yank/paste,
//! and it maps one-to-one onto a future hardware COPY button: the brace
//! is both the selection and the destination cursor, so the whole gesture
//! is "mark it, move, stamp it" — and stamping twice lays two copies,
//! because the paste leapfrogs the brace forward by its own length.
//!
//! Notes belong to the section when their **onset** is inside it — the
//! same rule the recorder lives by — and are cut at its end, as a time
//! selection's copy cuts them in Ableton and a marquee's in Logic: what
//! travels is what is heard between the markers, so a sixteenth lifted
//! for a fill stamps a sixteenth, not a bar's worth of ringing tails that
//! pile up under the next stamp. A note that started before the brace is
//! not this section's to take; a cut ends it at the brace's start, as the
//! razor ends a note it cuts across — and so does a stamp, on a track it
//! lays notes on, where the new notes take over. A stamp carrying nothing
//! for a track leaves the notes ringing through on it alone: a drum fill
//! stamped over a held pad must not choke the pad.
//!
//! Whole sections (the ruler's sections row: swap, copy, stamp, delete)
//! are musical units, not slices of time: their notes travel whole, tails
//! and all, and nothing ringing in from before is ended ([`Edges`]).
//!
//! The chord track travels with the notes: a section carries the chords
//! that begin inside it, led by the one in force at its start, so a
//! chorus pasted elsewhere brings its harmony along — and a track
//! following the chord track plays the chorus there as it did here.
//!
//! Recordings are cut at the brace instead, the way a razor cuts audio in
//! any DAW: what lies between the markers travels, every take with it, and
//! a cut leaves the clip's outside parts where they were. Pasting audio
//! never layers — two takes summed are not a take — so on an audio track
//! both `p` and `P` clear the stretch the section lands on first.

use phosphor_core::clip::{ClipEvent, NoteSnapshot};

use super::{Clip, NavState};

/// One track's share of a lifted section. Ticks are relative to the
/// section's start.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionTrack {
    /// The track, by identity (its mixer id), not by row: grouping,
    /// ungrouping and undo add and take away rows between the lift and the
    /// paste, and the music must land on the track it came from.
    pub track_id: usize,
    pub notes: Vec<NoteSnapshot>,
    pub controls: Vec<ClipEvent>,
    /// An audio track's recordings between the markers, cut at them, each
    /// clip starting at its tick from the section's start.
    pub audio: Vec<Clip>,
}

/// A lifted section: its length, every track's contents, and the set of
/// tracks (by mixer id) that were in scope when it was lifted. The scope
/// matters to the replace paste: a track that was silent inside the brace
/// pastes its silence — the section is a slab of time, not a sparse note
/// bag.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionClipboard {
    pub len_ticks: i64,
    pub tracks: Vec<SectionTrack>,
    pub scope: Vec<usize>,
    /// The chord track's share, ticks from the section's start. Empty when
    /// the song had no chords there.
    pub chords: Vec<crate::chords::ChordPoint>,
    /// The automation lanes' share, as the chords' is: a section moved or
    /// stamped takes its curves along. See [`crate::envelope::sections`].
    pub lanes: Vec<crate::envelope::sections::SectionLane>,
    /// How its edges treat the notes that cross them, as it was lifted —
    /// and so as it lands.
    pub edges: Edges,
}

/// How a section's edges treat the notes that cross them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edges {
    /// The loop brace's: a slice of time. A note lifted is cut at the end;
    /// a cut ends the notes ringing into it, and a stamp ends them on the
    /// tracks it lays notes on.
    Cut,
    /// A whole section's: notes travel whole and nothing ringing is ended.
    Whole,
}

impl SectionClipboard {
    /// Total notes held, for the flash line.
    #[must_use]
    pub fn note_count(&self) -> usize {
        self.tracks.iter().map(|t| t.notes.len()).sum()
    }

    /// Pieces of recording held, for the flash line.
    #[must_use]
    pub fn recording_count(&self) -> usize {
        self.tracks.iter().map(|t| t.audio.len()).sum()
    }

    /// Lanes whose curve moves inside the stretch, for the flash line. A
    /// lane that only holds a value across it rides along, uncounted.
    #[must_use]
    pub fn moving_lanes(&self) -> usize {
        self.lanes.iter().filter(|l| !l.flat).count()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chords.is_empty()
            && self.moving_lanes() == 0
            && self.tracks.iter().all(|t| t.notes.is_empty() && t.controls.is_empty() && t.audio.is_empty())
    }
}

/// Whether a row holds music a section carries: an instrument or audio
/// track wired to the engine. A group's or a bus's clips are never heard.
fn holds_music(track: &super::TrackState) -> bool {
    track.mixer_id.is_some() && !track.is_group() && !track.is_bus()
}

impl NavState {
    /// The row of the track with mixer id `id`, if it is one a section
    /// lands on.
    fn music_row(&self, id: usize) -> Option<usize> {
        self.tracks.iter().position(|t| t.mixer_id == Some(id)).filter(|&i| holds_music(&self.tracks[i]))
    }

    /// Lift the contents of `[start, end)` from every instrument track, as
    /// the loop brace lifts them ([`Edges::Cut`]).
    #[must_use]
    pub fn yank_section(&self, start: i64, end: i64) -> SectionClipboard {
        self.yank_section_with(start, end, Edges::Cut)
    }

    /// [`Self::yank_section`] with the edges `edges`.
    #[must_use]
    pub fn yank_section_with(&self, start: i64, end: i64, edges: Edges) -> SectionClipboard {
        let mut tracks = Vec::new();
        for track in self.tracks.iter() {
            let Some(track_id) = track.mixer_id.filter(|_| holds_music(track)) else { continue };
            let mut notes = Vec::new();
            let mut controls = Vec::new();
            let audio: Vec<Clip> = track
                .clips
                .iter()
                .filter_map(|c| super::audio_clip::cut(c, start, end, &self.tempo))
                .map(|mut piece| {
                    piece.start_tick -= start;
                    piece
                })
                .collect();
            // What each clip plays, repeats and all: a looped clip's
            // section is the music heard there, a groove's swing written
            // into it.
            for clip in &track.clips {
                let mut heard: Vec<NoteSnapshot> = clip.tiled_notes().collect();
                clip.swing(&mut heard, &self.tempo);
                for mut n in heard {
                    let abs = clip.start_tick + n.start_tick;
                    if abs >= start && abs < end {
                        n.start_tick = abs - start;
                        if edges == Edges::Cut {
                            n.duration_ticks = n.duration_ticks.min(end - abs).max(1);
                        }
                        notes.push(n);
                    }
                }
                let mut lift = |mut e: ClipEvent| {
                    let abs = clip.start_tick + e.tick;
                    if abs >= start && abs < end {
                        e.tick = abs - start;
                        controls.push(e);
                    }
                };
                // A clip that does not loop is lifted as it always was,
                // every controller it holds; a looped one as it plays.
                if clip.loop_ticks.is_some() {
                    clip.tiled_controls().for_each(&mut lift);
                } else {
                    clip.controls.iter().copied().for_each(&mut lift);
                }
            }
            if !notes.is_empty() || !controls.is_empty() || !audio.is_empty() {
                tracks.push(SectionTrack { track_id, notes, controls, audio });
            }
        }
        let scope = self.tracks.iter().filter(|t| holds_music(t)).filter_map(|t| t.mixer_id).collect();
        SectionClipboard {
            len_ticks: (end - start).max(1),
            tracks,
            scope,
            chords: self.chords.lift(start, end),
            lanes: self.yank_lanes(start, end),
            edges,
        }
    }

    /// Remove the contents of `[start, end)` from every instrument track,
    /// by the same onset rule the yank uses, as the loop brace cuts them
    /// ([`Edges::Cut`]). Clips stay where they are — an emptied clip is
    /// still the container the player laid down. Returns the indices of
    /// the tracks that changed.
    pub fn remove_section(&mut self, start: i64, end: i64) -> Vec<usize> {
        self.remove_section_with(start, end, Edges::Cut)
    }

    /// [`Self::remove_section`] with the edges `edges`.
    pub fn remove_section_with(&mut self, start: i64, end: i64, edges: Edges) -> Vec<usize> {
        self.chords.clear(start, end);
        self.remove_lanes(start, end);
        let indices: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| holds_music(t))
            .map(|(i, _)| i)
            .collect();
        indices
            .into_iter()
            .filter(|&i| self.remove_section_on(i, start, end, edges == Edges::Cut))
            .collect()
    }

    /// Drop a lifted section at `at`. Returns the tracks that changed.
    ///
    /// `replace` is the field's consensus default — the OP-1's drop, the
    /// Octatrack's paste, Reaper's razor all clear the span they land on,
    /// and only the span: what was under the stamp goes, what is beside
    /// it stays. A replace clears every track the lift had in scope, so a
    /// track that was silent inside the brace stamps its silence — the
    /// section is a slab of time. The merge variant (`P`) layers instead,
    /// the MPC MERGE / Renoise mix-paste. Either way, spans that overlap
    /// existing clips are absorbed into one union clip, keeping the
    /// clips-never-overlap invariant the whole timeline leans on.
    pub fn paste_section(&mut self, section: &SectionClipboard, at: i64, replace: bool) -> Vec<usize> {
        // The chords go down over a cleared span, on a merge too: two
        // harmonies cannot sound at once the way two parts can, and the
        // lifted chords — led by the one in force at the section's start —
        // are the whole of the stretch's harmony. A replace of a section
        // that had none stamps that too: the stretch is left with no
        // chords of its own, not the old ones under new notes.
        if replace || !section.chords.is_empty() {
            self.chords.clear(at, at + section.len_ticks);
            self.chords.lay(&section.chords, at);
        }
        // The curves go down with a replace — a slab of time — and a layer
        // leaves the lanes it lands on as they are.
        if replace {
            self.paste_lanes(&section.lanes, at, section.len_ticks);
        }
        let mut touched = Vec::new();
        if replace {
            for &id in &section.scope {
                let Some(track_idx) = self.music_row(id) else { continue };
                // Notes ringing in are ended only where new notes land.
                let lays = section.tracks.iter().any(|t| t.track_id == id && !t.notes.is_empty());
                let ends = section.edges == Edges::Cut && lays;
                let cleared = self.remove_section_on(track_idx, at, at + section.len_ticks, ends);
                if cleared && !touched.contains(&track_idx) {
                    touched.push(track_idx);
                }
            }
        }
        for part in &section.tracks {
            // The track it was lifted from, wherever its row is now; one
            // deleted since takes nothing.
            let Some(track_idx) = self.music_row(part.track_id) else { continue };
            // Each part goes only where it can play: a recording on a synth
            // or notes on an audio track would be kept and never heard.
            let audio_track = self.tracks[track_idx].is_audio();
            // Recordings first: they clear what they land on, layering or
            // not, and go down as the clips they were cut into.
            if !part.audio.is_empty() && audio_track {
                self.remove_section_on(track_idx, at, at + section.len_ticks, false);
                let track = &mut self.tracks[track_idx];
                for piece in &part.audio {
                    let mut piece = piece.clone();
                    piece.start_tick += at;
                    track.clips.push(piece);
                }
                track.order_clips();
                if !touched.contains(&track_idx) {
                    touched.push(track_idx);
                }
            }
            if (part.notes.is_empty() && part.controls.is_empty()) || audio_track {
                continue;
            }
            let track = &mut self.tracks[track_idx];
            // The pasted span must cover every note it carries, tail
            // included — a note that rings past the section edge needs a
            // clip long enough to hold it.
            let content_end = part
                .notes
                .iter()
                .map(NoteSnapshot::end_tick)
                .chain(part.controls.iter().map(|e| e.tick + 1))
                .max()
                .unwrap_or(section.len_ticks)
                .max(section.len_ticks);
            let span = (at, at + content_end);

            // Union with everything the span touches.
            let mut union_start = span.0;
            let mut union_end = span.1;
            let mut union = super::clip_union::Union::default();
            let overlaps = |c: &Clip, s: i64, e: i64| c.start_tick < e && c.start_tick + c.length_ticks > s;
            for c in track.clips.iter() {
                if overlaps(c, span.0, span.1) {
                    union_start = union_start.min(c.start_tick);
                    union_end = union_end.max(c.start_tick + c.length_ticks);
                }
            }
            // A looped clip the paste lands on is laid out first: the
            // union is one clip of real notes.
            track.clips.iter_mut().filter(|c| overlaps(c, span.0, span.1)).for_each(|c| c.unroll());
            track.clips.retain(|c| {
                if !overlaps(c, span.0, span.1) {
                    return true;
                }
                // As heard: the union plays straight, so a groove is
                // written into the notes it swung.
                union.absorb(c, union_start, &self.tempo, false);
                false
            });

            // The pasted material, in union coordinates.
            let shift = at - union_start;
            union.notes.extend(part.notes.iter().map(|n| NoteSnapshot { start_tick: n.start_tick + shift, ..n.clone() }));
            union.controls.extend(part.controls.iter().map(|e| ClipEvent { tick: e.tick + shift, ..*e }));
            track.clips.push(Clip {
                number: track.clips.len() + 1,
                ..union.into_clip(union_start, union_end - union_start, None)
            });
            // In time order and numbered so: the clips' labels are their
            // numbers, and a paste that sorted without renumbering read
            // 1, 3, 4, 2 along the lane after a section swap.
            track.order_clips();
            if !touched.contains(&track_idx) {
                touched.push(track_idx);
            }
        }
        touched
    }

    /// [`Self::remove_section`]'s single-track half; with `end_ringing`, a
    /// note from before that rings into the span ends at its start. Returns
    /// whether anything went.
    fn remove_section_on(&mut self, track_idx: usize, start: i64, end: i64, end_ringing: bool) -> bool {
        let map = std::sync::Arc::clone(&self.tempo);
        let Some(track) = self.tracks.get_mut(track_idx) else { return false };
        let mut changed = false;
        // A recording across the brace is cut at its edges: what is outside
        // stays where it was, what is inside goes.
        let crossed = |c: &Clip| c.audio.is_some() && c.start_tick < end && start < c.start_tick + c.length_ticks;
        if track.clips.iter().any(crossed) {
            let mut kept = Vec::with_capacity(track.clips.len() + 1);
            for clip in std::mem::take(&mut track.clips) {
                if crossed(&clip) {
                    let clip_end = clip.start_tick + clip.length_ticks;
                    kept.extend(super::audio_clip::cut(&clip, clip.start_tick, start, &map));
                    kept.extend(super::audio_clip::cut(&clip, end, clip_end, &map));
                } else {
                    kept.push(clip);
                }
            }
            for (i, c) in kept.iter_mut().enumerate() {
                c.number = i + 1;
            }
            track.clips = kept;
            changed = true;
        }
        for clip in &mut track.clips {
            // The scissors cut what is heard: a looped clip they reach has
            // its repeats laid out as notes before any are taken.
            let unrolled = clip.loop_ticks.is_some() && clip.start_tick < end && start < clip.start_tick + clip.length_ticks;
            if unrolled {
                clip.unroll();
            }
            let before = clip.notes.len() + clip.controls.len();
            clip.notes.retain(|n| {
                let abs = clip.start_tick + n.start_tick;
                abs < start || abs >= end
            });
            // A note from before the brace that rings into it ends at the
            // brace's start: the stretch is left silent, as the razor leaves
            // the far side of a cut.
            let mut shortened = false;
            for n in clip.notes.iter_mut().filter(|_| end_ringing) {
                let abs = clip.start_tick + n.start_tick;
                if abs < start && abs + n.duration_ticks > start {
                    n.duration_ticks = start - abs;
                    shortened = true;
                }
            }
            clip.controls.retain(|e| {
                let abs = clip.start_tick + e.tick;
                abs < start || abs >= end
            });
            // A linked copy the scissors cut is a clip of its own: the cut
            // is this place's, not every copy's.
            if unrolled || shortened || clip.notes.len() + clip.controls.len() != before {
                clip.link = None;
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::transport::Transport;

    const BAR: i64 = Transport::PPQ * 4;

    fn nav_with_two_tracks() -> NavState {
        let mut nav = NavState::new(Vec::new());
        for k in 0..2usize {
            let mut track = crate::state::TrackState::new(
                "t",
                0,
                false,
                phosphor_core::project::TrackKind::Instrument,
                vec![],
            );
            track.mixer_id = Some(k);
            nav.tracks.push(track);
        }
        nav
    }

    fn clip(start: i64, len: i64, notes: Vec<NoteSnapshot>) -> Clip {
        Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick: start,
            length_ticks: len,
            notes,
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
        }
    }

    fn note(pitch: u8, start_tick: i64) -> NoteSnapshot {
        NoteSnapshot::new(pitch, 100, start_tick, 240)
    }

    /// The onset rule: a note starting inside travels, cut at the brace's
    /// end; a note starting before the brace stays behind.
    #[test]
    fn yank_takes_onsets_cut_at_the_end() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR * 2, vec![
            // Starts before the section, rings into it: stays.
            NoteSnapshot::new(48, 100, 0, BAR),
            // Starts inside, rings past the end: travels, cut there.
            NoteSnapshot::new(60, 100, BAR / 2, BAR),
        ]));
        let s = nav.yank_section(BAR / 4, BAR);
        assert_eq!(s.note_count(), 1);
        assert_eq!(s.tracks[0].notes[0].note, 60);
        assert_eq!(s.tracks[0].notes[0].start_tick, BAR / 2 - BAR / 4, "not re-based");
        assert_eq!(s.tracks[0].notes[0].duration_ticks, BAR / 2, "the tail rang past the brace");
    }

    /// A cut leaves the brace silent: a note from before it that rang into
    /// it now ends at its start, and one that starts after it is left be.
    #[test]
    fn a_cut_ends_the_notes_that_ring_into_it() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR * 2, vec![NoteSnapshot::new(48, 100, 0, BAR), note(50, BAR + 480)]));
        assert_eq!(nav.remove_section(BAR / 2, BAR), vec![0]);
        let notes = &nav.tracks[0].clips[0].notes;
        assert_eq!(notes.len(), 2);
        assert_eq!((notes[0].note, notes[0].duration_ticks), (48, BAR / 2), "the ringing note ran on into the cut");
        assert_eq!((notes[1].note, notes[1].duration_ticks), (50, 240));
    }

    /// Yank reaches across every instrument track at once.
    #[test]
    fn yank_spans_the_tracks() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR, vec![note(60, 0)]));
        nav.tracks[1].clips.push(clip(0, BAR, vec![note(36, 480)]));
        let s = nav.yank_section(0, BAR);
        assert_eq!(s.tracks.len(), 2);
        assert_eq!(s.note_count(), 2);
    }

    /// Remove takes exactly what yank would have taken, and the clips —
    /// containers, not contents — stay.
    #[test]
    fn remove_mirrors_yank() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR * 2, vec![note(60, 0), note(64, BAR), note(67, BAR + 480)]));
        let touched = nav.remove_section(BAR, BAR * 2);
        assert_eq!(touched, vec![0]);
        let c = &nav.tracks[0].clips[0];
        assert_eq!(c.notes.len(), 1);
        assert_eq!(c.notes[0].note, 60);
        assert_eq!(nav.tracks[0].clips.len(), 1, "the container went with the contents");
    }

    /// Paste into empty space builds one clip holding the section.
    #[test]
    fn paste_into_silence_builds_a_clip() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR, vec![note(60, 240)]));
        let s = nav.yank_section(0, BAR);
        let touched = nav.paste_section(&s, BAR * 4, false);
        assert_eq!(touched, vec![0]);
        let pasted = nav.tracks[0].clips.iter().find(|c| c.start_tick == BAR * 4).expect("no clip landed");
        assert_eq!(pasted.notes.len(), 1);
        assert_eq!(pasted.notes[0].start_tick, 240, "the note moved inside the section");
        assert_eq!(pasted.length_ticks, BAR);
    }

    /// Paste onto existing material merges into one clip — the timeline's
    /// no-overlap invariant survives any paste.
    #[test]
    fn paste_onto_material_merges_and_never_overlaps() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR, vec![note(60, 0)]));
        nav.tracks[0].clips.push(clip(BAR * 2, BAR, vec![note(72, 0)]));
        let s = nav.yank_section(0, BAR);
        // Land it half over the second clip.
        let _ = nav.paste_section(&s, BAR * 2 - BAR / 2, false);
        let clips = &nav.tracks[0].clips;
        for (i, a) in clips.iter().enumerate() {
            for b in clips.iter().skip(i + 1) {
                assert!(
                    a.start_tick + a.length_ticks <= b.start_tick
                        || b.start_tick + b.length_ticks <= a.start_tick,
                    "paste left overlapping clips: {clips:?}"
                );
            }
        }
        // Both the old note and the pasted one live in the union.
        let union = clips.iter().find(|c| c.start_tick == BAR * 2 - BAR / 2 || c.start_tick == BAR * 2).map_or_else(
            || clips.last().unwrap(),
            |c| c,
        );
        let pitches: Vec<u8> = union.notes.iter().map(|n| n.note).collect();
        assert!(pitches.contains(&72), "the old note was lost in the merge");
        assert!(pitches.contains(&60), "the pasted note is missing");
    }

    /// A sub-bar section pastes at its exact length — a quarter of a bar
    /// lifted is a quarter of a bar dropped.
    #[test]
    fn a_quarter_bar_section_travels_at_size() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR, vec![note(60, 0), note(62, 240)]));
        let s = nav.yank_section(0, BAR / 4);
        assert_eq!(s.len_ticks, BAR / 4);
        assert_eq!(s.note_count(), 2);
        let _ = nav.paste_section(&s, BAR * 2, false);
        let pasted = nav.tracks[0].clips.iter().find(|c| c.start_tick == BAR * 2).unwrap();
        // The clip is long enough for the note tails, and no longer.
        assert!(pasted.length_ticks >= 240 + 240);
        assert!(pasted.length_ticks <= BAR / 2, "a quarter-bar section pasted fat: {}", pasted.length_ticks);
    }

    /// The owner's fill: a sixteenth of drums stamped at the end of bar 8
    /// over a pad held through it. The drum track's notes ringing into the
    /// stamp end there, where the new hits take over; the pad, which the
    /// stamp carries nothing for, rings on untouched. A cut ends both.
    #[test]
    fn a_stamp_ends_ringing_notes_only_where_it_lays_notes() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR * 8, vec![NoteSnapshot::new(36, 100, 0, BAR / 16), NoteSnapshot::new(42, 100, 7 * BAR + BAR / 2, BAR / 2)]));
        nav.tracks[1].clips.push(clip(0, BAR * 8, vec![NoteSnapshot::new(60, 90, 7 * BAR, BAR)]));
        let fill = nav.yank_section(0, BAR / 16);
        let _ = nav.paste_section(&fill, 7 * BAR + 3 * BAR / 4, true);
        let len = |nav: &NavState, track: usize, pitch: u8| {
            nav.tracks[track].clips.iter().flat_map(|c| c.notes.iter()).find(|n| n.note == pitch).map(|n| n.duration_ticks)
        };
        assert_eq!(len(&nav, 1, 60), Some(BAR), "the stamp choked the pad it carried nothing for");
        assert_eq!(len(&nav, 0, 42), Some(BAR / 4), "the drums' own ringing note rang on under the fill");
        let _ = nav.remove_section(7 * BAR + BAR / 2, 8 * BAR);
        assert_eq!(len(&nav, 1, 60), Some(BAR / 2), "a cut left the pad ringing through the silence");
    }

    /// A note ringing past the section's end is cut there: a sixteenth
    /// lifted stamps a sixteenth, and stamps laid side by side never ring
    /// into each other.
    #[test]
    fn a_ringing_tail_is_cut_at_the_brace() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR * 2, vec![NoteSnapshot::new(60, 100, 100, BAR)]));
        let s = nav.yank_section(0, BAR / 16);
        assert_eq!(s.tracks[0].notes[0].duration_ticks, BAR / 16 - 100);
        for k in 0..4 {
            let _ = nav.paste_section(&s, BAR * 4 + k * BAR / 16, true);
        }
        let stamps: Vec<&Clip> = nav.tracks[0].clips.iter().filter(|c| c.start_tick >= BAR * 4).collect();
        assert_eq!(stamps.len(), 4, "each stamp is a clip of its own, side by side");
        for (k, c) in stamps.iter().enumerate() {
            assert_eq!((c.start_tick, c.length_ticks), (BAR * 4 + k as i64 * BAR / 16, BAR / 16));
            assert_eq!(c.notes.len(), 1);
            assert_eq!(c.notes[0].duration_ticks, BAR / 16 - 100, "a stamp rang into the next");
        }
    }

    /// The consensus default: p clears the span it lands on — and only
    /// the span — before laying the section. What was beside the stamp
    /// stays untouched.
    #[test]
    fn replace_paste_clears_only_the_stamped_span() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR, vec![note(60, 240)]));
        // Standing material at the target: one note inside the span, one
        // just past it.
        nav.tracks[0].clips.push(clip(BAR * 4, BAR * 2, vec![note(72, 100), note(74, BAR + 100)]));
        let s = nav.yank_section(0, BAR);
        let _ = nav.paste_section(&s, BAR * 4, true);
        let all: Vec<(u8, i64)> = nav.tracks[0]
            .clips
            .iter()
            .flat_map(|c| c.notes.iter().map(move |n| (n.note, c.start_tick + n.start_tick)))
            .collect();
        assert!(!all.iter().any(|&(n, _)| n == 72), "the stamp did not clear under itself: {all:?}");
        assert!(all.iter().any(|&(n, _)| n == 74), "the stamp cleared past its own end: {all:?}");
        assert!(all.iter().any(|&(n, t)| n == 60 && t == BAR * 4 + 240), "the section did not land");
    }

    /// A track that was silent inside the brace stamps its silence: the
    /// replace clears every track the lift had in scope, not just the
    /// ones that carried notes.
    #[test]
    fn a_silent_track_pastes_its_silence() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR, vec![note(60, 0)]));
        // Track 1 is silent in the lifted bar, but has material at the target.
        nav.tracks[1].clips.push(clip(BAR * 4, BAR, vec![note(36, 0)]));
        let s = nav.yank_section(0, BAR);
        let _ = nav.paste_section(&s, BAR * 4, true);
        assert!(
            nav.tracks[1].clips.iter().all(|c| c.notes.is_empty()),
            "the silent half of the section did not overwrite: the slab has a hole"
        );

        // The merge variant leaves it alone.
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR, vec![note(60, 0)]));
        nav.tracks[1].clips.push(clip(BAR * 4, BAR, vec![note(36, 0)]));
        let s = nav.yank_section(0, BAR);
        let _ = nav.paste_section(&s, BAR * 4, false);
        assert!(
            nav.tracks[1].clips.iter().any(|c| !c.notes.is_empty()),
            "the merge paste erased a track it carried nothing for"
        );
    }

    /// An audio track whose one clip holds two takes of two bars, on a
    /// track that is live.
    fn nav_with_a_recording() -> NavState {
        use crate::state::{AudioClip, AudioTake};
        let take = |v: f32| AudioTake {
            path: "t.wav".into(),
            pcm: Some(std::sync::Arc::new(phosphor_plugin::sample::SamplePcm {
                data: vec![v; 400_000],
                channels: 1,
                sample_rate: 48_000.0,
            })),
            skip: 0,
        };
        let mut audio = AudioClip::of_take(take(0.1));
        audio.stack(take(0.2), 0, 0, &phosphor_core::tempo_map::TempoMap::default());
        let mut track = crate::state::TrackState::new("vox", 0, true, phosphor_core::project::TrackKind::Audio, vec![]);
        track.mixer_id = Some(0);
        track.clips.push(Clip::of_audio(0, BAR * 2, audio));
        let mut nav = NavState::new(Vec::new());
        nav.tracks.push(track);
        nav
    }

    /// Recordings are cut at the brace: the inside travels with every take,
    /// the outside stays where it was, and nothing moves in time.
    #[test]
    fn the_scissors_cut_recordings_at_the_brace() {
        let mut nav = nav_with_a_recording();
        let section = nav.yank_section(BAR, BAR * 3);
        assert_eq!(section.recording_count(), 1);
        let piece = &section.tracks[0].audio[0];
        assert_eq!((piece.start_tick, piece.length_ticks), (0, BAR));
        let audio = piece.audio.as_ref().unwrap();
        assert_eq!(audio.takes.len(), 2, "a take was left behind");
        // A bar at 120 is two seconds: the piece plays from there.
        assert_eq!(audio.engine().unwrap().source_start, 96_000);

        assert_eq!(nav.remove_section(BAR, BAR * 3), vec![0]);
        let left = &nav.tracks[0].clips;
        assert_eq!(left.len(), 1);
        assert_eq!((left[0].start_tick, left[0].length_ticks), (0, BAR));
        assert_eq!(left[0].audio.as_ref().unwrap().engine().unwrap().source_start, 0);
    }

    /// A pasted recording clears what it lands on — layering or not — and
    /// is never folded into the clip under it.
    #[test]
    fn a_pasted_recording_replaces_and_never_merges() {
        let mut nav = nav_with_a_recording();
        let section = nav.yank_section(0, BAR);
        let landed = nav.paste_section(&section, BAR, false);
        assert_eq!(landed, vec![0]);
        let clips = &nav.tracks[0].clips;
        let spans: Vec<(i64, i64)> = clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect();
        assert_eq!(spans, vec![(0, BAR), (BAR, BAR)], "the paste merged into the clip under it");
        // The pasted piece plays the song's first bar again, both takes
        // with it, in place of the old clip's second bar.
        assert_eq!(clips[1].audio.as_ref().unwrap().engine().unwrap().source_start, 0);
        assert!(clips.iter().all(|c| c.audio.as_ref().unwrap().takes.len() == 2));
        for (i, c) in clips.iter().enumerate() {
            assert_eq!(c.number, i + 1);
        }
    }

    /// Tracks reordered between the lift and the paste: a recording lands
    /// only on an audio track, notes only on an instrument track.
    #[test]
    fn a_section_part_pastes_only_where_it_can_play() {
        let mut nav = nav_with_a_recording();
        let mut synth = nav_with_two_tracks().tracks.remove(0);
        synth.clips.push(clip(0, BAR, vec![note(60, 0)]));
        nav.tracks.push(synth);
        let section = nav.yank_section(0, BAR);
        nav.tracks.swap(0, 1);
        let _ = nav.paste_section(&section, BAR * 8, false);
        assert!(nav.tracks[0].clips.iter().all(|c| c.audio.is_none()), "a recording landed on a synth");
        assert!(nav.tracks[1].clips.iter().all(|c| c.notes.is_empty()), "notes landed on an audio track");
    }

    /// A replace of a section with no chords clears the chords it lands
    /// on; a merge leaves them.
    #[test]
    fn a_chordless_section_stamped_clears_the_chords_under_it() {
        let mut nav = nav_with_two_tracks();
        nav.tracks[0].clips.push(clip(0, BAR, vec![note(60, 0)]));
        let section = nav.yank_section(0, BAR);
        assert!(section.chords.is_empty());
        let am = crate::chords::parse("Am").unwrap();
        nav.chords = crate::chords::ChordTrack::new(vec![crate::chords::ChordPoint { tick: BAR * 4, chord: am }]);
        let _ = nav.paste_section(&section, BAR * 4, false);
        assert_eq!(nav.chords.chord_at(BAR * 4), am, "a merge took the chords away");
        let _ = nav.paste_section(&section, BAR * 4, true);
        assert_eq!(nav.chords.chord_at(BAR * 4), None, "the old chords stayed under the stamp");
        assert_eq!(nav.chords.chord_at(BAR * 5), am, "the chord after the stamp went too");
    }
}
