//! App methods: the loop editor — the brace as cursor and as scissors.
//!
//! State logic lives in `phosphor_app::state::{loop_editor, section}`; this
//! file is the glue: the editor's keys, undo capture, audio resync, the
//! flashes.

use super::*;
use phosphor_app::state::bar_count_words;

impl App {
    /// A key while the loop editor has the keyboard.
    ///
    /// Digits build a count for the next key — `8L` stretches the end eight
    /// grid steps, `4p` stamps four copies — so a brace of any size is a few
    /// keys away, and so is any number of copies of it.
    pub(crate) fn handle_loop_editor_key(&mut self, key: crossterm::event::KeyEvent) {
        use crate::debug_log as dbg;

        if let KeyCode::Char(c) = key.code {
            if let Some(digit) = c.to_digit(10) {
                self.nav.loop_editor.push_digit(digit);
                if let Some(n) = self.nav.loop_editor.count {
                    self.flash(format!("{n}\u{00d7} \u{00b7} the next key happens {n} times"));
                }
                return;
            }
        }
        // Shift and ↑/↓ are J and K, the brace's leap by its own length.
        let key = capital(key, Arrows::UpDown);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let times = self.nav.loop_editor.take_count();
        type Edit = fn(&mut crate::state::LoopEditor, &phosphor_core::tempo_map::TempoMap);
        let repeat = |edit: Edit| {
            move |l: &mut crate::state::LoopEditor, map: &phosphor_core::tempo_map::TempoMap| {
                (0..times).for_each(|_| edit(l, map))
            }
        };
        match key.code {
            KeyCode::Esc => {
                dbg::user("loop editor: Esc → unfocus");
                self.nav.loop_editor.unfocus();
            }
            KeyCode::Enter => {
                self.nav.loop_editor.toggle_enabled();
                dbg::user(&format!("loop editor: Enter → enabled={}", self.nav.loop_editor.enabled));
                self.sync_loop_to_transport();
                self.log_transport_state();
            }
            KeyCode::Char('h') | KeyCode::Left if shift => self.edit_loop_range(repeat(|l, m| l.move_end_left(m))),
            KeyCode::Char('l') | KeyCode::Right if shift => self.edit_loop_range(repeat(|l, m| l.move_end_right(m))),
            KeyCode::Char('h') | KeyCode::Left => self.edit_loop_range(repeat(|l, m| l.move_start_left(m))),
            KeyCode::Char('l') | KeyCode::Right => self.edit_loop_range(repeat(|l, m| l.move_start_right(m))),
            KeyCode::Char('H') => self.edit_loop_range(repeat(|l, m| l.move_end_left(m))),
            KeyCode::Char('L') => self.edit_loop_range(repeat(|l, m| l.move_end_right(m))),
            // The brace is the cursor: j/k walk it along the song by one grid
            // step, J/K leap it by its own length.
            KeyCode::Char('j') | KeyCode::Down => self.slide_loop_brace(true, false, times),
            KeyCode::Char('k') | KeyCode::Up => self.slide_loop_brace(false, false, times),
            KeyCode::Char('J') => self.slide_loop_brace(true, true, times),
            KeyCode::Char('K') => self.slide_loop_brace(false, true, times),
            KeyCode::Char('y') => self.yank_loop_section(),
            KeyCode::Char('x') | KeyCode::Char('d') => self.cut_loop_section(),
            KeyCode::Char('p') => self.paste_loop_section(true, times),
            KeyCode::Char('P') => self.paste_loop_section(false, times),
            KeyCode::Char('D') => self.duplicate_loop_section(times),
            KeyCode::Char('c') => self.brace_to_clip(),
            KeyCode::Char('a') => self.brace_to_song(),
            KeyCode::Char('z') => {
                let (start, end) = (self.nav.loop_editor.start, self.nav.loop_editor.end);
                self.nav.timeline.fit(start, end, &self.nav.tempo);
                self.flash(format!("lanes show {}", bar_count_words(self.nav.timeline.bars)));
            }
            KeyCode::Char('g') => {
                self.nav.loop_editor.cycle_step();
                self.flash(format!(
                    "loop grid: {} \u{00b7} markers move by it",
                    self.nav.loop_editor.step.label()
                ));
            }
            _ => {
                dbg::user(&format!("loop editor: ignored key {:?}", key.code));
                return;
            }
        }
        dbg::system(&format!("loop range: {}", self.nav.loop_editor.display(&self.nav.tempo)));
    }

    /// `z`/`Z` in the tracks pane: the lanes one zoom level closer or
    /// further out, about the clip under the cursor.
    pub(crate) fn zoom_lanes(&mut self, closer: bool) {
        self.zoom_lanes_about(closer, self.nav.zoom_anchor());
    }

    /// The lanes' zoom a step, keeping `anchor` where it is on screen: the
    /// cursor's place for `z`/`Z`, the pointer's for the wheel over the
    /// ruler.
    pub(crate) fn zoom_lanes_about(&mut self, closer: bool, anchor: i64) {
        if closer {
            self.nav.timeline.zoom_in(anchor, &self.nav.tempo);
        } else {
            self.nav.timeline.zoom_out(anchor, &self.nav.tempo);
        }
        self.flash(format!("lanes show {}", bar_count_words(self.nav.timeline.bars)));
    }

