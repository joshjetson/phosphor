//! Keys → Tune's played notes: the `from` row (Enter opens the list, as a
//! sidechain's source does; `h`/`l` step it), the `rest` row, and `r`,
//! which learns the strip from notes played on the keyboard.
//!
//! The track played to is the slot's key, so choosing one writes the key
//! and the `from` control together, as one undo step.

use super::*;

use phosphor_app::fx::tune::learn::Learn;
use phosphor_app::fx::tune::played;
use phosphor_app::sidechain::KeyAt;
use phosphor_dsp::fx::tune::{no_note_of, NoNote, Played, PARAM_FROM, PARAM_NO_NOTE};

use crate::ui::fx::{TUNE_LIST_ORDER, TUNE_ROWS};

impl App {
    /// `j`/`k` on Tune's knobs, in the order its panel lists them.
    pub(crate) fn walk_tune_rows(&mut self, delta: i32) {
        let view = &mut self.nav.clip_view.fx;
        view.band = TUNE_LIST_ORDER.step(view.band, delta, TUNE_ROWS);
    }

    /// Whether the slot at `at` holds Tune: its key is where its notes
    /// come from, not a sidechain.
    pub(crate) fn is_tune_at(&self, at: KeyAt) -> bool {
        self.nav.tracks.get(at.track).and_then(|t| t.fx_chain.get(at.slot)).is_some_and(|fx| fx.fx_type == FxType::Tune)
    }

    /// Whether `code` only moves about Tune's panel — `n` onto the strip
    /// and back, `h`/`l`/`H`/`L` along its notes — so a frozen track's
    /// Tune lets it through without asking to unfreeze.
    pub(crate) fn tune_key_moves(&self, code: KeyCode) -> bool {
        if self.open_fx_type() != Some(FxType::Tune) || self.nav.tune_learn.is_some() {
            return false;
        }
        let on_strip = crate::ui::fx::tune_on_strip(self.nav.clip_view.fx.band);
        match code {
            KeyCode::Char('n') => true,
            KeyCode::Char('h' | 'l' | 'H' | 'L') | KeyCode::Left | KeyCode::Right => on_strip,
            _ => false,
        }
    }

    /// `h`/`l` on `from`: the list's next line or the one before.
    pub(super) fn step_tune_from(&mut self, delta: i32) {
        let Some(at) = KeyAt::panel(&self.nav) else { return };
        let Some(params) = self.fx_params() else { return };
        let choices = played::choices(&self.nav, at);
        let line = played::position(&self.nav, at, params, &choices) as i32;
        let next = (line + delta.signum()).clamp(0, choices.len() as i32 - 1) as usize;
        if next as i32 != line {
            self.set_tune_from(at, choices[next].source.map(|(id, _)| id));
        }
    }

    /// Where the notes of the Tune at `at` come from: none, the keyboard
    /// (this track's mixer id), or another track — the control and the
    /// key as one undo step, and what it does now in words.
    pub(crate) fn set_tune_from(&mut self, at: KeyAt, source: Option<usize>) {
        let (chosen, key) = played::chosen(&self.nav, at, source);
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: at.track });
        self.write_key_source(at, key, None);
        let value = Played::ALL.iter().position(|&p| p == chosen).unwrap_or(0) as f32;
        self.write_fx_param(at.track, at.slot, PARAM_FROM, value);
        self.nav.commit_undo(before, "tune notes from");
        let Some(params) = self.nav.tracks.get(at.track).and_then(|t| t.fx_chain.get(at.slot)).map(|fx| fx.params.clone()) else { return };
        let name = played::from_words(&self.nav, at, &params);
        let rest = if no_note_of(&params) == NoNote::Pass { "between notes the voice passes" } else { "between notes, the song's" };
        self.flash(match chosen {
            Played::Off => "from off \u{00b7} Tune follows the song".to_string(),
            Played::Keyboard => format!("from {name} \u{00b7} play while this track is selected \u{00b7} {rest}"),
            Played::Track => format!("from {} \u{00b7} snaps to the notes it holds", phosphor_app::state::elide_right(&name, 20)),
        });
    }

    /// `h`/`l` on `rest`: what the voice does with nothing held.
    pub(super) fn turn_tune_rest(&mut self, delta: i32) {
        let Some(params) = self.fx_params() else { return };
        let was = no_note_of(params);
        let now = if delta > 0 { NoNote::Key } else { NoNote::Pass };
        if was == now {
            return;
        }
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, PARAM_NO_NOTE, if now == NoNote::Key { 1.0 } else { 0.0 });
        self.flash(match now {
            NoNote::Pass => "rest pass \u{00b7} with no note held the voice goes through as sung",
            NoNote::Key => "rest key \u{00b7} with no note held it lands on the song's notes",
        });
    }

    /// `r`: listen for the notes of a scale on the keyboard.
    pub(super) fn start_tune_learn(&mut self) {
        let Some(at) = KeyAt::panel(&self.nav) else {
            return self.flash("learn the scale on a track's Tune");
        };
        self.nav.tune_learn = Some(Learn::new(at));
        self.flash("play the notes of your scale \u{00b7} enter keeps \u{00b7} esc cancels");
    }

    /// A key while a learn listens: Enter keeps what was played, Esc
    /// leaves the strip as it was. Answers whether it took the key.
    pub(super) fn tune_learn_key(&mut self, code: KeyCode) -> bool {
        let Some(learn) = self.nav.tune_learn else { return false };
        match code {
            KeyCode::Enter => {
                self.nav.tune_learn = None;
                let Some(params) = self.nav.tracks.get(learn.at.track).and_then(|t| t.fx_chain.get(learn.at.slot)).map(|fx| fx.params.clone())
                else {
                    return true;
                };
                let Some(written) = learn.written(&params) else {
                    self.flash("nothing played \u{00b7} the strip is as it was");
                    return true;
                };
                let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: learn.at.track });
                let writes = crate::app::inserts::changes(&params, &written);
                self.recall_fx_writes(writes, |app, control, value| app.write_fx_param(learn.at.track, learn.at.slot, control, value));
                self.nav.commit_undo(before, "learn scale");
                self.flash(format!("learned {} notes \u{00b7} u undoes", learn.count()));
                true
            }
            KeyCode::Esc => {
                self.nav.tune_learn = None;
                self.flash("learn cancelled \u{00b7} the strip is as it was");
                true
            }
            _ => false,
        }
    }

    /// **A learn never outlives its panel**: closed, another slot or track
    /// opened, the Tune gone — it stops listening, writing nothing, so the
    /// keys are never eaten by a learn nobody can see. Every frame, as key
    /// listen is.
    pub(crate) fn enforce_tune_learn(&mut self) {
        let Some(learn) = self.nav.tune_learn else { return };
        if KeyAt::panel(&self.nav) != Some(learn.at) || !self.is_tune_at(learn.at) {
            self.nav.tune_learn = None;
        }
    }

    /// A key played while a learn listens: its note lights on the strip.
    /// Answers whether a learn took it.
    pub(crate) fn tune_learn_hears(&mut self, note: u8) -> bool {
        let Some(learn) = self.nav.tune_learn.as_mut() else { return false };
        learn.hear(note);
        let names: Vec<&str> = (0..12u8).filter(|c| learn.notes & 1 << c != 0).map(phosphor_midi::note::pitch_class_name).collect();
        let words = format!("learning \u{00b7} {} \u{00b7} enter keeps", names.join(" "));
        self.flash(words);
        true
    }
}
