//! App methods: the song's tempo map — the one door every change to it goes
//! through, the `+`/`-` keys, and the ruler's keys (Space+T).
//!
//! The edits themselves are `phosphor_app::state::ruler`'s, each a function
//! from one map to the next; this file is the glue: keys, undo capture,
//! sending the new map to the engine, the flashes.

use super::*;
use crate::state::ruler::{self, RulerRow};
use crate::state::undo::{UndoGesture, UndoScope};
use phosphor_core::tempo_map::{bpm_words, parse_bpm, Signature, TempoMap};

impl App {
    /// Make `map` the song's tempo map: one undo step (folded into the last
    /// when it is the same `gesture`), and the engine told.
    pub(crate) fn change_tempo_map(&mut self, map: TempoMap, label: &'static str, gesture: Option<UndoGesture>) {
        // A point still held on the ruler is put down first: its carry is
        // its own undo step, and this change must not fold into it.
        self.drop_held_edit();
        let before = self.nav.undo_checkpoint(UndoScope::Tempo);
        self.nav.tempo = Arc::new(map);
        self.push_tempo_map();
        match gesture {
            Some(gesture) => self.nav.commit_undo_coalesced(before, label, gesture),
            None => self.nav.commit_undo(before, label),
        }
    }

    /// Hand the song's map to the engine, and set the transport's own tempo
    /// from it — the song's tempo when it never changes, which is all the
    /// transport reads then, and the tempo at the playhead otherwise until
    /// the audio thread's first block takes over.
    ///
    /// Every change to the map comes through here, undo and a session load
    /// included, so this is also where the signature row's cursor is put
    /// back on a bar line: a change before it can move the bar lines out
    /// from under it.
    pub(crate) fn push_tempo_map(&mut self) {
        let map = Arc::clone(&self.nav.tempo);
        // Following a MIDI clock, the transport's tempo is the master's:
        // the song's map waits in the engine for the song's own clock.
        if !self.nav.midi_sync.following() {
            let here = map.centibpm_at(self.engine.transport.position_ticks());
            self.engine.transport.set_tempo_centi(here);
            self.nav.tempo_bpm = here as f32 / 100.0;
        }
        if self.nav.ruler.row == RulerRow::Signature {
            self.nav.ruler.cursor = map.bar_start(map.bar_at(self.nav.ruler.cursor));
        }
        // Kept until the engine has let go of them — see `tempo_maps_sent`.
        super::hold_until_released(&mut self.tempo_maps_sent, &map);
        let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetTempoMap(map));
        // Frozen audio was rendered through a map; a track whose map this
        // no longer is plays live until it is frozen again.
        self.sync_frozen();
    }

    /// `+`/`-` (and the deck's tap): the tempo of the segment under the
    /// playhead, by whole BPM. A song of one tempo is simply its tempo; a
    /// song with changes says which one moved.
    pub(crate) fn nudge_tempo(&mut self, delta: f64) {
        // Following a MIDI clock, the master owns the tempo.
        if let Some(words) = self.nav.midi_sync.tempo_refusal() {
            return self.flash(words);
        }
        let playhead = self.engine.transport.position_ticks();
        let (map, index) = ruler::nudge(&self.nav.tempo, playhead, (delta * 100.0).round() as i64);
        let words = (!map.is_constant()).then(|| ruler::tempo_words(&map, index));
        crate::debug_log::system(&format!("bpm={}", bpm_words(map.tempos()[index].centibpm)));
        self.change_tempo_map(map, "tempo", Some(UndoGesture::Tempo));
        if let Some(words) = words {
            self.flash(words);
        }
    }

    /// The tempo of the segment under the playhead, as `+`/`-` would move it.
    pub(crate) fn segment_bpm(&self) -> f64 {
        let map = &self.nav.tempo;
        map.tempos()[map.tempo_point_at(self.engine.transport.position_ticks())].bpm()
    }

    // ── The ruler ──

    /// Space+T: the ruler up on the bar the playhead is in, or down.
    pub(crate) fn toggle_ruler(&mut self) {
        if self.nav.ruler.open {
            self.close_ruler();
            return;
        }
        // One cursor at a time: the brace's editor and the ruler both own
        // h and l — and so does a locked key cell, whose turns become their
        // own undo step here.
        self.nav.loop_editor.unfocus();
        self.release_key_lock();
        let playhead = self.engine.transport.position_ticks();
        self.nav.ruler.open_at(playhead, &self.nav.tempo);
        self.reveal_ruler_cursor();
        // Short enough to sit whole beside the mode tag at 60 columns.
        self.flash("parts, tempo, time sig, chords \u{00b7} esc closes");
    }

    /// The ruler gives way to a mode opened over it. The space menu still
    /// works while the strip is up, and the loop editor, the instrument
    /// menu and the piano roll's edit mode each want every key the ruler
    /// would otherwise take — so whichever of them opened last wins, and
    /// the ruler closes rather than leave the new mode dead under it.
    pub(crate) fn reconcile_ruler(&mut self) {
        let nav = &self.nav;
        let edit_mode = nav.focused_pane == Pane::ClipView && nav.clip_view.piano_roll.edit_mode;
        if nav.ruler.open && (nav.loop_editor.active || nav.instrument_modal.open || edit_mode) {
            self.close_ruler();
        }
    }

    /// The ruler down, a point it carries put down where it is — the
    /// carry's one undo step kept, as Enter and Esc keep it.
    pub(crate) fn close_ruler(&mut self) {
        self.drop_held_edit();
        self.nav.ruler.close();
    }

    /// A key while the ruler has the keyboard.
    pub(crate) fn handle_ruler_key(&mut self, key: crossterm::event::KeyEvent) {
        use crate::debug_log as dbg;
        // Listening for a chord, or picking a progression to stamp: those
        // two take the keys until they are done.
        if self.nav.ruler.learn.is_some() {
            return self.handle_chord_learn_key(key);
        }
        if self.nav.ruler.stamp.is_some() {
            return self.handle_stamp_key(key);
        }
        let chords = self.nav.ruler.row == RulerRow::Chords;
        // On the chords row Shift and ←/→ are H and L, a chord's end.
        let key = if chords { capital(key, Arrows::Across) } else { key };
        // A held point takes only the keys that carry it and put it down —
        // and, a chord, the two that set its end: anything else would land
        // inside the carry's one undo step.
        let carrying = matches!(
            key.code,
            KeyCode::Char('h') | KeyCode::Char('l') | KeyCode::Left | KeyCode::Right | KeyCode::Enter | KeyCode::Esc
        ) || (chords && matches!(key.code, KeyCode::Char('H') | KeyCode::Char('L')));
        if self.nav.ruler.held && !carrying {
            return self.flash("holding \u{00b7} h/l move it \u{00b7} enter puts it down first");
        }
        // A boundary held takes Enter and Esc to put it down, not to loop.
        if self.nav.ruler.row == RulerRow::Section && !self.nav.ruler.held && self.handle_section_row_key(key) {
            return;
        }
        match key.code {
            KeyCode::Esc if self.nav.ruler.held => self.drop_ruler_point(),
            KeyCode::Esc => {
                dbg::user("ruler: Esc → close");
                self.nav.ruler.close();
            }
            KeyCode::Char('h') | KeyCode::Left => self.step_ruler_cursor(false),
            KeyCode::Char('l') | KeyCode::Right => self.step_ruler_cursor(true),
            KeyCode::Char('j') | KeyCode::Down => self.nav.ruler.change_row(true, &self.nav.tempo),
            KeyCode::Char('k') | KeyCode::Up => self.nav.ruler.change_row(false, &self.nav.tempo),
            KeyCode::Enter if self.nav.ruler.held => self.drop_ruler_point(),
            KeyCode::Enter => self.hold_ruler_point(),
            KeyCode::Char('H') | KeyCode::Char('L') if chords && self.nav.ruler.held => {
                self.step_chord_end(key.code == KeyCode::Char('L'));
            }
            KeyCode::Char('H') | KeyCode::Char('L') if chords => {
                self.flash("enter holds the chord \u{00b7} then H/L set where it ends");
            }
            KeyCode::Char('a') => self.ask_ruler_value(),
            KeyCode::Char('d') => self.ask_ruler_delete(),
            KeyCode::Char('r') if chords => self.start_chord_learn(),
            KeyCode::Char('r') => self.toggle_ruler_ramp(),
            KeyCode::Char('P') if chords => self.start_stamp(),
            KeyCode::Char('f') if chords => self.follow_from_ruler(),
            KeyCode::Char('y') => self.copy_ruler_points(),
            KeyCode::Char('p') => self.ask_ruler_paste(),
            KeyCode::Char('g') if self.nav.ruler.row.walks_beats() => {
                self.nav.ruler.beats = !self.nav.ruler.beats;
                let row = self.nav.ruler.row.label();
                self.flash(if self.nav.ruler.beats { format!("{row} cursor: beats") } else { format!("{row} cursor: bars") });
            }
            KeyCode::Char('+') | KeyCode::Char('=') => self.nudge_tempo(1.0),
            KeyCode::Char('-') => self.nudge_tempo(-1.0),
            _ => dbg::user(&format!("ruler: ignored key {:?}", key.code)),
        }
    }

    /// Keep the ruler's cursor in the lanes.
    fn reveal_ruler_cursor(&mut self) {
        let at = self.nav.ruler.cursor;
        self.nav.timeline.reveal(at, at + 1, &self.nav.tempo);
    }

    /// h/l: the cursor a step along — carrying the held point with it. A
    /// carry is not an undo step until the point is put down.
    fn step_ruler_cursor(&mut self, forward: bool) {
        let from = self.nav.ruler.cursor;
        let to = self.nav.ruler.next_cursor(&self.nav.tempo, forward);
        if to == from {
            return;
        }
        if self.nav.ruler.held && self.nav.ruler.row == RulerRow::Chords {
            match ruler::move_chord(&self.nav.chords, &self.nav.tempo, from, to) {
                Ok(track) => {
                    self.nav.chords = track;
                    self.push_chord_map();
                }
                Err(why) => return self.flash(why),
            }
        } else if self.nav.ruler.held {
            let row = self.nav.ruler.row;
            match ruler::move_point(&self.nav.tempo, row, from, to) {
                Ok(map) => {
                    self.nav.tempo = Arc::new(map);
                    self.push_tempo_map();
                    if row == RulerRow::Signature {
                        if let Some(words) = ruler::short_bar_words(&self.nav.tempo) {
                            self.flash(words);
                        }
                    }
                }
                Err(why) => return self.flash(why),
            }
        }
        self.nav.ruler.cursor = to;
        self.reveal_ruler_cursor();
    }

    /// Enter on a point: pick it up, so h/l carry it. The map as it is now
    /// is the carry's one undo step, whatever it takes to get there.
    pub(super) fn hold_ruler_point(&mut self) {
        let ruler = &self.nav.ruler;
        let map = &self.nav.tempo;
        let chords = ruler.row == RulerRow::Chords;
        let here = if chords { ruler::chord_index_at(&self.nav.chords, ruler.cursor) } else { ruler.point_here(map) };
        match here {
            None => self.flash(format!("no {} here \u{00b7} a adds one", ruler.row.noun())),
            // The first section is a boundary like the rest; bar 1's tempo
            // and signature are the song's own.
            Some(0) if !chords && ruler.row != RulerRow::Section => {
                self.flash(format!("bar 1's {} stays at bar 1 \u{00b7} a changes it", ruler.row.first_noun()))
            }
            Some(_) => {
                let scope = if chords { UndoScope::Chords } else { UndoScope::Tempo };
                // Whatever was held before is a step of its own first.
                self.drop_held_edit();
                self.held_edit = Some((self.nav.undo_checkpoint(scope), "move on the ruler"));
                self.nav.ruler.held = true;
                self.flash(if chords {
                    "holding \u{00b7} h/l move it \u{00b7} H/L its end \u{00b7} enter puts it down"
                } else {
                    "holding \u{00b7} h/l move it \u{00b7} enter puts it down"
                });
            }
        }
    }

    /// Enter or Esc while holding: put the point down where it is.
    fn drop_ruler_point(&mut self) {
        self.drop_held_edit();
        let map = &self.nav.tempo;
        let cursor = self.nav.ruler.cursor;
        // A chord is put down by name: "Cm7 at bar 3".
        let mut words = match ruler::chord_index_at(&self.nav.chords, cursor) {
            Some(i) if self.nav.ruler.row == RulerRow::Chords => ruler::chord_words(map, &self.nav.chords.points()[i]),
            _ => format!("{} at {}", self.nav.ruler.row.noun(), ruler::at_words(map, cursor)),
        };
        // The first section's start carried past bar 1 leaves bars before
        // it in no section — allowed, as markers move freely in Ableton and
        // Bitwig, and said, so it is never a surprise.
        let first = self.nav.ruler.row == RulerRow::Section && ruler::point_at(map, RulerRow::Section, cursor) == Some(0);
        if first && map.bar_at(cursor) > 0 {
            words = format!("{words} \u{00b7} bars 1\u{2013}{} are in no section", map.bar_at(cursor));
        }
        self.flash(words);
    }

    /// Let go of a held edit — a ruler point carried, or the key cell's
    /// turns — making it, from Enter to here, one step on the undo stack.
    /// Called on every way out of a hold: Enter, Esc, closing the ruler, a
    /// mode opened over it, and `u` or Ctrl+R, which then undo or redo the
    /// held edit itself.
    pub(crate) fn drop_held_edit(&mut self) {
        self.nav.ruler.held = false;
        // The playground's held edit is this one too: kept, and let go —
        // a circle being carried put down where it can land.
        let held = self.nav.playground_screen.held.take();
        if let Some(held) = held.filter(|h| h.what == phosphor_app::playground::screen::Holding::Move) {
            self.nav.playground.land(held.index);
        }
        if let Some((before, label)) = self.held_edit.take() {
            self.nav.commit_undo(before, label);
        }
    }

    /// `a`: type a value for the point under the cursor, or for a new one
    /// there. The field opens holding what is in force at the cursor.
    fn ask_ruler_value(&mut self) {
        let map = &self.nav.tempo;
        let at = self.nav.ruler.cursor;
        if self.nav.ruler.row == RulerRow::Signature && !map.is_bar_line(at) {
            return self.flash(ruler::SIG_ON_BAR_LINES);
        }
        let current = match self.nav.ruler.row {
            // The sections row names rather than values: its `a` is its own.
            RulerRow::Section => return,
            RulerRow::Tempo => bpm_words(map.centibpm_at(at)),
            RulerRow::Signature => map.signature_at(at).to_string(),
            // The chord in force here, ready to be changed — or nothing to
            // type over on an empty row.
            RulerRow::Chords => self.nav.chords.chord_at(at).map(|c| c.name()).unwrap_or_default(),
        };
        self.nav.input_modal.open_named(InputModalKind::RulerValue, &current);
    }

    /// The typed value, from the field `a` opened. Every change is said
    /// with the bars it reaches: bar 1's is the whole song's.
    pub(crate) fn ruler_value_typed(&mut self, text: &str) {
        let at = self.nav.ruler.cursor;
        let map = &self.nav.tempo;
        match self.nav.ruler.row {
            // Never asked for: see `ask_ruler_value`.
            RulerRow::Section => {}
            RulerRow::Tempo => match (parse_bpm(text), Signature::parse(text)) {
                (Ok(centi), _) => {
                    let next = ruler::set_tempo(map, at, centi);
                    let words = ruler::tempo_set_words(&next, at);
                    self.change_tempo_map(next, "ruler value", None);
                    self.flash(words);
                }
                // A signature typed on the tempo row — the row the strip
                // opens on — is a signature: it goes on the row below.
                (Err(_), Ok(sig)) => self.put_signature(at, sig, true),
                (Err(why), Err(_)) => self.flash(format!("{why} \u{00b7} a again")),
            },
            RulerRow::Signature => match ruler::read_signature(text, map.signature_at(at)) {
                Ok(sig) => self.put_signature(at, sig, false),
                Err(why) => self.flash(format!("{why} \u{00b7} a again")),
            },
            RulerRow::Chords => self.chord_typed(text),
        }
    }

    /// `sig` from the bar line at `at`, said with the bars it reaches; the
    /// cursor goes to the signature row when it came from another.
    fn put_signature(&mut self, at: i64, sig: Signature, from_another_row: bool) {
        if !self.nav.tempo.is_bar_line(at) {
            return self.flash(ruler::SIG_ON_BAR_LINES);
        }
        let next = ruler::set_signature(&self.nav.tempo, at, sig);
        let words = ruler::signature_set_words(&next, at);
        self.change_tempo_map(next, "ruler value", None);
        // Once the change has landed, the cursor goes where it did.
        if from_another_row {
            self.nav.ruler.change_row(true, &self.nav.tempo);
        }
        self.flash(words);
    }

    /// `d`: ask before taking the point under the cursor away.
    fn ask_ruler_delete(&mut self) {
        let row = self.nav.ruler.row;
        let at = self.nav.ruler.cursor;
        // Refusals are said straight away rather than asked about.
        let refused = match row {
            RulerRow::Chords => ruler::delete_chord(&self.nav.chords, at).err(),
            _ => ruler::delete(&self.nav.tempo, row, at).err(),
        };
        if let Some(why) = refused {
            return self.flash(why);
        }
        // A chord is asked about by name: "Delete Cm7 at bar 3?"
        let what = match (row, ruler::chord_index_at(&self.nav.chords, at)) {
            (RulerRow::Chords, Some(i)) => ruler::chord_words(&self.nav.tempo, &self.nav.chords.points()[i]),
            _ => format!("the {} at {}", row.noun(), ruler::at_words(&self.nav.tempo, at)),
        };
        let question = format!("Delete {what}?  y/n");
        self.nav.confirm_modal.show(ConfirmKind::DeleteRulerPoint, &question);
    }

    /// The answer to `d`'s question was yes.
    pub(crate) fn delete_ruler_point(&mut self) {
        let row = self.nav.ruler.row;
        let at = self.nav.ruler.cursor;
        if row == RulerRow::Chords {
            return self.delete_chord_here();
        }
        match ruler::delete(&self.nav.tempo, row, at) {
            Ok(map) => {
                let words = format!("{} at {} deleted \u{00b7} u brings it back", row.noun(), ruler::at_words(&map, at));
                self.change_tempo_map(map, "delete on the ruler", None);
                self.flash(words);
            }
            Err(why) => self.flash(why),
        }
    }

    /// `r`: the segment the cursor is in, a ramp or a jump again.
    fn toggle_ruler_ramp(&mut self) {
        if self.nav.ruler.row != RulerRow::Tempo {
            return self.flash("r ramps tempo \u{00b7} k to the tempo row");
        }
        let at = self.nav.ruler.cursor;
        match ruler::toggle_ramp(&self.nav.tempo, at) {
            Ok((map, ramp)) => {
                let index = map.tempo_point_at(at);
                let words = if ramp {
                    ruler::tempo_words(&map, index)
                } else {
                    format!("{} \u{00b7} jumps", ruler::tempo_words(&map, index))
                };
                self.change_tempo_map(map, "ramp", None);
                self.flash(words);
            }
            Err(why) => self.flash(why),
        }
    }

    /// `y`: the point under the cursor, or the row's points inside the
    /// loop brace when it is on.
    fn copy_ruler_points(&mut self) {
        let row = self.nav.ruler.row;
        let le = &self.nav.loop_editor;
        let brace = le.enabled.then_some((le.start, le.end));
        let copied = match row {
            RulerRow::Chords => ruler::copy_chords(&self.nav.chords, self.nav.ruler.cursor, brace),
            _ => ruler::copy(&self.nav.tempo, row, self.nav.ruler.cursor, brace),
        };
        match copied {
            Some(clip) => {
                let n = clip.len();
                self.nav.ruler.clip = Some(clip);
                self.flash(format!(
                    "{n} {}{} copied \u{00b7} p lays {} down at the cursor",
                    row.noun(),
                    if n == 1 { "" } else { "s" },
                    if n == 1 { "it" } else { "them" },
                ));
                // `d` takes the one point under the cursor, not a stretch.
                self.copied(if brace.is_some() { Cut::Never("a stretch of points") } else { Cut::Key('d') });
            }
            None => self.flash(format!("no {} here \u{00b7} or turn the loop brace on to copy a stretch", row.noun())),
        }
    }

    /// `p`: lay the copied points down at the cursor — asking first when
    /// that would replace points already there.
    fn ask_ruler_paste(&mut self) {
        let Some(clip) = self.nav.ruler.clip.as_ref() else {
            return self.flash(if self.nav.ruler.row == RulerRow::Chords {
                "nothing copied \u{00b7} P puts in a progression"
            } else {
                "nothing copied \u{00b7} y on a point first"
            });
        };
        if clip.row() != self.nav.ruler.row {
            return self.flash(format!("those are {}s \u{00b7} j/k to their row", clip.row().noun()));
        }
        if self.nav.ruler.row == RulerRow::Signature && !self.nav.tempo.is_bar_line(self.nav.ruler.cursor) {
            return self.flash(ruler::SIG_ON_BAR_LINES);
        }
        let replaced = match clip {
            ruler::RulerClip::Chords(points) => ruler::chords_replaced(&self.nav.chords, points, self.nav.ruler.cursor),
            _ => ruler::paste_replaces(&self.nav.tempo, clip, self.nav.ruler.cursor),
        };
        if replaced > 0 {
            let question = format!("Replace {replaced} point{}?  y/n", if replaced == 1 { "" } else { "s" });
            self.nav.confirm_modal.show(ConfirmKind::PasteRulerPoints, &question);
        } else {
            self.paste_ruler_points();
        }
    }

    /// Lay the copied points down at the cursor.
    pub(crate) fn paste_ruler_points(&mut self) {
        let Some(clip) = self.nav.ruler.clip.clone() else { return };
        let at = self.nav.ruler.cursor;
        if let ruler::RulerClip::Chords(points) = &clip {
            let track = ruler::paste_chords(&self.nav.chords, points, at);
            self.change_chords(track, "paste on the ruler");
            return self.flash(format!("pasted at {} \u{00b7} u takes it back", ruler::at_words(&self.nav.tempo, at)));
        }
        let map = ruler::paste(&self.nav.tempo, &clip, at);
        let words = ruler::short_bar_words(&map).unwrap_or_else(|| {
            format!("pasted at {} \u{00b7} u takes it back", ruler::at_words(&map, at))
        });
        self.change_tempo_map(map, "paste on the ruler", None);
        self.flash(words);
    }
}
