//! Keys → Tune's panel: how each knob moves, the `sound` row that recalls
//! a whole setting, the strip's notes, and the words a change leaves.
//!
//! The knobs answer to the house's list grammar. The strip is the last
//! row, and `n` jumps to it and back: on it `h`/`l` walk the notes, `H`/`L`
//! go to C and to B, Enter turns the note under the cursor on, free (sung
//! nearest it, nothing is corrected) or out, and Backspace gives it back
//! to what is followed. The cursor on the strip is the note's own control,
//! so typing a value, an LFO and automation land on that note.

use super::*;

use phosphor_core::chord_vocab::KEY_SCALES;
use phosphor_dsp::fx::tune::{
    natural_param, note_rule, range_latency, range_of, recall, uses, NoteRule, Range, PARAM_FLEX, PARAM_FROM, PARAM_HUMANIZE,
    PARAM_KEY, PARAM_MIX, PARAM_NOTE_C, PARAM_NO_NOTE, PARAM_RANGE, PARAM_REFERENCE, PARAM_SCALE, PARAM_SOUND, PARAM_SPEED,
    PARAM_VIBRATO, PARAM_WARBLE, SOUNDS,
};

use crate::ui::fx::{tune_on_strip, tune_why_not, TUNE_ROWS};

/// The speed's round times, in milliseconds, a press apart.
const SPEED_STEPS: [f32; 18] = [0.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 120.0, 150.0, 200.0, 250.0, 300.0, 400.0];

