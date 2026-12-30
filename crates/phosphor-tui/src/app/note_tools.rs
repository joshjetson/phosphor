//! App methods: the piano roll's note tools — their keys (`Q ; D t F E`,
//! `{ }` and `?` on a highlight), the notes menu, and the cards' live
//! preview.
//!
//! Every tool goes one road: the target picked (the edit-mode selection,
//! the highlight, or else the whole clip), the tool from
//! `phosphor_app::note_tools` run on the clip's notes, the highlight or
//! selection carried onto what the tool made, one undo step, the clip
//! sent to the audio thread, and a line saying what happened. A card
//! (`phosphor_app::state::note_card`) runs its tool again on the notes as
//! they stood when it opened every time a row changes, so the player
//! hears it before Enter keeps it; Esc puts the clip back.

use super::*;
use phosphor_app::note_tools::{self, Quantize};
use phosphor_app::state::context_menu::{ContextMenu, MenuAction, Scope};
use phosphor_app::state::note_card::{Applied, Card, CardContext, Direct, OpenCard};
use phosphor_core::clip::NoteSnapshot;

/// "1 note", "12 notes".
fn notes_word(n: usize) -> String {
    format!("{n} note{}", if n == 1 { "" } else { "s" })
}

impl App {
    /// What the tools act on, by place in the open clip: the edit-mode
    /// selection, or the highlight's notes; with neither, every note,
    /// and `true`. A highlight over no notes is an empty target.
    pub(crate) fn tool_target(&self) -> Option<(Vec<usize>, bool)> {
        let clip = self.nav.active_clip().filter(|c| c.audio.is_none())?;
        let pr = &self.nav.clip_view.piano_roll;
        if !self.picked_any() {
            return Some(((0..clip.notes.len()).collect(), true));
        }
        let picked = if pr.edit_mode { pr.edit_selected.clone() } else { pr.highlighted_notes(clip) };
        Some((picked.into_iter().filter(|&i| i < clip.notes.len()).collect(), false))
    }

    /// Whether notes are picked: an edit-mode selection, or a highlight.
    fn picked_any(&self) -> bool {
        let pr = &self.nav.clip_view.piano_roll;
        if pr.edit_mode { !pr.edit_selected.is_empty() } else { pr.has_highlights() }
    }

    /// The song where `target` is, as a tool needs it.
    fn tool_context(&self, target: &[usize], whole: bool) -> Option<CardContext> {
        let clip = self.nav.active_clip()?;
        let pr = &self.nav.clip_view.piano_roll;
        let len = clip.content_ticks().max(1);
        let picked = || target.iter().filter_map(|&i| clip.notes.get(i));
        let span = match pr.highlight_range().filter(|_| !pr.edit_mode) {
            Some((s, e)) => (clip.column_tick(s, pr.column_count), clip.column_tick(e + 1, pr.column_count)),
            None if !whole => (
                picked().map(|n| n.start_tick).min().unwrap_or(0),
                picked().map(NoteSnapshot::end_tick).max().unwrap_or(len),
            ),
            None => (0, len),
        };
        let first = picked().map(|n| n.start_tick).min().unwrap_or(0);
        let at = clip.start_tick + first;
        Some(CardContext {
            len,
            span,
            mask: self.nav.chord_map.scale_at(at),
            cursor_note: pr.cursor_note,
            bpm: self.nav.tempo.bpm_at(at),
        })
    }

    /// The target as a tool left it: what the highlight now holds, or the
    /// edit-mode selection.
    fn keep_target(&mut self, target: &[usize]) {
        let count = self.nav.active_clip().map_or(0, |c| c.notes.len());
        let pr = &mut self.nav.clip_view.piano_roll;
        pr.selected_note_indices.clear();
        if pr.edit_mode {
            pr.edit_selected = target.to_vec();
            if pr.edit_cursor >= count {
                pr.edit_cursor = target.first().copied().unwrap_or(0).min(count.saturating_sub(1));
            }
        } else if pr.has_highlights() {
            self.carry_chosen(target);
        }
    }

