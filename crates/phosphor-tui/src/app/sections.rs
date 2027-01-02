//! App methods: the song's sections — the ruler's sections row (Space+T),
//! the end mark, and `'` + a number to jump to a section.
//!
//! The edits are `phosphor_app::state::{arrange, ruler}`'s; this file is the
//! glue: the row's own keys, the undo step, the engine, the flashes.

use super::*;
use crate::state::arrange::{self, span_words};
use crate::state::ruler::{self, RulerRow};
use crate::state::undo::UndoScope;

impl App {
    /// A key on the sections row that means something different there:
    /// Enter braces the section instead of holding a point, J/K move it,
    /// `n` names it, `e` marks the end, `y`/`p` take its music along.
    /// Returns whether the key was the row's.
    pub(crate) fn handle_section_row_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        match capital(key, Arrows::UpDown).code {
            KeyCode::Enter => self.brace_section(),
            // Enter is the section's loop here, so `v` — the playground's
            // carry — holds a boundary for h/l to move, its music staying.
            KeyCode::Char('v') => self.hold_ruler_point(),
            KeyCode::Char('a') => self.ask_new_section(),
            KeyCode::Char('n') => self.ask_section_rename(),
            KeyCode::Char('J') => self.move_section(true),
            KeyCode::Char('K') => self.move_section(false),
            KeyCode::Char('e') => self.toggle_song_end(),
            KeyCode::Char('y') => self.copy_section_here(),
            KeyCode::Char('p') => self.ask_stamp_section(),
            KeyCode::Char('r') | KeyCode::Char('g') => self.flash("r and g work on the tempo and chord rows \u{00b7} j to them"),
            _ => return false,
        }
        true
    }

    /// The section the ruler's cursor is in, with its name, or the reason
    /// there is none said.
    fn section_here(&mut self) -> Option<(usize, std::sync::Arc<str>)> {
        let map = &self.nav.tempo;
        match map.section_at(self.nav.ruler.cursor) {
            Some(index) => Some((index, map.sections()[index].name.clone())),
            None => {
                self.flash("no section here \u{00b7} a starts one at the cursor");
                None
            }
        }
    }

    /// `a`: a section boundary at the cursor's bar, asking its name. The
    /// field offers the next name a song usually meets.
    fn ask_new_section(&mut self) {
        if ruler::point_at(&self.nav.tempo, RulerRow::Section, self.nav.ruler.cursor).is_some() {
            return self.flash("a section starts here \u{00b7} n renames it");
        }
        let name = arrange::default_name(&self.nav.tempo);
        self.nav.input_modal.open_named(InputModalKind::SectionName, &name);
    }

    /// `n`: rename the section the cursor is in. The cursor goes to its
    /// first bar, so the field is plainly about that one.
    fn ask_section_rename(&mut self) {
        let Some((index, name)) = self.section_here() else { return };
        self.nav.ruler.cursor = self.nav.tempo.sections()[index].tick;
        self.nav.input_modal.open_named(InputModalKind::SectionName, &name);
    }

    /// The name typed for the boundary at the cursor — a new one or one
    /// renamed.
    pub(crate) fn section_name_typed(&mut self, text: &str) {
        let name = text.trim();
        if name.is_empty() {
            return self.flash("a section needs a name \u{00b7} a to try again");
        }
        let at = self.nav.ruler.cursor;
        let renamed = ruler::point_at(&self.nav.tempo, RulerRow::Section, at).is_some();
        let map = arrange::name_section(&self.nav.tempo, at, name);
        self.change_tempo_map(map, if renamed { "rename section" } else { "add section" }, None);
        self.flash(format!("{name} from {} \u{00b7} u takes it back", ruler::at_words(&self.nav.tempo, at)));
    }

    /// Enter: the loop brace around the section, switched on — so the loop
    /// editor's y, x and p work on it, and the section plays round.
    fn brace_section(&mut self) {
        let Some((index, name)) = self.section_here() else { return };
        let Some((start, end)) = self.nav.section_span(index) else {
            return self.flash(self.nav.why_no_span(index));
        };
        self.brace_span(start, end);
        let words = span_words(&self.nav.tempo, &name, (start, end));
        self.flash(format!("brace on {words} \u{00b7} spc+l then y/x/p lifts it"));
    }

    /// J/K: swap the section under the cursor with the one after or before
    /// it, music and all — one undo step. The cursor goes with it.
    fn move_section(&mut self, later: bool) {
        let Some((index, name)) = self.section_here() else { return };
        if let Ok((start, _, end)) = self.nav.swap_bounds(index, later) {
            if self.refuse_if_frozen_music((start, end), None) {
                return;
            }
        }
        let before = self.nav.undo_checkpoint(UndoScope::Arrangement);
        let counts = self.clip_counts();
        let chords = self.nav.chords.clone();
        let linked = self.nav.linked_clip_count();
        match self.nav.swap_sections(index, later) {
            Ok(moved) => {
                self.install_arrangement(moved.map, &moved.touched, &counts, &chords);
                self.nav.commit_undo(before, "move section");
                self.nav.ruler.cursor = moved.at;
                self.nav.timeline.reveal(moved.at, moved.at + 1, &self.nav.tempo);
                let span = self.nav.tempo.section_at(moved.at).and_then(|i| self.nav.section_span(i));
                let words = span.map_or_else(|| name.to_string(), |s| span_words(&self.nav.tempo, &name, s));
                // A linked clip that crossed a section's edge was cut with
                // the music, and is a clip of its own now: said, not hidden.
                let lost = linked.saturating_sub(self.nav.linked_clip_count());
                self.flash(match lost {
                    0 => format!("{words} \u{00b7} u puts it back"),
                    1 => format!("{words} \u{00b7} a clip unlinked"),
                    n => format!("{words} \u{00b7} {n} clips unlinked"),
                });
            }
            Err(why) => self.flash(why),
        }
    }

    /// The map an arranging move made, installed, and the clips it moved
    /// sent to the engine — the map first, since a clip that follows the
    /// tempo is laid out through it; then the chords, if they moved from
    /// `chords` (the section's went with its music). Undo restores an
    /// arrangement in the same order.
    fn install_arrangement(
        &mut self,
        map: phosphor_core::tempo_map::TempoMap,
        touched: &[usize],
        counts: &[usize],
        chords: &phosphor_app::chords::ChordTrack,
    ) {
        self.nav.tempo = Arc::new(map);
        self.push_tempo_map();
        self.resync_touched(touched, counts);
        self.resync_chords(chords);
    }

    /// `y`: the section under the cursor, music and all.
    fn copy_section_here(&mut self) {
        let Some((index, _)) = self.section_here() else { return };
        match self.nav.copy_section(index) {
            Ok(copy) => {
                let words = format!(
                    "{} copied \u{00b7} {} note{} \u{00b7} p stamps it at the cursor",
                    copy.name,
                    copy.music.note_count(),
                    if copy.music.note_count() == 1 { "" } else { "s" },
                );
                self.nav.ruler.section_clip = Some(copy);
                self.flash(words);
                self.copied(Cut::Never("a section"));
            }
            Err(why) => self.flash(why),
        }
    }

    /// `p`: stamp the copied section at the cursor's bar — asking first
    /// when it would land on music or another section.
    fn ask_stamp_section(&mut self) {
        let Some(copy) = self.nav.ruler.section_clip.as_ref() else {
            return self.flash("nothing copied \u{00b7} y on a section first");
        };
        let (at, len, music) = (self.nav.ruler.cursor, copy.len, copy.music.clone());
        if self.refuse_if_frozen_music((at, at + len), Some(&music)) {
            return;
        }
        let Some(copy) = self.nav.ruler.section_clip.as_ref() else { return };
        if self.nav.stamp_replaces(copy, at) {
            let bars = arrange::bars_words(&self.nav.tempo, (at, at + copy.len));
            let question = format!("Replace {bars} with {}?  y/n", copy.name);
            self.nav.confirm_modal.show(ConfirmKind::StampSection, &question);
        } else {
            self.stamp_section_here();
        }
    }

    /// Stamp the copied section at the cursor: one undo step.
    pub(crate) fn stamp_section_here(&mut self) {
        let Some(copy) = self.nav.ruler.section_clip.clone() else { return };
        let before = self.nav.undo_checkpoint(UndoScope::Arrangement);
        let counts = self.clip_counts();
        let chords = self.nav.chords.clone();
        let end_before = self.nav.tempo.end();
        let stamped = self.nav.stamp_section(&copy, self.nav.ruler.cursor);
        self.install_arrangement(stamped.map, &stamped.touched, &counts, &chords);
        self.nav.commit_undo(before, "stamp section");
        let map = &self.nav.tempo;
        let words = span_words(map, &copy.name, (stamped.at, stamped.at + copy.len));
        match map.end().filter(|_| map.end() != end_before) {
            Some(end) => self.flash(format!("{words} stamped \u{00b7} the end moves to bar {}", map.bar_at(end) + 1)),
            None => self.flash(format!("{words} stamped \u{00b7} u takes it back")),
        }
    }

    /// `e`: the song ends at the cursor's bar — export, freeze and "the
    /// whole song" stop there. Again on the same bar takes the mark away.
    fn toggle_song_end(&mut self) {
        let at = self.nav.ruler.cursor;
        if at == 0 {
            return self.flash("the song cannot end before it starts \u{00b7} l to a later bar");
        }
        let (map, set) = arrange::toggle_end(&self.nav.tempo, at);
        self.change_tempo_map(map, "song end", None);
        let words = ruler::at_words(&self.nav.tempo, at);
        self.flash(if set {
            format!("the song ends at {words} \u{00b7} e again takes the mark away")
        } else {
            "end mark taken away \u{00b7} the song ends where its music does".to_string()
        });
    }

    // ── Jumping ──

    /// `'` then a digit: to section N — at the next bar line while the song
    /// plays, at once when it is stopped. `0` is the tenth.
    pub(crate) fn jump_to_section(&mut self, digit: u32) {
        let index = if digit == 0 { 9 } else { digit as usize - 1 };
        let map = Arc::clone(&self.nav.tempo);
        let Some(point) = map.sections().get(index) else {
            return self.flash(format!("no section {} \u{00b7} spc+t, then a on the sections row adds one", index + 1));
        };
        let (target, name) = (point.tick, point.name.to_string());
        self.jump_playhead(target, &format!("{name} \u{00b7} {}", ruler::at_words(&map, target)), &name);
    }

    /// The playhead to `target` — a section's start, or a place clicked on
    /// the bar numbers — called `said` when it goes there at once and
    /// `name` in the words of a jump that waits. Stopped, it goes at once,
    /// inside the loop or not, the way a locator works in Ableton: play
    /// starts there, and the loop takes over once the playhead reaches it.
    /// Playing, it goes at the next bar line, so the beat never trips.
    pub(crate) fn jump_playhead(&mut self, target: i64, said: &str, name: &str) {
        let map = Arc::clone(&self.nav.tempo);
        let transport = &self.engine.transport;
        if !transport.is_playing() {
            transport.set_position(target);
            self.nav.timeline.reveal(target, target + 1, &map);
            return self.flash(format!("at {said}"));
        }
        let le = &self.nav.loop_editor;
        if le.enabled && !(le.start..le.end).contains(&target) {
            return self.flash(format!("{name} is outside the loop \u{00b7} turn the loop off to go there"));
        }
        // A take is laid down where the playhead goes; one that jumped
        // mid-pass would land its notes and audio in the wrong bars.
        if transport.is_recording() {
            return self.flash("stop recording to jump");
        }
        // The next bar line — or, with the loop on and its end coming
        // first, the loop's end, where the song would otherwise go round.
        let mut at = map.next_bar_line(transport.position_ticks());
        if le.enabled && le.end > transport.position_ticks() {
            at = at.min(le.end);
        }
        transport.queue_jump(at, target);
        crate::debug_log::system(&format!("jump queued: {at} -> {target}"));
        self.flash(format!("{name} at {} \u{00b7} esc cancels", ruler::at_words(&map, at)));
    }

    /// Esc while a jump waits: it does not happen.
    pub(crate) fn cancel_section_jump(&mut self) {
        self.engine.transport.cancel_jump();
        self.flash("jump cancelled");
    }
}
