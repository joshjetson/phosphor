//! Pattern clips, on the application's side: the field `"` opens, what its
//! Enter does, the print, and a new pattern landing on the next bar line
//! while the song plays.
//!
//! The reading and the notes are [`phosphor_app::pattern_clip`]'s. What is
//! here is where a pattern goes, one undo step for each change, and the
//! engine told: at once when the song is stopped, and — playing — the old
//! notes up to the next bar line and the new from there, the way a live
//! coder's change lands on the next cycle. When the playhead passes that
//! line the clip is sent whole, which from there on plays the same.

use super::*;

use phosphor_app::pattern_clip::{field_words, landing, Pattern, Voice};

use crate::state::{Clip, TrackElement};

/// A pattern typed onto a clip of notes, waiting for a yes.
pub(crate) struct PatternAsk {
    track: usize,
    clip: usize,
    text: String,
}

/// A pattern sent to the engine with its seam at `at`: the clips to send
/// whole once the playhead is past it, or has left the stretch it was on.
pub(crate) struct PatternLanding {
    clips: Vec<(usize, usize)>,
    from: i64,
    at: i64,
}

impl App {
    /// `"` on the tracks pane: the pattern of the clip under the cursor, or
    /// a new pattern clip on the track.
    pub(crate) fn pattern_key(&mut self) {
        let clip = match self.nav.track_element {
            TrackElement::Clip(c) if self.nav.track_selected => Some(c),
            _ => None,
        };
        self.open_pattern_field(self.nav.track_cursor, clip);
    }

