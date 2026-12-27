//! App methods: the playground — open it, close it, and everything its
//! keys and its clicks do. Each action is one function that a key and a
//! click both call (see `playground_keys` and `mouse`), so the two can
//! never do different things.
//!
//! The rules live in `phosphor_app::playground`; this file is its hands:
//! the undo steps around its edits, the commands sent to the engine, and
//! the words on the status bar. Making and changing circles is undone;
//! launching, stopping, cueing and the crossfader are performance, and
//! never are — no DAW undoes a launch.

use super::*;
use crate::state::undo::UndoScope;
use phosphor_app::playground::add::{add_rows, AddRow};
use phosphor_app::playground::decks::Deck;
use phosphor_app::playground::{PlaygroundState, Song};
use phosphor_app::state::PickerPurpose;
use phosphor_core::cue::CueRoute;

/// What the bar says when something wants the cue and it goes nowhere.
const CUE_OFF: &str = "the cue is off \u{b7} spc g sets where it goes";

impl App {
    /// Space X: the playground up, or — up already — down again.
    pub(crate) fn toggle_playground(&mut self) {
        if self.nav.playground_screen.open {
            self.close_playground();
        } else {
            // One room at a time: the practice room goes as its Esc does,
            // and the mixer as its own does.
            if self.nav.practice.open {
                self.close_practice();
            }
            if self.nav.mixer.open {
                self.close_mixer();
            }
            self.nav.playground_screen.show();
            let words = if self.nav.playground.slots.is_empty() {
                "playground \u{b7} a adds a loop or a song clip"
            } else {
                "playground \u{b7} enter launches \u{b7} m mixes A to B"
            };
            self.flash(words);
        }
    }

    /// Back to the song's screen. The decks play on, as a session's clips
    /// do under the arrangement; the bar says so, and how to get back.
    pub(crate) fn close_playground(&mut self) {
        // An edit held open is kept, as Enter keeps it.
        self.settle_held(true);
        self.nav.leave_playground();
        if self.nav.playground.decks_playing() {
            self.flash("the decks play on \u{b7} spc x comes back");
        }
    }

    /// `edit` on the playground as one undo step called `label`, its
    /// commands sent: making and changing circles.
    pub(super) fn edit_playground<R>(
        &mut self,
        label: &'static str,
        edit: impl FnOnce(&mut PlaygroundState, Song, &mut engine_build::Commands) -> R,
    ) -> R {
        let before = self.nav.undo_checkpoint(UndoScope::Playground);
        let answer = self.play_playground(edit);
        self.nav.commit_undo(before, label);
        answer
    }

    /// `act` on the playground, its commands sent: performance, never an
    /// undo step.
    pub(super) fn play_playground<R>(&mut self, act: impl FnOnce(&mut PlaygroundState, Song, &mut engine_build::Commands) -> R) -> R {
        let mut out = engine_build::Commands::new();
        let song = Song { tracks: &self.nav.tracks, tempo: &self.nav.tempo };
        let answer = act(&mut self.nav.playground, song, &mut out);
        self.send_built(|commands| commands.extend(out));
        answer
    }

    /// The circle under the cursor, when the cursor is on one rather than
    /// on the add circle.
    pub(crate) fn playground_cursor(&self) -> Option<usize> {
        self.nav.playground_screen.active(self.nav.playground.slots.len())
    }

    /// Whether the cue goes nowhere — said, as everything that would play
    /// in the headphones refuses: never into the room instead.
    pub(super) fn cue_refused(&mut self) -> bool {
        let off = self.nav.audio_setup.cue.route() == CueRoute::Off;
        if off {
            self.flash(CUE_OFF);
        }
        off
    }

    pub(super) fn circle_name(&self, index: usize) -> String {
        self.nav.playground.slots.get(index).map_or_else(String::new, |s| s.name.clone())
    }

    /// Put the cursor on circle `index`, the circles' keys on it.
    pub(crate) fn point_at_circle(&mut self, index: usize) {
        let screen = &mut self.nav.playground_screen;
        screen.cursor = index;
        screen.focus = phosphor_app::playground::screen::Focus::Grid;
        screen.keep_in_view(&self.nav.playground);
        // The fx panel, with the keys, follows the circle picked.
        self.nav.follow_loop_fx();
    }