    /// The target, or why there is none said.
    fn picked_or_say(&mut self) -> Option<(Vec<usize>, bool)> {
        let Some((target, whole)) = self.tool_target() else {
            self.flash("open a clip of notes first");
            return None;
        };
        if target.is_empty() {
            self.flash(if whole { "nothing to change \u{b7} the clip is empty" } else { "no notes in the highlight" });
            return None;
        }
        Some((target, whole))
    }

    /// Run `tool` on the target as one undo step named `label`. Says why
    /// not when there is nothing to run it on. Returns what it did, and
    /// whether the target was the whole clip.
    fn run_tool(
        &mut self,
        label: &'static str,
        tool: impl FnOnce(&mut Vec<NoteSnapshot>, &[usize], &CardContext) -> Applied,
    ) -> Option<(Applied, bool)> {
        let (target, whole) = self.picked_or_say()?;
        let before = self.checkpoint_viewed_track();
        self.run_tool_on(label, before, &target, whole, tool)
    }

    /// [`Self::run_tool`] on a target already picked, into the undo step
    /// `before` opened — for a tool that changes the clip first.
    fn run_tool_on(
        &mut self,
        label: &'static str,
        before: Option<crate::state::undo::StateSlice>,
        target: &[usize],
        whole: bool,
        tool: impl FnOnce(&mut Vec<NoteSnapshot>, &[usize], &CardContext) -> Applied,
    ) -> Option<(Applied, bool)> {
        let ctx = self.tool_context(target, whole)?;
        let clip = self.nav.active_clip_mut()?;
        let count = clip.notes.len();
        let applied = tool(&mut clip.notes, target, &ctx);
        let fewer = clip.notes.len() < count;
        if !whole {
            self.keep_target(&applied.target);
        }
        self.commit_viewed_track(before, label);
        self.send_clip_update();
        // A note taken away may be sounding.
        if fewer {
            self.engine.panic();
        }
        Some((applied, whole))
    }

