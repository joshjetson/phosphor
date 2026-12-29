//! App methods: copying effects between strips. `y` on an effect copies it
//! and `p` puts it after the cursor on any strip — a track, a return, the
//! master, a group; `Y` copies the whole chain and `P` puts it in place of
//! another strip's, asking first when that one has effects of its own.
//! Each paste is one undo step. See `phosphor_app::state::rack_clipboard`.

use super::*;
use phosphor_app::lfo::ChainEdit;
use phosphor_core::fx::MAX_FX_SLOTS;

impl App {
    /// `y` on an audio effect: it, its settings and its switch.
    pub(crate) fn copy_fx(&mut self, slot: usize) {
        let Some(instance) = self.nav.fx_chain_here().get(slot).cloned() else { return };
        let label = instance.fx_type.label();
        self.nav.rack_copied.effect = Some(instance);
        self.flash(format!("{label} copied \u{00b7} p pastes it on any strip"));
        self.copied(Cut::Key('d'));
    }

    /// `Y` in a rack: the strip's whole chain of audio effects.
    pub(crate) fn copy_chain(&mut self) {
        let chain = self.nav.fx_chain_here().to_vec();
        if chain.is_empty() {
            return self.flash("no effects to copy \u{00b7} a adds one");
        }
        let n = chain.len();
        self.nav.rack_copied.chain = Some(chain);
        self.flash(format!("{n} effect{} copied \u{00b7} P puts them on a strip", if n == 1 { "" } else { "s" }));
        self.copied(Cut::Never("a chain"));
    }

    /// `p` in a rack: the copied effect after the one under the cursor —
    /// or at the end, on a rack with none.
    pub(crate) fn paste_fx(&mut self, after: Option<usize>) {
        let Some(mut copied) = self.nav.rack_copied.effect.clone() else {
            return self.flash("nothing copied \u{00b7} y on an effect copies it");
        };
        let index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(index) else { return };
        if let Some(why) = phosphor_app::fx::vocoder::refused_on(track, copied.fx_type) {
            return self.flash(why);
        }
        if track.fx_chain.len() >= MAX_FX_SLOTS {
            return self.flash(format!("chain is full ({MAX_FX_SLOTS}) \u{00b7} delete one to paste"));
        }
        let at = after.map_or(track.fx_chain.len(), |slot| (slot + 1).min(track.fx_chain.len()));
        let label = copied.fx_type.label();
        // The slot's key comes with it, unless it cannot key here.
        let cleared = phosphor_app::sidechain::fit_keys(std::slice::from_mut(&mut copied), track);
        let mut chain = track.fx_chain.clone();
        chain.insert(at, copied);
        let mut follows = (track.lfos, track.automation.clone());
        follows.0.follow(ChainEdit::Insert(at));
        follows.1.follow(ChainEdit::Insert(at));
        self.put_chain(index, &chain, follows, "paste effect");
        self.nav.clip_view.fx_cursor = self.nav.tracks[index].midi_fx.len() + at;
        self.flash(pasted_words(&label, cleared));
    }

    /// `P` in a rack: the copied chain in place of this strip's — asked
    /// first when there is one to lose.
    pub(crate) fn paste_chain(&mut self) {
        let Some(copied) = self.nav.rack_copied.chain.as_ref() else {
            return self.flash("nothing copied \u{00b7} Y copies a whole chain");
        };
        let n = copied.len();
        let Some(track) = self.nav.current_track() else { return };
        // A chain holding a vocoder goes where a vocoder can, or not at all:
        // asked before the question, so nothing is replaced for nothing.
        if let Some(why) = copied.iter().find_map(|fx| phosphor_app::fx::vocoder::refused_on(track, fx.fx_type)) {
            return self.flash(why);
        }
        let here = track.fx_chain.len();
        if here == 0 {
            return self.replace_chain();
        }
        let name = self.nav.strip_name(self.nav.track_cursor);
        let question = format!("replace {here} effect{} on {name} with {n}?", if here == 1 { "" } else { "s" });
        self.nav.confirm_modal.show(ConfirmKind::ReplaceChain, &question);
    }

    /// The answer to "replace …?": the copied chain on this strip, as one
    /// undo step. An LFO on an effect that went goes with it.
    pub(crate) fn replace_chain(&mut self) {
        let Some(mut chain) = self.nav.rack_copied.chain.clone() else { return };
        let index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(index) else { return };
        let mut follows = (track.lfos, track.automation.clone());
        for _ in 0..track.fx_chain.len() {
            follows.0.follow(ChainEdit::Remove(0));
            follows.1.follow(ChainEdit::Remove(0));
        }
        let cleared = phosphor_app::sidechain::fit_keys(&mut chain, track);
        let n = chain.len();
        self.put_chain(index, &chain, follows, "paste chain");
        self.nav.clip_view.fx_cursor = self.nav.tracks[index].midi_fx.len();
        self.flash(pasted_words(&format!("{n} effect{}", if n == 1 { "" } else { "s" }), cleared));
    }

    /// Strip `index`'s chain, and the LFOs and lanes on it, set to these on
    /// both sides as one undo step: the road an undo of the chain takes.
    fn put_chain(
        &mut self,
        index: usize,
        chain: &[crate::state::FxInstance],
        (lfos, lanes): (phosphor_app::lfo::Lfos, phosphor_app::envelope::Lanes),
        what: &'static str,
    ) {
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackFx { track_idx: index });
        self.apply_fx_slice(index, chain);
        self.apply_lfo_slice(index, &lfos);
        self.apply_lanes_slice(index, &lanes);
        self.nav.commit_undo(before, what);
    }
}

/// What a paste of `what` says: that it can be undone, or that a key it
/// brought could not key here — a strip never keys off itself, and a group
/// or a bus takes no key.
fn pasted_words(what: &str, cleared: bool) -> String {
    if cleared {
        format!("{what} pasted \u{00b7} its key can't key here, cleared")
    } else {
        format!("{what} pasted \u{00b7} u undoes")
    }
}