    /// `"` or `c` in the piano roll, on the clip it shows. Answers whether
    /// the key was taken.
    pub(crate) fn roll_pattern_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let cv = &self.nav.clip_view;
        let on_roll = cv.focus == ClipViewFocus::PianoRoll
            && cv.clip_tab == ClipTab::PianoRoll
            && !cv.piano_roll.edit_mode
            && !cv.piano_roll.automation_focus;
        let Some((t, c)) = self.nav.clip_view_target.filter(|_| on_roll && !self.nav.clip_view_is_audio()) else {
            return false;
        };
        match key.code {
            KeyCode::Char('"') => self.open_pattern_field(t, Some(c)),
            KeyCode::Char('c') if self.clip_is_pattern(t, c) => self.print_pattern((t, c)),
            _ => return false,
        }
        true
    }

    #[must_use]
    pub(crate) fn clip_is_pattern(&self, t: usize, c: usize) -> bool {
        self.nav.tracks.get(t).and_then(|t| t.clips.get(c)).is_some_and(Clip::is_pattern)
    }

    /// A pattern clip's notes are the text's: an edit in the roll is
    /// refused, saying where the notes come from.
    pub(crate) fn refuse_pattern_edit(&mut self) -> bool {
        let cv = &self.nav.clip_view;
        if cv.focus != ClipViewFocus::PianoRoll || cv.clip_tab != ClipTab::PianoRoll {
            return false;
        }
        let Some(clip) = self.nav.active_clip().filter(|c| c.is_pattern()) else { return false };
        let number = clip.number;
        self.flash(format!("clip {number}'s notes come from its pattern \u{b7} \" edits it \u{b7} c prints it to notes"));
        true
    }

    /// Open the pattern field for clip `clip` of track `track` — its own
    /// text in it, the cursor at the end — or, with `None`, for a new clip.
    pub(crate) fn open_pattern_field(&mut self, track: usize, clip: Option<usize>) {
        let Some(t) = self.nav.tracks.get(track) else { return };
        if Voice::of_track(t).is_none() {
            self.flash("patterns play notes \u{b7} pick an instrument or a drum track");
            return;
        }
        let held = clip.and_then(|c| t.clips.get(c));
        if held.is_some_and(|c| c.audio.is_some()) {
            self.flash("patterns play notes \u{b7} this is an audio clip");
            return;
        }
        // A clip whose text no longer holds still offers it: the player
        // most likely wants it back.
        let text = held.and_then(|c| c.pattern.as_ref()).map(|p| p.text.clone()).unwrap_or_default();
        if self.ask_unfreeze_to_edit(track) {
            return;
        }
        // A linked copy on a frozen track would go on playing the old notes
        // in its frozen audio: refused, naming the track, as the roll does.
        if let Some(name) = clip.and_then(|c| self.nav.frozen_copy(track, c)) {
            let words = phosphor_app::freeze::frozen_words(name);
            self.flash(words);
            return;
        }
        self.nav.input_modal.open_typed(crate::state::InputModalKind::Pattern { track, clip }, &text);
    }

    /// Enter in the pattern field: a pattern that reads is played — asking
    /// first when it would replace notes a player made — and one that does
    /// not keeps the field open, saying why.
    pub(crate) fn pattern_enter(&mut self, track: usize, clip: Option<usize>) {
        let text = self.nav.input_modal.value().trim().to_string();
        let Some(voice) = self.nav.tracks.get(track).and_then(Voice::of_track) else {
            self.nav.input_modal.close();
            return;
        };
        let pattern = match Pattern::read(&text, &voice) {
            Ok(p) => p,
            Err(e) => {
                self.flash(e.words());
                return;
            }
        };
        self.nav.input_modal.close();
        if let Some(c) = clip {
            let Some(held) = self.nav.tracks.get(track).and_then(|t| t.clips.get(c)) else { return };
            let made = held.notes.len() + held.hidden_notes.len();
            if !held.is_pattern() && made > 0 {
                let number = held.number;
                let s = if made == 1 { "" } else { "s" };
                self.pattern_ask = Some(PatternAsk { track, clip: c, text });
                let question = format!("replace clip {number}'s {made} note{s} with the pattern?  y/n");
                self.nav.confirm_modal.show(ConfirmKind::ReplaceWithPattern, &question);
                return;
            }
        }
        self.apply_pattern(track, clip, &text, &pattern);
    }

    /// Yes to replacing a clip's notes with the pattern asked about.
    pub(crate) fn pattern_yes(&mut self) {
        let Some(ask) = self.pattern_ask.take() else { return };
        let Some(voice) = self.nav.tracks.get(ask.track).and_then(Voice::of_track) else { return };
        if let Ok(pattern) = Pattern::read(&ask.text, &voice) {
            self.apply_pattern(ask.track, Some(ask.clip), &ask.text, &pattern);
        }
    }

    /// No: the clip keeps its notes, and the text is back in its field.
    pub(crate) fn pattern_no(&mut self) {
        let Some(ask) = self.pattern_ask.take() else { return };
        let kind = crate::state::InputModalKind::Pattern { track: ask.track, clip: Some(ask.clip) };
        self.nav.input_modal.open_typed(kind, &ask.text);
    }

    /// Play `pattern`, typed as `text`: on clip `clip`, or a new clip at
    /// the first free bars from the playhead. One undo step.
    fn apply_pattern(&mut self, track: usize, clip: Option<usize>, text: &str, pattern: &Pattern) {
        let playing = self.engine.transport.is_playing();
        let playhead = self.engine.transport.position_ticks();
        let map = std::sync::Arc::clone(&self.nav.tempo);
        let Some(c) = clip else {
            let Some(t) = self.nav.tracks.get(track) else { return };
            let bar = map.signature_at(map.bar_at_or_after(playhead.max(0))).bar_ticks();
            let length = pattern.new_clip_bars() * bar;
            let start = phosphor_app::timeline::next_free_bar(&t.clips, playhead, length, &map);
            let Ok(new) = Clip::of_pattern(start, text, pattern, map.signature_at(start).bar_ticks()) else { return };
            let placed = self.edit_clips(&[track], "pattern", |nav| {
                nav.tracks[track].clips.push(new);
                nav.order_track_clips(track);
                nav.tracks[track].clips.iter().position(|c| c.start_tick == start).unwrap_or(0)
            });
            self.select_landed(&[(track, placed)]);
            let (first, last) = (map.bar_at(start) + 1, map.bar_at(start + length - 1) + 1);
            self.flash(format!("pattern plays bars {first}-{last} \u{b7} Enter, then Shift+L stretches it"));
            return;
        };
        let Some(old) = self.nav.tracks.get(track).and_then(|t| t.clips.get(c)).cloned() else { return };
        let before = self.nav.undo_checkpoint(self.nav.clip_edit_scope(track, c));
        let bar = map.signature_at(old.start_tick).bar_ticks();
        if self.nav.tracks[track].clips[c].set_pattern(text, pattern, bar).is_err() {
            return;
        }
        self.commit_clip_edit(before, "pattern", (track, c));
        let number = old.number;
        // Playing with the next bar line inside the clip (or a copy): the
        // old notes go on to that line, the new ones from there. A clip the
        // playhead has not reached yet plays the new pattern from its start.
        let at = map.next_bar_line(playhead);
        let clips: Vec<(usize, usize)> = std::iter::once((track, c)).chain(self.nav.link_copies(track, c)).collect();
        let seam_inside = |(t, c): (usize, usize), nav: &NavState| {
            let clip = &nav.tracks[t].clips[c];
            clip.start_tick < at && at <= clip.end_tick()
        };
        if playing && clips.iter().any(|&tc| seam_inside(tc, &self.nav)) {
            for &(t, ci) in &clips {
                let now = &self.nav.tracks[t].clips[ci];
                let was = Clip { start_tick: now.start_tick, ..old.clone() };
                let seam = landing(&was, now, at);
                if let Some(track_id) = self.nav.tracks[t].mixer_id {
                    let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::UpdateClip {
                        track_id,
                        clip_index: ci,
                        events: seam.events_for_audio(&map),
                    });
                }
            }
            self.pattern_landing = Some(PatternLanding { clips, from: playhead, at });
            self.flash(format!("clip {number}'s pattern lands at bar {} \u{b7} u puts the old one back", map.bar_at(at) + 1));
        } else {
            let words = field_words(text, &Voice::of_track(&self.nav.tracks[track]).unwrap_or(Voice::Keys), true).unwrap_or_default();
            self.flash(format!("clip {number} plays the pattern \u{b7} {words}"));
        }
    }

    /// `c` on a pattern clip: its notes stay, its text goes — an ordinary
    /// clip to edit by hand. One undo step, its linked copies with it.
    pub(crate) fn print_pattern(&mut self, (track, clip): (usize, usize)) {
        let before = self.nav.undo_checkpoint(self.nav.clip_edit_scope(track, clip));
        let Some(c) = self.nav.tracks.get_mut(track).and_then(|t| t.clips.get_mut(clip)) else { return };
        let number = c.number;
        if !c.print_pattern() {
            return;
        }
        self.commit_clip_edit(before, "print pattern", (track, clip));
        self.flash(format!("clip {number} printed to notes \u{b7} edit them by hand \u{b7} u takes it back"));
    }

    /// Once the playhead is past a landing pattern's bar line — or the song
    /// stopped or jumped — its clips go to the engine whole.
    pub(crate) fn poll_pattern_landing(&mut self) {
        let Some(waiting) = &self.pattern_landing else { return };
        let transport = &self.engine.transport;
        let now = transport.position_ticks();
        if transport.is_playing() && (waiting.from..waiting.at).contains(&now) {
            return;
        }
        let Some(done) = self.pattern_landing.take() else { return };
        for (t, c) in done.clips {
            self.sync_clip_to_audio(t, c);
        }
    }
}