    /// A key on the piano roll that is a note tool's: taken, or not.
    /// Browsing and edit mode alike; the cards and the menu have their
    /// own keys while they are up.
    pub(crate) fn note_tool_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let chose = self.picked_any();
        match key.code {
            KeyCode::Char('d') if ctrl => self.duplicate_notes(),
            _ if ctrl => return false,
            KeyCode::Char('Q') => self.quantize_now(),
            KeyCode::Char(';') => self.open_card(Card::Groove),
            KeyCode::Char('D') => self.duplicate_notes(),
            KeyCode::Char('t') => self.chop_notes(),
            KeyCode::Char('F') => self.fit_notes_to_scale(),
            KeyCode::Char('E') => self.legato_notes(),
            KeyCode::Char('?') => self.open_notes_menu(None),
            KeyCode::Char(c @ ('{' | '}')) if chose => self.notes_by_octave(c == '}'),
            _ => return false,
        }
        true
    }

    /// `Q`: quantize the target with the quantize card's settings.
    pub(crate) fn quantize_now(&mut self) {
        let q = self.nav.card_settings.quantize;
        let s = self.nav.card_settings.clone();
        let Some((applied, whole)) = self.run_tool("quantize", |notes, target, ctx| Card::Quantize.apply(&s, notes, target, 0, ctx)) else {
            return;
        };
        self.flash(quantize_words(&q, applied.changed, whole));
    }

    /// Every note of the target back where it was played.
    fn played_back(&mut self) {
        let q = Quantize { strength: 0, ..self.nav.card_settings.quantize };
        let Some((applied, _)) = self.run_tool("played timing back", |notes, target, ctx| {
            let (changed, target) = note_tools::quantize(notes, target, q, ctx.len);
            Applied { changed, target }
        }) else {
            return;
        };
        self.flash(match applied.changed {
            0 => "these notes are where they were played".to_string(),
            n => format!("played timing back on {}", notes_word(n)),
        });
    }

    /// `F`: every note of the target to the nearest note of the scale in
    /// force where it starts — a chord's, else the song key's.
    fn fit_notes_to_scale(&mut self) {
        if !self.nav.roll_is_pitched() {
            return self.flash("drum rows are sounds \u{00b7} they don't fit a key");
        }
        if self.nav.chord_map.nothing_to_follow() {
            return self.flash("no key or chords to fit to \u{b7} set a key first");
        }
        let map = std::sync::Arc::clone(&self.nav.chord_map);
        let start = self.nav.active_clip().map_or(0, |c| c.start_tick);
        let Some((applied, _)) = self.run_tool("fit to scale", |notes, target, _| Applied {
            changed: note_tools::fit_to_scale(notes, target, |tick| map.scale_at(start + tick)),
            target: target.to_vec(),
        }) else {
            return;
        };
        let to = match self.nav.chords.key() {
            Some(key) if self.nav.chords.is_empty() => key.name(),
            _ => "the chords".to_string(),
        };
        self.flash(format!("fit {} to {to} \u{b7} {} moved", notes_word(applied.target.len()), applied.changed));
    }

    /// `E`: each note held to the next start.
    fn legato_notes(&mut self) {
        let Some((applied, _)) = self.run_tool("legato", |notes, target, _| Applied {
            changed: note_tools::legato(notes, target),
            target: target.to_vec(),
        }) else {
            return;
        };
        self.flash(format!("legato on {}", notes_word(applied.changed)));
    }

    /// `{` `}` with notes picked: them an octave down or up.
    fn notes_by_octave(&mut self, up: bool) {
        let by = if up { 12 } else { -12 };
        if !self.nav.clip_view.piano_roll.edit_mode {
            return self.move_highlighted_notes(0, by);
        }
        self.run_tool("move notes", |notes, target, _| {
            for &i in target {
                notes[i].note = (i32::from(notes[i].note) + by).clamp(0, 127) as u8;
            }
            Applied { changed: target.len(), target: target.to_vec() }
        });
    }

    /// Folded to the song key, j/k on a highlight move its notes a step
    /// of the key — a note off it onto the next one. Answers whether the
    /// roll was folded.
    pub(crate) fn notes_by_scale_step(&mut self, up: bool) -> bool {
        let pr = &self.nav.clip_view.piano_roll;
        let Some(key) = self.nav.chords.key().filter(|_| pr.folded && pr.has_highlights()) else { return false };
        let mask = key.mask();
        let moved = self.run_tool("move notes", |notes, target, _| {
            let mut changed = 0;
            for &i in target {
                if let Some(to) = note_tools::scale_step(notes[i].note, mask, up) {
                    changed += usize::from(to != notes[i].note);
                    notes[i].note = to;
                }
            }
            Applied { changed, target: target.to_vec() }
        });
        // The rows the highlight holds go with the notes.
        if let (Some((applied, _)), Some(clip)) = (moved, self.nav.active_clip()) {
            let pitches: Vec<u8> = applied.target.iter().filter_map(|&i| clip.notes.get(i).map(|n| n.note)).collect();
            let pr = &mut self.nav.clip_view.piano_roll;
            if let (Some(&lo), Some(&hi), Some(_)) = (pitches.iter().min(), pitches.iter().max(), pr.row_highlight_range()) {
                pr.row_highlight_low = Some(lo);
                pr.row_highlight_high = Some(hi);
                self.carry_chosen(&applied.target);
            }
        }
        true
    }

    /// `D` (and Ctrl+D): the picked notes again right after the stretch
    /// they were picked from, the highlight onto the copy — so D D D lays
    /// a run. A copy past the clip's end grows the clip to the bar, where
    /// nothing is in the way.
    fn duplicate_notes(&mut self) {
        // A stretch of time to copy: columns, not rows alone.
        let pr = &self.nav.clip_view.piano_roll;
        if !(self.picked_any() && (pr.edit_mode || pr.highlight_range().is_some())) {
            return self.flash("highlight notes to duplicate \u{b7} H/L picks columns");
        }
        let Some((target, whole)) = self.picked_or_say() else { return };
        let Some(ctx) = self.tool_context(&target, whole) else { return };
        let Some((ti, ci)) = self.nav.clip_view_target else { return };
        // Before the clip grows, so the one step takes the growth back too.
        let before = self.checkpoint_viewed_track();
        // The stretch to copy: the highlight's columns, or the selection's
        // notes out to the grid lines round them.
        let step = self.nav.clip_view.piano_roll.grid.step_ticks(Transport::PPQ);
        let (from, to) = if self.nav.clip_view.piano_roll.edit_mode {
            (ctx.span.0.div_euclid(step) * step, (ctx.span.1 + step - 1).div_euclid(step) * step)
        } else {
            ctx.span
        };
        let by = (to - from).max(1);
        let reach = target.iter().filter_map(|&i| self.nav.active_clip()?.notes.get(i)).map(|n| n.end_tick() + by).max().unwrap_or(0);
        let grown = self.grow_for(ti, ci, reach);
        let room = self.nav.active_clip().map_or(0, |c| c.content_ticks());
        let Some((applied, _)) = self.run_tool_on("duplicate notes", before, &target, whole, |notes, target, _| Applied {
            changed: 0,
            target: note_tools::duplicate(notes, target, by, room),
        }) else {
            return;
        };
        if grown {
            self.sync_clip_to_audio(ti, ci);
        }
        // The highlight onto the copy, its columns as wide as before.
        let pr = &mut self.nav.clip_view.piano_roll;
        if let (false, Some((s, e))) = (pr.edit_mode, pr.highlight_range()) {
            let width = e - s + 1;
            pr.highlight_start = Some(s + width);
            pr.highlight_end = Some(e + width);
            self.carry_chosen(&applied.target);
        }
        let bar = self.nav.active_clip().map_or(1, |c| self.nav.tempo.bar_at(c.start_tick + to) + 1);
        let made = applied.target.len();
        let left = target.len().saturating_sub(made);
        self.flash(if left > 0 && made == 0 {
            "no room after the clip's end \u{b7} nothing copied".to_string()
        } else if left > 0 {
            format!("duplicated {} \u{b7} {left} past the end left out", notes_word(made))
        } else {
            format!("duplicated {} after bar {bar}", notes_word(made))
        });
    }

    /// The open clip grown to the bar line past `reach` ticks into it, so
    /// a duplicate fits — not a looped or linked clip, and never into the
    /// next clip on the track. Answers whether it grew.
    fn grow_for(&mut self, ti: usize, ci: usize, reach: i64) -> bool {
        let Some(track) = self.nav.tracks.get(ti) else { return false };
        let Some(clip) = track.clips.get(ci) else { return false };
        if reach <= clip.length_ticks || clip.loop_ticks.is_some() || !self.nav.link_copies(ti, ci).is_empty() {
            return false;
        }
        let map = &self.nav.tempo;
        let want = map.bar_start(map.bar_at(clip.start_tick + reach - 1) + 1) - clip.start_tick;
        let next = track.clips.iter().map(|c| c.start_tick).filter(|&s| s > clip.start_tick).min();
        let length = next.map_or(want, |n| want.min(n - clip.start_tick));
        if length <= clip.length_ticks {
            return false;
        }
        let clip = &mut self.nav.tracks[ti].clips[ci];
        clip.resplit(length);
        clip.length_ticks = length;
        clip.width = crate::state::Clip::width_for(length);
        true
    }

    /// `t`: with notes picked, each cut at every line of the roll's grid;
    /// with none, the note under the cursor cut where the cursor is.
    fn chop_notes(&mut self) {
        let grid = self.nav.clip_view.piano_roll.grid;
        if self.picked_any() {
            let step = grid.step_ticks(Transport::PPQ);
            let Some((applied, _)) = self.run_tool("chop notes", |notes, target, _| {
                let pieces = note_tools::chop(notes, target, step);
                Applied { changed: pieces.len(), target: pieces }
            }) else {
                return;
            };
            return self.flash(format!("chopped into {} at {}", notes_word(applied.changed), grid.label()));
        }
        let Some(clip) = self.nav.active_clip() else { return };
        let pr = &self.nav.clip_view.piano_roll;
        let (note, at) = if pr.edit_mode {
            // The cursor's note, at the grid line nearest its middle.
            let Some(n) = clip.notes.get(pr.edit_cursor) else { return self.flash("no note under the cursor to cut") };
            (Some(pr.edit_cursor), grid.snap_ticks(n.start_tick + n.duration_ticks / 2, Transport::PPQ))
        } else {
            (pr.note_under_cursor(clip), clip.column_tick(pr.column, pr.column_count))
        };
        let Some(i) = note else { return self.flash("no note under the cursor to cut") };
        let mut cut = None;
        let done = self.run_tool("cut note", |notes, _, _| {
            cut = note_tools::chop_at(notes, i, at);
            Applied { changed: usize::from(cut.is_some()), target: Vec::new() }
        });
        if done.is_some() && cut.is_none() {
            self.flash("the cursor is on the note's start \u{b7} move in");
        } else if done.is_some() {
            self.flash("cut the note at the cursor");
        }
    }

    /// A tool from the notes menu that has no settings.
    pub(crate) fn run_direct_tool(&mut self, tool: Direct) {
        match tool {
            Direct::PlayedBack => self.played_back(),
            Direct::Glue => {
                if let Some((applied, _)) = self.run_tool("glue notes", |notes, target, _| {
                    let before = notes.len();
                    let joined = note_tools::glue(notes, target);
                    Applied { changed: before - notes.len(), target: joined }
                }) {
                    self.flash(match applied.changed {
                        0 => "no touching notes of one key to glue".to_string(),
                        n => format!("glued \u{b7} {} fewer", notes_word(n)),
                    });
                }
            }
            Direct::Reverse => {
                if let Some((applied, _)) = self.run_tool("reverse notes", |notes, target, ctx| Applied {
                    changed: note_tools::reverse(notes, target, ctx.span),
                    target: target.to_vec(),
                }) {
                    self.flash(format!("reversed {}", notes_word(applied.target.len())));
                }
            }
        }
    }

    // ── The notes menu ──

    /// `?` in the roll, or a right-click on its empty grid at `at`: the
    /// notes menu, about the target.
    pub(crate) fn open_notes_menu(&mut self, at: Option<(u16, u16)>) {
        let Some((target, whole)) = self.tool_target() else { return self.flash("open a clip of notes first") };
        let title = if whole { "whole clip".to_string() } else { notes_word(target.len()) };
        let at = at.unwrap_or_else(|| self.roll_cursor_spot());
        let chose = !whole;
        let standing = Scope::Notes
            .lines()
            .iter()
            .map(|line| {
                let dim = matches!(line, phosphor_app::state::context_menu::Line::Item { action: MenuAction::NoteKey('D' | '{' | '}'), .. }) && !chose;
                phosphor_app::state::context_menu::Standing { dim, state: None }
            })
            .collect();
        self.nav.context_menu = Some(ContextMenu::new(Scope::Notes, title, self.nav.track_cursor, at, standing));
    }

    /// Where the roll's cursor is on the screen, for a menu the keys open.
    fn roll_cursor_spot(&self) -> (u16, u16) {
        use crate::ui::hit::Target;
        let cursor = self.nav.clip_view.piano_roll.cursor_note;
        let row = |t: Target| matches!(t, Target::RollRow { pitch, .. } if pitch == cursor);
        self.mouse
            .hits
            .nearest(0, 0, row)
            .or_else(|| self.mouse.hits.nearest(0, 0, |t| matches!(t, Target::RollRow { .. })))
            .map_or((0, 0), |(r, _)| (r.x + 2, r.y))
    }

    /// An item of the notes menu chosen.
    pub(crate) fn run_notes_item(&mut self, action: MenuAction) {
        match action {
            MenuAction::NoteKey(c) => {
                self.press_code(KeyCode::Char(c), KeyModifiers::NONE);
            }
            MenuAction::NoteCard(card) => self.open_card(card),
            MenuAction::NoteTool(tool) => self.run_direct_tool(tool),
            _ => {}
        }
    }

    // ── The cards ──

    /// Open `card` over the roll, on the target, and play its first
    /// preview.
    pub(crate) fn open_card(&mut self, card: Card) {
        if self.engine.transport.is_recording() {
            return self.flash("stop recording first \u{b7} the take would land under it");
        }
        let Some((target, whole)) = self.tool_target() else { return self.flash("open a clip of notes first") };
        let groove = card == Card::Groove;
        if target.is_empty() && !groove {
            return self.flash(if whole { "nothing to change \u{b7} the clip is empty" } else { "no notes in the highlight" });
        }
        let Some(ctx) = self.tool_context(&target, whole) else { return };
        let Some(clip) = self.nav.active_clip() else { return };
        let (base, base_groove) = (clip.notes.clone(), clip.groove);
        if groove {
            self.nav.card_settings.groove = base_groove.unwrap_or(phosphor_core::groove::Groove {
                push_ms: 0,
                swing: phosphor_core::groove::MIN_SWING,
                ..self.nav.card_settings.groove
            });
        }
        self.drop_held_edit();
        if let Some(before) = self.checkpoint_viewed_track() {
            self.held_edit = Some((before, card.title()));
        }
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
        self.nav.note_card = Some(OpenCard { card, row: 0, base, base_groove, target, whole, seed, ctx, changed: 0 });
        self.preview_card();
    }

    /// The card's tool run again on the notes as the card found them, and
    /// played.
    fn preview_card(&mut self) {
        let Some(open) = self.nav.note_card.as_ref() else { return };
        let (card, ctx, seed) = (open.card, open.ctx, open.seed);
        let mut notes = open.base.clone();
        let target = open.target.clone();
        let base_groove = open.base_groove;
        let applied = card.apply(&self.nav.card_settings, &mut notes, &target, seed, &ctx);
        let groove = if card == Card::Groove { Some(self.nav.card_settings.groove).filter(|g| !g.is_off()) } else { base_groove };
        if let Some(open) = self.nav.note_card.as_mut() {
            open.changed = applied.changed;
        }
        if card == Card::SelectBy {
            return;
        }
        if let Some(clip) = self.nav.active_clip_mut() {
            clip.notes = notes;
            clip.groove = groove;
        }
        self.send_clip_update();
    }

    /// A key while a card is up: it has them all. Answers whether one was.
    pub(crate) fn card_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let Some(open) = self.nav.note_card.as_ref() else { return false };
        let (card, ctx) = (open.card, open.ctx);
        let rows = self.nav.card_settings.rows(card, &ctx).len();
        let at = open.row;
        let turn = |app: &mut Self, dir: i32, big: bool| {
            app.nav.card_settings.adjust(card, at, dir, big);
            app.preview_card();
        };
        match key.code {
            KeyCode::Esc => self.cancel_card(),
            KeyCode::Enter => self.keep_card(),
            KeyCode::Char(' ') => self.toggle_play_pause(),
            KeyCode::Char('c') if card == Card::Groove => self.print_groove_card(),
            KeyCode::Char('j') | KeyCode::Down => {
                if let Some(open) = self.nav.note_card.as_mut() {
                    open.row = (open.row + 1).min(rows - 1);
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Some(open) = self.nav.note_card.as_mut() {
                    open.row = open.row.saturating_sub(1);
                }
            }
            KeyCode::Char('h') | KeyCode::Left => turn(self, -1, key.modifiers.contains(KeyModifiers::SHIFT)),
            KeyCode::Char('l') | KeyCode::Right => turn(self, 1, key.modifiers.contains(KeyModifiers::SHIFT)),
            KeyCode::Char('H') => turn(self, -1, true),
            KeyCode::Char('L') => turn(self, 1, true),
            _ => {}
        }
        true
    }

    /// Esc: the clip as the card found it.
    fn cancel_card(&mut self) {
        let Some(open) = self.nav.note_card.take() else { return };
        if open.card != Card::SelectBy {
            if let Some(clip) = self.nav.active_clip_mut() {
                clip.notes = open.base;
                clip.groove = open.base_groove;
            }
            self.send_clip_update();
        }
        // Nothing changed, so nothing to keep.
        self.held_edit = None;
        self.flash(format!("{} put away \u{b7} nothing changed", open.card.title()));
    }

    /// Enter: what the card plays now kept, as one undo step.
    fn keep_card(&mut self) {
        let Some(open) = self.nav.note_card.take() else { return };
        let settings = self.nav.card_settings.clone();
        let mut notes = open.base.clone();
        let applied = open.card.apply(&settings, &mut notes, &open.target, open.seed, &open.ctx);
        if open.card == Card::SelectBy {
            self.held_edit = None;
            return self.select_notes(&applied.target);
        }
        if !open.whole {
            self.keep_target(&applied.target);
        }
        self.drop_held_edit();
        let n = applied.changed;
        self.flash(match open.card {
            Card::Quantize => quantize_words(&settings.quantize, n, open.whole),
            Card::Groove => match phosphor_app::state::groove::groove_words(&settings.groove, false) {
                Some(words) => format!("{words} \u{b7} plays swung, notes stay put"),
                None => "groove off \u{b7} the clip plays straight".to_string(),
            },
            Card::Strum => format!("strummed {n} chord{} \u{b7} {} ms", if n == 1 { "" } else { "s" }, settings.strum_ms),
            Card::Humanize => format!("humanized {}", notes_word(n)),
            Card::Velocity => format!("velocity on {}", notes_word(n)),
            Card::Invert => format!("inverted \u{b7} {} moved", notes_word(n)),
            Card::Overlaps => match n {
                0 => "no overlaps to cut".to_string(),
                n => format!("cut {} overlap{}", n, if n == 1 { "" } else { "s" }),
            },
            Card::SelectBy => String::new(),
        });
    }

    /// `c` on the groove card: the groove written into the notes, and off.
    fn print_groove_card(&mut self) {
        // What the card plays is the clip's groove now; the print takes it
        // from there, inside the card's one undo step.
        let Some(_open) = self.nav.note_card.take() else { return };
        let map = std::sync::Arc::clone(&self.nav.tempo);
        let moved = self.nav.active_clip_mut().map_or(0, |clip| clip.print_groove(&map));
        self.send_clip_update();
        self.drop_held_edit();
        self.flash(if moved == 0 {
            "no groove to write \u{b7} the clip plays straight".to_string()
        } else {
            format!("groove written into {} \u{b7} groove off", notes_word(moved))
        });
    }

    /// "Select by": the notes it kept become what the highlight holds —
    /// or the edit-mode selection.
    fn select_notes(&mut self, kept: &[usize]) {
        let Some(clip) = self.nav.active_clip() else { return };
        if kept.is_empty() {
            return self.flash("no notes match \u{b7} the selection is as it was");
        }
        let pr = &self.nav.clip_view.piano_roll;
        if pr.edit_mode {
            self.nav.clip_view.piano_roll.edit_selected = kept.to_vec();
            self.nav.clip_view.piano_roll.edit_sub = crate::state::EditSubMode::Moving;
        } else {
            // A highlight round them all, carrying just them.
            let cols = pr.column_count.max(1);
            let len = clip.content_ticks().max(1);
            let picked = || kept.iter().filter_map(|&i| clip.notes.get(i));
            let middle = |n: &NoteSnapshot| ((n.start_tick + n.duration_ticks / 2) * cols as i64 / len).clamp(0, cols as i64 - 1) as usize;
            let (c0, c1) = (picked().map(middle).min().unwrap_or(0), picked().map(middle).max().unwrap_or(0));
            let (p0, p1) = (picked().map(|n| n.note).min().unwrap_or(0), picked().map(|n| n.note).max().unwrap_or(127));
            let pr = &mut self.nav.clip_view.piano_roll;
            pr.highlight_start = Some(c0);
            pr.highlight_end = Some(c1);
            pr.row_highlight_low = Some(p0);
            pr.row_highlight_high = Some(p1);
            self.carry_chosen(kept);
        }
        self.flash(format!("{} selected", notes_word(kept.len())));
    }
}

/// What a quantize says it did.
fn quantize_words(q: &Quantize, moved: usize, whole: bool) -> String {
    let swing = if q.swing > phosphor_core::groove::MIN_SWING && !q.triplet() { format!(" swing {}", q.swing) } else { String::new() };
    let how = format!("{} {}%{swing}", q.grid_word(), q.strength);
    match (moved, whole) {
        (0, _) => format!("nothing moved \u{b7} already on {how}"),
        (n, true) => format!("whole clip quantized \u{b7} {} \u{b7} {how}", notes_word(n)),
        (n, false) => format!("quantized {} \u{b7} {how} \u{b7} u undoes", notes_word(n)),
    }
}