    /// Enter, or a click: launch circle `index`.
    pub(crate) fn launch_circle(&mut self, index: usize) {
        let name = self.circle_name(index);
        match self.play_playground(|pg, song, out| pg.launch_circle(index, song, out)) {
            Ok(deck) => self.flash(format!("{name} \u{b7} deck {}", deck.letter())),
            Err(why) => self.flash(why),
        }
    }

    /// `e`, or a click on its cue mark: circle `index` in the headphones,
    /// or out of them. Never on the main output — with the cue going
    /// nowhere, nothing plays and the bar says how to set it.
    pub(crate) fn cue_circle(&mut self, index: usize) {
        if self.cue_refused() {
            return;
        }
        let name = self.circle_name(index);
        match self.play_playground(|pg, song, out| pg.cue_slot(index, song, out)) {
            Ok(true) => self.flash(format!("{name} in the cue")),
            Ok(false) => self.flash(format!("{name} out of the cue")),
            Err(why) => self.flash(why),
        }
    }

    /// `x`: whatever plays circle `index` stops at its quantum.
    pub(crate) fn stop_circle(&mut self, index: usize) {
        let name = self.circle_name(index);
        if !self.play_playground(|pg, _, out| pg.stop_circle(index, out)) {
            self.flash(format!("{name} is not playing"));
        }
    }

    /// A deck's stop.
    pub(crate) fn stop_deck(&mut self, deck: Deck) {
        self.play_playground(|pg, _, out| pg.stop_deck(deck, out));
    }

    /// `X`: both decks, and the cue's preview, stop.
    pub(crate) fn stop_decks(&mut self) {
        self.play_playground(|pg, _, out| pg.stop_decks(out));
        self.flash("everything in the playground stops");
    }

    /// `1` and `2`, or a deck's `cue`: the deck in the headphones too.
    /// Refused, as `e` is, while the cue goes nowhere.
    pub(crate) fn cue_deck(&mut self, deck: Deck) {
        if self.cue_refused() {
            return;
        }
        let on = self.play_playground(|pg, _, out| pg.toggle_deck_cue(deck, out));
        self.flash(format!("deck {} {} the cue", deck.letter(), if on { "in" } else { "out of" }));
    }

    /// The crossfader put at `x` from deck A's end: a click, a drag.
    pub(crate) fn put_crossfader(&mut self, x: f32) {
        self.play_playground(|pg, _, out| pg.move_crossfader(x, out));
    }

    /// h and l on the strip: the crossfader an eighth along.
    pub(crate) fn nudge_crossfader(&mut self, eighths: i32) {
        let x = self.nav.playground.shown_crossfader() + eighths as f32 / 8.0;
        self.put_crossfader(x);
    }

    /// `m`, Enter on the strip, or the mix's button: the automatic mix
    /// from A to B, or stopped where it is. A chain's mix still waiting
    /// for its moment is called off the same way: its next still comes in
    /// then, under a fader left on A, for a mix by hand.
    pub(crate) fn toggle_mix(&mut self) {
        let bars = self.nav.playground.mix_bars;
        let asked = self.play_playground(|pg, song, out| {
            let waiting = pg.next_in(song).is_some();
            pg.toggle_mix(song, out).map(|on| (on, waiting))
        });
        match asked {
            Ok((true, _)) => self.flash(format!("mixing A to B over {bars} bars")),
            Ok((false, true)) => self.flash("the chain's mix is off \u{b7} B still comes in \u{b7} m mixes"),
            Ok((false, false)) => self.flash("mix stopped \u{b7} the fader stays"),
            Err(why) => self.flash(why),
        }
    }

    /// `q` and `Q`, or a click on the quantum: what a launch waits for.
    pub(crate) fn step_launch_quantum(&mut self, forward: bool) {
        let quantum = self.edit_playground("launch quantum", |pg, _, out| pg.step_quantum(forward, out));
        let words = match quantum {
            phosphor_core::mixer::playground::Quantum::None => "launches start at once".to_string(),
            q => format!("launches wait for the next {}", q.label()),
        };
        self.flash(words);
    }

