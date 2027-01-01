//! App methods: the Dream Synth on stage — patches stepped from the
//! controller, a footswitch or the keys, without looking at the panel.
//!
//! A program change from the controller picks patch N+1 of the bank the
//! panel stands on; a bank select (CC 0) before it picks the bank first,
//! as the MIDI standard has it. Two learnable buttons step the set list
//! (`next Dream patch`, `previous Dream patch`). Held notes ring on across
//! every switch (see `phosphor_core::dream`).

use phosphor_app::dream::library::Place;

use super::App;

impl App {
    /// Track `idx`'s panel stands on its own bank, as when the panel is
    /// opened on it.
    pub(crate) fn dream_focus(&mut self, idx: usize) {
        if let Some(dream) = self.dream_of(idx).cloned() {
            self.nav.dream.follow(idx, &dream);
        }
    }

    /// A learned button: the selected Dream track's next or previous patch.
    pub(crate) fn step_dream_live(&mut self, up: bool) {
        let Some(idx) = self.dream_here() else {
            return self.flash("select a Dream Synth track to step its patches");
        };
        self.dream_focus(idx);
        self.step_dream_patch(idx, up);
    }

    /// A learned button: the selected Dream track's layer `layer` holds, or
    /// lets go — as Enter on its `hld` cell, one undo step.
    pub(crate) fn hold_dream_live(&mut self, layer: usize) {
        let Some(idx) = self.dream_here() else {
            return self.flash("select a Dream Synth track to hold its layers");
        };
        self.toggle_dream_hold(idx, layer);
    }

    /// A program change from the controller. Answers whether a Dream track
    /// took it — the selected one, which is the one the keyboard plays.
    pub(crate) fn dream_program_change(&mut self, program: u8) -> bool {
        let Some(idx) = self.dream_here() else { return false };
        self.dream_focus(idx);
        self.nav.dream.library.reload();
        let banks = self.nav.dream.library.banks().len();
        let picked = self.nav.dream.bank_select.take().map(usize::from).filter(|&b| b < banks);
        let bank = picked.unwrap_or(self.nav.dream.bank);
        let Some(found) = self.nav.dream.library.banks().get(bank) else {
            self.flash("no banks yet \u{b7} a on the bank row makes one");
            return true;
        };
        let count = found.patches.len();
        if usize::from(program) >= count {
            let name = phosphor_app::state::elide_right(&found.name, 20);
            self.flash(format!("no patch {} \u{b7} {name} has {count}", u32::from(program) + 1));
            return true;
        }
        self.load_dream_patch(idx, Place { bank, patch: usize::from(program) });
        true
    }

    /// A controller's bank select, kept for the program change after it.
    /// Answers whether a Dream track is there to take it.
    pub(crate) fn dream_bank_select(&mut self, value: u8) -> bool {
        if self.dream_here().is_none() {
            return false;
        }
        self.nav.dream.bank_select = Some(value);
        true
    }
}