    /// `c`: the brace around a clip on the track under the cursor — the one
    /// the brace starts in, else the next one after it, else the last one
    /// before. A clip of any length is one key from being lifted.
    fn brace_to_clip(&mut self) {
        let at = self.nav.loop_editor.start;
        let span = self.nav.current_track().and_then(|track| {
            let spans = track.clips.iter().map(|c| (c.start_tick, c.start_tick + c.length_ticks));
            let spans: Vec<(i64, i64)> = spans.collect();
            spans
                .iter()
                .find(|(s, e)| *s <= at && at < *e)
                .or_else(|| spans.iter().filter(|(s, _)| *s > at).min_by_key(|(s, _)| *s))
                .or_else(|| spans.iter().max_by_key(|(s, _)| *s))
                .copied()
        });
        let Some((start, end)) = span else {
            self.flash("no clip on this track \u{00b7} j/k in the tracks pane picks one");
            return;
        };
        self.edit_loop_range(|l, _| l.set_region(start, end));
        self.flash(format!("brace on the clip \u{00b7} {}", self.nav.loop_editor.length_words(&self.nav.tempo)));
    }

    /// `a`: the brace around the whole song, from the top to where it ends
    /// — the end mark, else the end of its music — out to its bar line.
    fn brace_to_song(&mut self) {
        let end = phosphor_app::timeline::arranged_end(&self.nav.tracks, &self.nav.tempo);
        let Some(end) = end.filter(|&e| e > 0) else {
            self.flash("no music yet \u{00b7} nothing to brace");
            return;
        };
        let end = self.nav.tempo.bar_at_or_after(end);
        self.edit_loop_range(|l, _| l.set_region(0, end));
        self.flash(format!("brace on the whole song \u{00b7} {}", self.nav.loop_editor.length_words(&self.nav.tempo)));
    }

    /// `y` in the loop editor: lift what is between the markers.
    pub(crate) fn yank_loop_section(&mut self) {
        let (start, end) = (self.nav.loop_editor.start, self.nav.loop_editor.end);
        let section = self.nav.yank_section(start, end);
        if section.is_empty() {
            self.flash("nothing between the markers");
            return;
        }
        let tracks = section.tracks.len();
        let cargo = cargo_words(&section);
        self.nav.section_clip = Some(section);
        self.flash(format!(
            "{} copied \u{00b7} {cargo} on {tracks} track{} \u{00b7} p stamps it at the brace",
            self.nav.loop_editor.length_words(&self.nav.tempo),
            if tracks == 1 { "" } else { "s" },
        ));
        self.copied(Cut::Key('x'));
    }