impl App {
    /// One key on Tune's panel.
    pub(super) fn handle_tune_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        // A learn listening has Enter and Esc; the rest work as ever.
        if self.nav.tune_learn.is_some() && self.tune_learn_key(key.code) {
            return;
        }
        let band = self.nav.clip_view.fx.band;
        let locked = self.nav.clip_view.fx.locked;
        match key.code {
            KeyCode::Char('n') if !locked => return self.tune_strip_toggle(),
            KeyCode::Char('r') if !locked => return self.start_tune_learn(),
            _ => {}
        }
        if !tune_on_strip(band) {
            return match key.code {
                // From the last knob, j steps onto the strip at its last note.
                KeyCode::Char('j') | KeyCode::Down if band == PARAM_MIX && !locked => self.tune_strip_toggle(),
                KeyCode::Char('j') | KeyCode::Down => self.walk_tune_rows(1),
                KeyCode::Char('k') | KeyCode::Up => self.walk_tune_rows(-1),
                // Where the notes come from is a list, as a sidechain is.
                KeyCode::Enter if band == PARAM_FROM && !locked => self.open_side_picker(),
                _ => self.handle_knob_panel_keys(key, TUNE_ROWS, Self::adjust_tune_control),
            };
        }
        let note = band - PARAM_NOTE_C;
        match key.code {
            KeyCode::Char('h') | KeyCode::Left => self.tune_strip_to(note.saturating_sub(1)),
            KeyCode::Char('l') | KeyCode::Right => self.tune_strip_to((note + 1).min(11)),
            KeyCode::Char('H') => self.tune_strip_to(0),
            KeyCode::Char('L') => self.tune_strip_to(11),
            KeyCode::Char('k') | KeyCode::Up => {
                self.nav.clip_view.fx.control = note;
                self.nav.clip_view.fx.band = PARAM_MIX;
            }
            KeyCode::Enter => self.tune_turn_note(note, None),
            KeyCode::Backspace | KeyCode::Delete => self.tune_turn_note(note, Some(NoteRule::Follow)),
            KeyCode::Esc | KeyCode::Char('q') => self.close_fx_panel(),
            KeyCode::Char('b') | KeyCode::Char('m') => {
                let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
                self.toggle_fx_bypass(slot);
            }
            _ => {}
        }
    }

    /// `n`: onto the strip at the note it was last on, or back to the knob
    /// the cursor came from.
    fn tune_strip_toggle(&mut self) {
        let view = &mut self.nav.clip_view.fx;
        if tune_on_strip(view.band) {
            view.control = view.band - PARAM_NOTE_C;
            view.band = PARAM_MIX;
        } else {
            view.band = PARAM_NOTE_C + view.control.min(11);
            self.flash("notes \u{00b7} h/l a note \u{00b7} enter on/free/out \u{00b7} \u{232b} follow");
        }
    }

    fn tune_strip_to(&mut self, note: usize) {
        self.nav.clip_view.fx.band = PARAM_NOTE_C + note;
    }

    /// Change a note of the strip: to `rule`, or, with none, on round the
    /// cycle — a note that lands goes free, a free one out, one out or one
    /// the key leaves out comes on.
    fn tune_turn_note(&mut self, note: usize, rule: Option<NoteRule>) {
        let Some(params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let lands = phosphor_app::fx::tune::lit_notes(&params, &self.nav.chord_map, self.nav.playhead_ticks).allowed & (1 << note) != 0;
        let next = rule.unwrap_or(match note_rule(&params, note) {
            NoteRule::Follow | NoteRule::On if lands => NoteRule::Bypass,
            NoteRule::Bypass => NoteRule::Remove,
            _ => NoteRule::On,
        });
        let value = NoteRule::ALL.iter().position(|&r| r == next).unwrap_or(0) as f32;
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, PARAM_NOTE_C + note, value);
        let name = phosphor_midi::note::pitch_class_name(note as u8);
        let words = match next {
            NoteRule::Follow => format!("{name} follows the song again"),
            NoteRule::On => format!("{name} on \u{00b7} a note to land on"),
            NoteRule::Bypass => format!("{name} free \u{00b7} sung near it, left alone"),
            NoteRule::Remove => format!("{name} out \u{00b7} the next note nearest instead"),
        };
        self.flash(words);
    }

    /// Turn the knob under the cursor.
    pub(super) fn adjust_tune_control(&mut self, delta: i32, coarse: bool) {
        let Some(control) = self.fx_param_here().filter(|&c| !tune_on_strip(c)) else { return };
        let Some(info) = natural_param(control) else { return };
        let Some(params) = self.fx_params() else { return };
        if !uses(params, control) {
            self.flash(tune_why_not(control));
            return;
        }
        match control {
            PARAM_FROM => return self.step_tune_from(delta),
            PARAM_NO_NOTE => return self.turn_tune_rest(delta),
            _ => {}
        }
        let current = params.get(control).copied().unwrap_or(info.default);
        let next = match control {
            PARAM_SOUND => step_list(current, delta, SOUNDS.len()),
            PARAM_KEY => step_list(current, delta, 13),
            PARAM_SCALE => step_list(current, delta, KEY_SCALES.len() + 1),
            PARAM_RANGE => step_list(current, delta, Range::ALL.len()),
            PARAM_WARBLE => f32::from(delta > 0),
            PARAM_SPEED => speed_step(current, if coarse { delta * 3 } else { delta }),
            PARAM_VIBRATO => current + (delta * if coarse { 25 } else { 5 }) as f32,
            PARAM_REFERENCE => current + (delta * if coarse { 5 } else { 1 }) as f32,
            PARAM_FLEX | PARAM_HUMANIZE | PARAM_MIX => current + (delta * if coarse { 10 } else { 1 }) as f32,
            _ => current + delta as f32,
        };
        let next = next.clamp(info.min, info.max);
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        if next == current {
            return;
        }
        self.set_fx_param_here(slot, control, next);
        match control {
            PARAM_SOUND => self.recall_tune_sound(slot, next as usize),
            PARAM_SPEED if next == 0.0 => self.flash("speed 0 \u{00b7} hard snap, the robot sound"),
            PARAM_RANGE => self.say_tune_range(),
            PARAM_KEY if next == 0.0 => self.flash("key follow \u{00b7} the chord track, then the song key"),
            _ => {}
        }
    }

    /// Write a sound's whole setting, on both sides, folded into the undo
    /// step the row's own turn began.
    fn recall_tune_sound(&mut self, slot: usize, index: usize) {
        let Some(mut params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let before = params.clone();
        let range_before = range_of(&before);
        recall(index, &mut params);
        self.recall_fx_params(slot, crate::app::inserts::changes(&before, &params));
        if range_of(&params) != range_before {
            self.say_tune_range();
        } else {
            self.flash(format!("sound: {}", SOUNDS[index].name));
        }
    }

    /// A change of range moves the track's delay, and the mix with it.
    fn say_tune_range(&mut self) {
        let Some(params) = self.fx_params() else { return };
        let range = range_of(params);
        let name = Range::LABELS[Range::ALL.iter().position(|&r| r == range).unwrap_or(0)];
        let ms = range_latency(range, f64::from(self.nav.sample_rate)) as f64 * 1000.0 / f64::from(self.nav.sample_rate);
        let why = if range == Range::Bass { " (low notes take longer)" } else { "" };
        self.flash(format!("range {name} \u{00b7} {ms:.1} ms delay{why}"));
    }
}

/// A speed moved `presses` steps along its table, from the nearest step.
fn speed_step(value: f32, presses: i32) -> f32 {
    table_step(&SPEED_STEPS, value, presses)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The speed walks round times both ways, to nought and to 400.
    #[test]
    fn the_speed_walks_round_times() {
        assert_eq!(speed_step(25.0, 1), 30.0);
        assert_eq!(speed_step(25.0, -1), 20.0);
        assert_eq!(speed_step(0.0, -1), 0.0);
        assert_eq!(speed_step(400.0, 1), 400.0);
        assert_eq!(speed_step(27.0, 1), 30.0, "between two, up lands on the next");
        assert_eq!(speed_step(27.0, -1), 25.0, "between two, down lands on the last");
    }
}