    /// `[` and `]`, or a click on the mix's length.
    pub(crate) fn step_mix_length(&mut self, longer: bool) {
        let bars = self.edit_playground("mix length", |pg, _, _| pg.step_mix_bars(longer));
        self.flash(format!("a mix takes {bars} bars"));
    }

    /// `a`, or the add circle: the list of what a circle can hold.
    pub(crate) fn open_add_list(&mut self) {
        let bar = self.nav.tempo.signature_at(0).bar_ticks();
        let rows = add_rows(&self.nav.tracks, bar);
        self.nav.playground_screen.adding = Some((rows, 0));
    }

    /// Enter on the add list's row `n`: a file to pick, or the clip.
    pub(crate) fn choose_add_row(&mut self, n: usize) {
        let Some((rows, _)) = self.nav.playground_screen.adding.take() else { return };
        match rows.get(n) {
            Some(AddRow::File) => self.open_sample_picker_for(PickerPurpose::Loop),
            Some(AddRow::Clip { track, clip_start, name, .. }) => {
                let (track, clip_start, name) = (*track, *clip_start, name.clone());
                let spot = self.new_circle_spot();
                let index = self.edit_playground("add circle", |pg, _, _| {
                    let index = pg.add_track_slot(track, clip_start, name.clone());
                    pg.place_new(index, spot);
                    index
                });
                self.point_at_circle(index);
                self.flash(format!("{name} added \u{b7} enter launches it"));
            }
            None => {}
        }
    }

    /// A file picked, or typed, for a new circle: read off the screen's
    /// thread, the circle there at once.
    pub(crate) fn add_loop_file(&mut self, typed: &str) {
        let path = std::path::PathBuf::from(typed.trim());
        if !path.is_file() {
            return self.flash(format!("no file at {}", path.display()));
        }
        let spot = self.new_circle_spot();
        let index = self.edit_playground("add circle", |pg, song, _| {
            let index = pg.load_file(path, song);
            pg.place_new(index, spot);
            index
        });
        self.point_at_circle(index);
        let name = self.circle_name(index);
        self.flash(format!("{name} added \u{b7} reading it\u{2026}"));
    }

    /// `/` in the loop picker: a path typed instead.
    pub(crate) fn open_loop_typed_prompt(&mut self) {
        self.nav.input_modal.open_named(InputModalKind::LoopPath, "");
    }

    /// `d`: ask before circle `index` goes.
    pub(crate) fn ask_delete_circle(&mut self, index: usize) {
        let name = self.circle_name(index);
        self.ask_about(index);
        self.nav.confirm_modal.show(ConfirmKind::DeleteCircle, &format!("Delete circle '{name}'?  y/n"));
    }

    /// Note which circle a question is about, as it is asked.
    pub(super) fn ask_about(&mut self, index: usize) {
        self.nav.playground_screen.asked = self.nav.playground.slots.get(index).map(|s| s.id);
    }

    /// The circle the last question was about, where it is now — `None`
    /// once it has gone.
    pub(super) fn asked_circle(&mut self) -> Option<usize> {
        let id = self.nav.playground_screen.asked.take()?;
        self.nav.playground.index_of(id)
    }

    /// Yes to the question: the circle asked about goes, and whatever plays
    /// it stops at once.
    pub(crate) fn delete_circle(&mut self) {
        let Some(index) = self.asked_circle() else { return };
        let gone = self.edit_playground("delete circle", |pg, _, out| pg.remove(index, out));
        if let Some(slot) = gone {
            self.flash(format!("{} deleted \u{b7} u brings it back", slot.name));
        }
        self.nav.playground_screen.keep_in_view(&self.nav.playground);
    }

    /// `n`: a new name for circle `index`, typed.
    pub(crate) fn ask_circle_name(&mut self, index: usize) {
        let name = self.circle_name(index);
        self.ask_about(index);
        self.nav.input_modal.open_named(InputModalKind::CircleName, &name);
    }

    pub(crate) fn name_circle(&mut self, typed: &str) {
        let Some(index) = self.asked_circle() else { return };
        if self.edit_playground("name circle", |pg, _, _| pg.rename(index, typed)).is_none() {
            self.flash("a circle needs a name \u{b7} it keeps its old one");
        }
    }