    /// `x` in the loop editor: lift and remove — one undo step across
    /// every track it touches.
    pub(crate) fn cut_loop_section(&mut self) {
        let (start, end) = (self.nav.loop_editor.start, self.nav.loop_editor.end);
        if self.refuse_if_frozen_music((start, end), None) {
            return;
        }
        let section = self.nav.yank_section(start, end);
        if section.is_empty() {
            self.flash("nothing between the markers");
            return;
        }
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::Song);
        let counts = self.clip_counts();
        let chords = self.nav.chords.clone();
        let touched = self.nav.remove_section(start, end);
        self.resync_touched(&touched, &counts);
        self.resync_chords(&chords);
        let cargo = cargo_words(&section);
        self.nav.section_clip = Some(section);
        self.nav.commit_undo(before, "cut section");
        self.flash(format!("section cut \u{00b7} {cargo} copied \u{00b7} u puts them back"));
    }

    /// `p` in the loop editor: drop the lifted section at the brace —
    /// clearing the span it lands on, the way a tape drop does — then
    /// leapfrog the brace forward by the section's length, so p p p (or
    /// `3p`) stamps three copies back to back, as one undo step. `P` layers
    /// instead of clearing.
    pub(crate) fn paste_loop_section(&mut self, replace: bool, times: u32) {
        let Some(section) = self.nav.section_clip.clone() else {
            self.flash("nothing copied \u{00b7} y or x between the markers first");
            return;
        };
        if !self.stamp_section(&section, replace, times, false) {
            return;
        }
        let copies = if times == 1 { String::new() } else { format!("{times} copies ") };
        self.flash(format!(
            "section {copies}{} \u{00b7} p again stamps the next",
            if replace { "stamped" } else { "layered" },
        ));
    }

    /// `D` in the loop editor: what is between the markers stamped straight
    /// after them — replacing what is there, as `p` does — and the brace
    /// onto the copy, so D D D (or `3D`) repeats it on down the song, one
    /// undo step each. Ableton's Duplicate of a time selection, without
    /// the shove: nothing after it moves. What was lifted with `y` stays
    /// lifted.
    pub(crate) fn duplicate_loop_section(&mut self, times: u32) {
        let (start, end) = (self.nav.loop_editor.start, self.nav.loop_editor.end);
        let section = self.nav.yank_section(start, end);
        if section.is_empty() {
            self.flash("nothing between the markers \u{00b7} j/k or a drag moves the brace onto music");
            return;
        }
        if !self.stamp_section(&section, true, times, true) {
            return;
        }
        let copies = if times == 1 { "copied".to_string() } else { format!("copied {times} times") };
        self.flash(format!("{} {copies} after itself \u{00b7} D again repeats it", self.nav.loop_editor.length_words(&self.nav.tempo)));
    }

    /// `section` stamped `times` over, back to back, from the brace —
    /// replacing, or layered — the brace leapfrogging by the section's
    /// length each time: after each stamp for `p`, before it for `D`,
    /// which leaves the brace on the last copy. One undo step. Answers
    /// whether anything landed (and said why not when nothing did).
    fn stamp_section(&mut self, section: &crate::state::SectionClipboard, replace: bool, times: u32, leap_first: bool) -> bool {
        let len = section.len_ticks;
        let at = self.nav.loop_editor.start + if leap_first { len } else { 0 };
        if self.refuse_if_frozen_music((at, at + len * i64::from(times)), Some(section)) {
            return false;
        }
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::Song);
        let counts = self.clip_counts();
        let chords = self.nav.chords.clone();
        let leap = |nav: &mut crate::state::NavState| {
            let (s, e) = (nav.loop_editor.start, nav.loop_editor.end);
            nav.loop_editor.set_region(s + len, e + len);
        };
        let mut touched: Vec<usize> = Vec::new();
        for _ in 0..times {
            if leap_first {
                leap(&mut self.nav);
            }
            let at = self.nav.loop_editor.start;
            let landed = self.nav.paste_section(section, at, replace);
            if landed.is_empty() && section.chords.is_empty() && section.lanes.is_empty() {
                break;
            }
            for track_idx in landed {
                if !touched.contains(&track_idx) {
                    touched.push(track_idx);
                }
            }
            // The leapfrog: brace forward by its own cargo, ready to stamp again.
            if !leap_first {
                leap(&mut self.nav);
            }
        }
        if touched.is_empty() && self.nav.chords == chords && section.lanes.is_empty() {
            self.flash("the copied tracks are gone");
            return false;
        }
        self.resync_touched(&touched, &counts);
        self.resync_chords(&chords);
        self.nav.commit_undo(before, if leap_first { "duplicate section" } else { "paste section" });
        self.sync_loop_to_transport();
        true
    }

    /// Slide the whole brace by `times` grid steps (j back, k forward), or
    /// by its own length (J/K) — the brace is the cursor, this is how it
    /// walks the song.
    pub(crate) fn slide_loop_brace(&mut self, forward: bool, whole_region: bool, times: u32) {
        let (s, e) = (self.nav.loop_editor.start, self.nav.loop_editor.end);
        let delta = if whole_region {
            let len = self.nav.loop_editor.len_ticks();
            (if forward { len } else { -len }) * i64::from(times)
        } else {
            // Grid steps are walked one at a time: a bar in 7/8 and a bar
            // in 4/4 are not the same distance.
            let step = self.nav.loop_editor.step;
            let map = &self.nav.tempo;
            let to = (0..times).fold(s, |at, _| if forward { step.after(map, at) } else { step.before(map, at) });
            to - s
        };
        // Backwards past the top stops at the top rather than refusing.
        let delta = delta.max(-s);
        if delta == 0 {
            return;
        }
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::LoopRange);
        self.nav.loop_editor.set_region(s + delta, e + delta);
        self.sync_loop_to_transport();
        self.nav.commit_undo_coalesced(
            before,
            "move loop",
            crate::state::undo::UndoGesture::LoopRange,
        );
    }

    /// How many clips each track holds now — what the audio side has, for
    /// [`App::resync_track_clips_to_audio`] after an edit.
    pub(crate) fn clip_counts(&self) -> Vec<usize> {
        self.nav.tracks.iter().map(|t| t.clips.len()).collect()
    }

    /// Send each touched track's clips to the audio side again, and keep
    /// the selection on a clip that still exists — an arranging move can
    /// take emptied clips away.
    pub(crate) fn resync_touched(&mut self, touched: &[usize], counts: &[usize]) {
        for &track_idx in touched {
            let audio_count = counts.get(track_idx).copied().unwrap_or(0);
            self.nav.clamp_clip_selection(track_idx);
            self.resync_track_clips_to_audio(track_idx, audio_count);
        }
        self.nav.sync_clip_view_target();
    }
}

/// What a lifted section holds, in words: its notes, and its recordings
/// when it has any.
fn cargo_words(section: &crate::state::SectionClipboard) -> String {
    let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    let mut words = match section.recording_count() {
        0 => plural(section.note_count(), "note"),
        r => format!("{}, {}", plural(section.note_count(), "note"), plural(r, "recording")),
    };
    if !section.chords.is_empty() {
        words = format!("{words}, {}", plural(section.chords.len(), "chord"));
    }
    if section.moving_lanes() > 0 {
        words = format!("{words}, {}", plural(section.moving_lanes(), "lane"));
    }
    words
}
