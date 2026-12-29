//! A circle's own effects, the screen-free half: the chain each circle
//! keeps — the very slots a track's insert chain keeps, [`FxInstance`]s —
//! its edits, and the chains the engine's players play the circle through
//! (see `phosphor_core::mixer::playground::LoopFx`).
//!
//! The circle's chain is the mirror. Each player that plays the circle runs
//! a chain of its own built from it here, off the audio thread: one staged
//! with every launch, and a fresh one for every player holding it when the
//! chain changes shape. A knob or a bypass goes to all of them at once, by
//! the circle. So the effects belong to the loop, not the deck: turned on
//! one deck, they are turned wherever the loop plays.
//!
//! Only the built-in effects go on a circle, and not those that delay
//! their sound. A plugin lives on its
//! track; a song track's circle plays through its track's own chain, the
//! circle's after it.

use phosphor_core::fx::{FxChain, MAX_FX_SLOTS};
use phosphor_core::mixer::playground::{holder, Holders, LoopFx, PlayerId};
use phosphor_core::mixer::MixerCommand;

use super::PlaygroundState;
use crate::engine_build::{builtin_effect, Commands};
use crate::state::{FxInstance, FxType, Meters};

/// What a plugin offered to a circle is told.
pub const PLUGINS_REFUSED: &str = "plugins go on a track \u{b7} loops take the built-in effects";

/// What an effect that delays its sound, offered to a circle, is told: a
/// circle plays to the beat with nothing to hold the rest back by, so the
/// loop would land late. On a track the mix keeps it in time.
#[must_use]
pub fn latent_refused(fx_type: FxType) -> String {
    format!("{} goes on a track \u{b7} loops can't keep its delay", fx_type.label())
}

/// A chain for one player, from a circle's slots, made and started here at
/// the rate and the block the engine runs at; and the meters of its
/// effects, in slot order. A slot this build cannot make passes the sound
/// through, so the slots stay numbered as the mirror numbers them.
fn build(instances: &[FxInstance]) -> (FxChain, Vec<Meters>) {
    let config = crate::plugins::host::live::audio_config();
    let mut chain = FxChain::new(config.sample_rate as u32);
    let mut meters = Vec::with_capacity(instances.len());
    for (slot, instance) in instances.iter().enumerate() {
        let mut effect = builtin_effect(instance).unwrap_or_else(|| Box::new(crate::plugins::missing::MissingEffect));
        effect.init(config.sample_rate, config.max_block);
        meters.push(Meters::of(effect.as_ref()));
        let _ = chain.insert(slot, effect);
        chain.set_bypass(slot, instance.bypass);
    }
    // A bypassed slot starts out of the sound rather than fading out of it.
    chain.reset();
    (chain, meters)
}

impl PlaygroundState {
    /// Whether `player` holds circle `id`, or may by the time the engine
    /// reads a command sent now: playing it, waiting with it, or just told
    /// it — the screen errs towards a chain too many, which goes back.
    fn holds(&self, player: PlayerId, id: u16) -> bool {
        let view = self.meter.view(player);
        view.slot == Some(id) || view.queued == Some(Some(id)) || self.on(player) == Some(id)
    }

    /// The circle's meters onto its mirror: a deck's chain's, the one the
    /// room hears, so a compressor's needle moves with what plays.
    fn watch(&mut self, index: usize, meters: Vec<Meters>) {
        if let Some(slot) = self.slots.get_mut(index) {
            for (instance, meter) in slot.fx.iter_mut().zip(meters) {
                instance.watch(meter);
            }
        }
    }

    /// Before circle `index` is launched on `player`: the chain it plays
    /// through, staged — nothing for a circle with no effects, which plays
    /// as it always did.
    pub(super) fn stage_fx(&mut self, player: PlayerId, index: usize, out: &mut Commands) {
        let Some(slot) = self.slots.get(index).filter(|s| !s.fx.is_empty()) else { return };
        let (chain, meters) = build(&slot.fx);
        let id = slot.id;
        if !player.cue_only() {
            self.watch(index, meters);
        }
        out.push(MixerCommand::LoopFx(LoopFx::Stage { player, slot: id, chain }));
    }

    /// Circle `index`'s chain changed shape: every player holding it gets a
    /// fresh one.
    fn reshape(&mut self, index: usize, out: &mut Commands) {
        let Some(id) = self.slots.get(index).map(|s| s.id) else { return };
        let holding = PlayerId::ALL.map(|p| self.holds(p, id));
        if !holding.contains(&true) {
            return;
        }
        let mut chains: Holders = Default::default();
        for (player, _) in PlayerId::ALL.into_iter().zip(holding).filter(|(_, held)| *held) {
            for waiting in [false, true] {
                let (chain, meters) = build(&self.slots[index].fx);
                if !player.cue_only() && !waiting {
                    self.watch(index, meters);
                }
                chains[holder(player, waiting)] = Some(chain);
            }
        }
        out.push(MixerCommand::LoopFx(LoopFx::Replace { slot: id, chains }));
    }