    /// `y`: circle `index` onto the clipboard.
    pub(crate) fn copy_circle(&mut self, index: usize) {
        match self.nav.playground.copy(index) {
            Ok(slot) => {
                self.flash(format!("{} copied \u{b7} p pastes it", slot.name));
                self.nav.playground_screen.clipboard = Some(slot);
                self.copied(Cut::Key('d'));
            }
            Err(why) => self.flash(why),
        }
    }

    /// `p`: the copied circle, after the cursor's.
    pub(crate) fn paste_circle(&mut self) {
        let Some(slot) = self.nav.playground_screen.clipboard.clone() else {
            return self.flash("nothing copied \u{b7} y copies a circle");
        };
        let at = (self.nav.playground_screen.cursor + 1).min(self.nav.playground.slots.len());
        let spot = self.new_circle_spot();
        let index = self.edit_playground("paste circle", |pg, _, _| {
            let index = pg.paste(&slot, at);
            pg.place_new(index, spot);
            index
        });
        self.point_at_circle(index);
    }

    /// `o`: circle `index` plays once, or loops.
    pub(crate) fn toggle_circle_once(&mut self, index: usize) {
        let name = self.circle_name(index);
        match self.edit_playground("play once", |pg, _, _| pg.toggle_once(index)) {
            Some(true) => self.flash(format!("{name} plays once \u{b7} o loops it")),
            Some(false) => self.flash(format!("{name} loops \u{b7} o plays it once")),
            None => {}
        }
    }

    /// `}` and `{`: circle `index`'s tempo doubled or halved — a guess
    /// that came out at twice or half, put right.
    pub(crate) fn scale_circle_bpm(&mut self, index: usize, factor: f64) {
        let name = self.circle_name(index);
        let quarters = Song { tracks: &self.nav.tracks, tempo: &self.nav.tempo }.quarters_per_bar();
        match self.edit_playground("circle tempo", |pg, _, _| pg.scale_bpm(index, factor, quarters)) {
            Ok(bpm) => self.flash(format!("{name} \u{b7} {bpm} bpm")),
            Err(why) => self.flash(why),
        }
    }

    /// Once a frame: the automatic mix carried on, deck B made A when A
    /// runs out.
    pub(crate) fn tick_playground(&mut self) {
        // The fx panel stays on the active circle, and lets go with the
        // screen.
        self.nav.follow_loop_fx();
        if let Some(words) = self.play_playground(|pg, song, out| pg.tick(song, out)) {
            self.flash(words);
        }
        // A set the writer had to stop: the engine stops sending it too.
        let mut out = engine_build::Commands::new();
        if self.set_recorder.stopped(&mut out) {
            self.send_built(|commands| commands.extend(out));
        }
        for words in self.set_recorder.said() {
            self.flash(words);
        }
        self.nav.playground_screen.recording = self.set_recorder.recording().map(|_| self.set_recorder.seconds());
    }

    /// A playground slice of the undo stack put back.
    pub(crate) fn apply_playground_slice(&mut self, circles: &phosphor_app::playground::edit::Circles) {
        let place = |app: &Self, i: usize| {
            let screen = &app.nav.playground_screen;
            app.nav.playground.place(i, screen.view.grid, screen.anchor)
        };
        let pinned = self.nav.playground.pinned();
        let was: Vec<(u16, _)> = (0..self.nav.playground.slots.len()).map(|i| (self.nav.playground.slots[i].id, place(self, i))).collect();
        self.play_playground(|pg, song, out| pg.put_circles(circles, song, out));
        // A move undone or redone shows the circle that moved, the cursor
        // on it — as the lanes show a clip whose move is undone. In the
        // grid nothing has been moved: a circle put back moves the rest.
        let pinned = pinned || self.nav.playground.pinned();
        let moved = (0..self.nav.playground.slots.len()).filter(|_| pinned).find(|&i| {
            was.iter().any(|&(id, at)| id == self.nav.playground.slots[i].id && at != place(self, i))
        });
        match moved {
            Some(index) => self.point_at_circle(index),
            None => self.nav.playground_screen.keep_in_view(&self.nav.playground),
        }
        // The fx panel on the circle the step left active, its rack held to
        // the chain put back.
        self.nav.follow_loop_fx();
        self.nav.hold_loop_fx();
    }
}
