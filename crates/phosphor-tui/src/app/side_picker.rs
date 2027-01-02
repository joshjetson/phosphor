//! App methods: the source picker — the compressor's sidechain key, or the
//! track a wingman lights — opened by Enter or a click on the panel's
//! `source` row, or a right-click there, and the source it chooses.
//!
//! While it is up it has every key, as the right-click menu does: j/k (or
//! the arrows, or the wheel) walk it, Enter or a click chooses, Esc or a
//! click off it puts it away with nothing changed. The list is
//! [`phosphor_app::sidechain::choices`], the one `h`/`l` steps through.

use super::fx_keys::comp::no_key;
use super::*;
use crate::ui::fx::{COMP_ROW_KEY, VOC_ROW_KEY};
use crate::ui::hit::{Control, Target};
use phosphor_app::sidechain::KeyAt;
use phosphor_app::state::side_picker::SidePicker;

impl App {
    /// Open the source picker for the strip under the cursor, on the key
    /// it runs now.
    pub(crate) fn open_side_picker(&mut self) {
        // The wingman's panel open: the tracks it can light.
        if let Some(slot) = self.open_wingman_slot() {
            let here = self.nav.track_cursor;
            let picker = SidePicker::for_wingman(&self.nav, here, slot);
            if picker.choices.is_empty() {
                return self.flash("no other instrument track to follow");
            }
            self.nav.side_picker = Some(picker);
            return;
        }
        if let Some(why) = no_key(&self.nav) {
            return self.flash(why);
        }
        if !self.strip_takes_key() {
            return;
        }
        let Some(at) = KeyAt::panel(&self.nav) else { return };
        // Tune's list: off, the keyboard, the tracks with notes.
        let (choices, line) = if self.is_tune_at(at) {
            let choices = phosphor_app::fx::tune::played::choices(&self.nav, at);
            let line = self.fx_params().map_or(0, |p| phosphor_app::fx::tune::played::position(&self.nav, at, p, &choices));
            (choices, line)
        } else {
            let choices = phosphor_app::sidechain::choices(&self.nav, at);
            let line = phosphor_app::sidechain::position(&self.nav, at, &choices);
            (choices, line)
        };
        self.nav.side_picker = Some(SidePicker::new(at, choices, line));
    }

    /// One key while the picker is up; answers whether it took it. It
    /// takes every key, so nothing behind it moves while it is open.
    pub(crate) fn side_picker_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let Some(picker) = self.nav.side_picker.as_mut() else { return false };
        match key.code {
            KeyCode::Esc => self.nav.side_picker = None,
            KeyCode::Char('j') | KeyCode::Down => picker.step(true),
            KeyCode::Char('k') | KeyCode::Up => picker.step(false),
            KeyCode::Enter => self.choose_side_line(None),
            _ => {}
        }
        true
    }

    /// Line `line` of the picker chosen — or the cursor's line, for
    /// `None`: the key set, the picker put away. A frozen track's pad says
    /// why it cannot key and leaves the picker up.
    pub(crate) fn choose_side_line(&mut self, line: Option<usize>) {
        let Some(picker) = self.nav.side_picker.as_mut() else { return };
        if let Some(line) = line {
            picker.cursor = line.min(picker.choices.len().saturating_sub(1));
        }
        let Some(choice) = picker.current().cloned() else { return };
        if let Some(why) = choice.refused {
            return self.flash(why);
        }
        let (track, wingman, at) = (picker.track, picker.wingman, picker.key_at());
        self.nav.side_picker = None;
        let (source, pad) = choice.source.map_or((None, None), |(id, pad)| (Some(id), pad));
        match wingman {
            Some(slot) => {
                if let Some(index) = self.nav.tracks.iter().position(|t| t.mixer_id.is_some() && t.mixer_id == source) {
                    self.set_wingman_source(track, slot, index);
                }
            }
            None if self.is_tune_at(at) => self.set_tune_from(at, source),
            None => self.set_key(at, source, pad),
        }
    }

    /// The pointer resting on line `line`: the cursor there.
    pub(crate) fn point_side_line(&mut self, line: usize) {
        if let Some(picker) = self.nav.side_picker.as_mut() {
            picker.cursor = line.min(picker.choices.len().saturating_sub(1));
        }
    }

    /// **A pad key whose pad goes says so, once.** Emptied, its kit
    /// changed, its instrument swapped: the pad's key is then silent, so
    /// the compressor rests — the sidechain is off — until another source
    /// is picked or the pad comes back (an undo brings it back keyed, since
    /// the key is kept). Watched every frame rather than at each of the
    /// many ways a pad can go; only strips with a pad key look, each pad
    /// looked up on its own, and nothing is built unless one has just gone.
    pub(crate) fn watch_pad_keys(&mut self) {
        let nav = &self.nav;
        // A gone pad is remembered by its strip's identity and its slot.
        let gone_at = |(id, slot): (usize, usize)| {
            let track = nav.tracks.iter().position(|t| t.mixer_id == Some(id))?;
            phosphor_app::sidechain::gone_pad(nav, KeyAt { track, slot })
        };
        // Those that came back, or whose strip went, are forgotten.
        self.pads_gone.retain(|&here| gone_at(here).is_some());
        let mut news = None;
        for (index, track) in self.nav.tracks.iter().enumerate() {
            let Some(id) = track.mixer_id else { continue };
            for (slot, _) in phosphor_app::sidechain::keys_of(track).filter(|(_, key)| key.pad.is_some()) {
                if self.pads_gone.contains(&(id, slot)) {
                    continue;
                }
                if let Some(source) = phosphor_app::sidechain::gone_pad(&self.nav, KeyAt { track: index, slot }) {
                    news = Some(phosphor_app::sidechain::gone_message(source));
                    self.pads_gone.push((id, slot));
                }
            }
        }
        if let Some(message) = news {
            self.flash(message);
        }
    }

    /// Whether `target` is the open compressor's `source` row: where a
    /// click or a right-click opens the picker.
    pub(crate) fn is_side_source(&self, target: Target) -> bool {
        if self.open_wingman_slot().is_some() {
            return target == Target::Control(Control::Fx(0));
        }
        // The key row of whichever effect takes one: the compressor's
        // source, the vocoder's voice or carrier.
        let row = match self.open_fx_type() {
            Some(crate::state::FxType::Compressor) => COMP_ROW_KEY,
            // Only while its key is heard: a built-in carrier needs none.
            Some(crate::state::FxType::Vocoder)
                if self.fx_params().is_some_and(|p| crate::ui::fx::voc_row_live(&self.nav, p, VOC_ROW_KEY)) =>
            {
                VOC_ROW_KEY
            }
            Some(crate::state::FxType::Filter) => crate::ui::fx::FILTER_ROW_KEY,
            Some(crate::state::FxType::Gate) => crate::ui::fx::GATE_ROW_KEY,
            // Where Tune's played notes come from.
            Some(crate::state::FxType::Tune) => phosphor_dsp::fx::tune::PARAM_FROM,
            _ => return false,
        };
        target == Target::Control(Control::Fx(row)) && !self.nav.chain_borrowed()
    }

    /// A press on the source row let go where it was pressed: the picker,
    /// as Enter opens it. A drag turned the row instead, as `h`/`l` do.
    pub(crate) fn click_side_source(&mut self, target: Target, travelled: bool) {
        if !travelled && self.is_side_source(target) && !self.nav.question_is_up() {
            self.open_side_picker();
        }
    }
}