    /// Put `instance` in circle `index`'s chain at its canonical place, as a
    /// track's chain takes a new effect. Answers where it went, or why not.
    pub fn add_fx_instance(&mut self, index: usize, instance: FxInstance, out: &mut Commands) -> Result<usize, String> {
        let slot = self.slots.get_mut(index).ok_or_else(|| "no circle here \u{b7} a adds one".to_string())?;
        if instance.fx_type.plugin().is_some() {
            return Err(PLUGINS_REFUSED.into());
        }
        if crate::fx::too_late_for_a_loop(instance.fx_type) {
            return Err(latent_refused(instance.fx_type));
        }
        if slot.fx.len() >= MAX_FX_SLOTS {
            return Err(format!("{}: chain full \u{b7} remove one first", slot.name));
        }
        let at = crate::fx::insert_position(&slot.fx, instance.fx_type);
        // A loop's effects hear the loop: a copied slot's key stays behind.
        slot.fx.insert(at, FxInstance { gr: None, bands: None, key: crate::sidechain::SlotKey::default(), ..instance });
        self.reshape(index, out);
        Ok(at)
    }

    /// A new `fx_type` at its defaults on circle `index`.
    pub fn add_fx(&mut self, index: usize, fx_type: FxType, out: &mut Commands) -> Result<usize, String> {
        if fx_type.plugin().is_some() {
            return Err(PLUGINS_REFUSED.into());
        }
        if crate::fx::too_late_for_a_loop(fx_type) {
            return Err(latent_refused(fx_type));
        }
        if !crate::fx::is_built(fx_type) {
            return Err(format!("{} is not built yet", fx_type.label()));
        }
        let mut params = crate::fx::default_params(fx_type);
        // A loop has no other track to key it: its vocoder's voice is the
        // loop itself, its carrier one of the vocoder's own — the robot.
        if fx_type == FxType::Vocoder {
            for (index, value) in crate::fx::vocoder::roles_for(phosphor_core::project::TrackKind::Audio) {
                params[index] = value;
            }
        }
        self.add_fx_instance(index, FxInstance::new(fx_type, params), out)
    }

    /// Take effect `at` off circle `index`. Answers it.
    pub fn remove_fx(&mut self, index: usize, at: usize, out: &mut Commands) -> Option<FxInstance> {
        let slot = self.slots.get_mut(index)?;
        if at >= slot.fx.len() {
            return None;
        }
        let gone = slot.fx.remove(at);
        self.reshape(index, out);
        Some(gone)
    }

    /// Move effect `from` to `to` along circle `index`'s chain.
    pub fn move_fx(&mut self, index: usize, from: usize, to: usize, out: &mut Commands) -> bool {
        let Some(slot) = self.slots.get_mut(index) else { return false };
        if from >= slot.fx.len() || to >= slot.fx.len() || from == to {
            return false;
        }
        let moved = slot.fx.remove(from);
        slot.fx.insert(to, moved);
        self.reshape(index, out);
        true
    }

    /// One knob of effect `at` on circle `index`, in the effect's own
    /// unit, on the mirror and on every chain of it at once.
    pub fn set_fx_param(&mut self, index: usize, at: usize, param: usize, value: f32, out: &mut Commands) {
        let Some(slot) = self.slots.get_mut(index) else { return };
        let Some(stored) = slot.fx.get_mut(at).and_then(|i| i.params.get_mut(param)) else { return };
        *stored = value;
        out.push(MixerCommand::LoopFx(LoopFx::Param { slot: slot.id, fx: at, param, value }));
    }

    /// Effect `at`'s bypass switch on circle `index`.
    pub fn set_fx_bypass(&mut self, index: usize, at: usize, bypass: bool, out: &mut Commands) {
        let Some(slot) = self.slots.get_mut(index) else { return };
        let Some(instance) = slot.fx.get_mut(at) else { return };
        instance.bypass = bypass;
        out.push(MixerCommand::LoopFx(LoopFx::Bypass { slot: slot.id, fx: at, bypass }));
    }

    /// Circle `index`'s whole chain in or out of its sound — a DJ's effects
    /// button: out when any effect is in, else all back in. Answers
    /// whether it is out now; nothing for a circle without effects.
    pub fn toggle_fx_bypass(&mut self, index: usize, out: &mut Commands) -> Option<bool> {
        let fx = &self.slots.get(index)?.fx;
        if fx.is_empty() {
            return None;
        }
        let (bypass, count) = (fx.iter().any(FxInstance::is_active), fx.len());
        for at in 0..count {
            self.set_fx_bypass(index, at, bypass, out);
        }
        Some(bypass)
    }

    /// The players holding circles whose chains an undo step changed are
    /// told, as a track's chain is: a chain of the same effects in the same
    /// order has only the knobs and switches that moved sent, so its delay
    /// lines play on; one of another shape is sent fresh. `before` is each
    /// circle's chain as it was, by id.
    pub(super) fn reshape_changed(&mut self, before: &[(u16, Vec<FxInstance>)], out: &mut Commands) {
        for (id, was) in before {
            let Some(index) = self.index_of(*id).filter(|&i| self.slots[i].fx != *was) else { continue };
            let now = &self.slots[index].fx;
            let same_shape = now.len() == was.len() && now.iter().zip(was).all(|(a, b)| a.fx_type == b.fx_type);
            if !same_shape {
                self.reshape(index, out);
                continue;
            }
            for (fx, (a, b)) in now.iter().zip(was).enumerate() {
                for (param, (&value, old)) in a.params.iter().zip(b.params.iter().map(Some).chain(std::iter::repeat(None))).enumerate() {
                    if old != Some(&value) {
                        out.push(MixerCommand::LoopFx(LoopFx::Param { slot: *id, fx, param, value }));
                    }
                }
                if a.bypass != b.bypass {
                    out.push(MixerCommand::LoopFx(LoopFx::Bypass { slot: *id, fx, bypass: a.bypass }));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "fx_tests.rs"]
mod tests;
