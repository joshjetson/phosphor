//! One slot of a chain — an effect and the bypass switch in front of it —
//! and the scratch its crossfade borrows.

use super::{Effect, FxContext, SlotKey, BYPASS_FADE_SECONDS};

/// One effect, the bypass switch in front of it, and the key it listens to.
pub struct FxSlot {
    pub(super) effect: Box<dyn Effect>,
    /// The other track this slot's effect keys off, when it keys off one.
    /// See [`SlotKey`].
    pub(crate) key: SlotKey,
    /// Where the switch is. The audible state is [`FxSlot::fade`], which
    /// walks towards this.
    pub(super) bypass: bool,
    /// Whether the effect took the switch itself (see
    /// [`Effect::bypass_inside`]): the slot then always runs it and its own
    /// fade stays where it is.
    pub(super) inside: bool,
    /// How much of the effect is in the signal: 1.0 fully wet, 0.0 fully dry.
    pub(super) fade: f32,
    /// How far `fade` moves per sample. Derived from the sample rate, so the
    /// crossfade lasts [`BYPASS_FADE_SECONDS`] at any rate.
    fade_step: f32,
}

impl FxSlot {
    pub(super) fn new(effect: Box<dyn Effect>, sample_rate: f32) -> Self {
        // Room for a whole block of a track's notes, made here, off the
        // audio thread, for an effect that plays to notes only.
        let notes = if effect.notes_from().is_some() { Vec::with_capacity(crate::mixer::PLUGIN_EVENT_CAPACITY) } else { Vec::new() };
        Self {
            effect,
            key: SlotKey { notes, ..SlotKey::default() },
            bypass: false,
            inside: false,
            fade: 1.0,
            fade_step: 1.0 / (BYPASS_FADE_SECONDS * sample_rate.max(1.0)),
        }
    }

    #[must_use]
    pub fn name(&self) -> &'static str {
        self.effect.name()
    }

    #[must_use]
    pub fn is_bypassed(&self) -> bool {
        self.bypass
    }

    /// Whether the crossfade has finished — a steady state, wet or dry. An
    /// effect that takes its own bypass has no crossfade in the slot.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        if self.inside {
            true
        } else if self.bypass {
            self.fade <= 0.0
        } else {
            self.fade >= 1.0
        }
    }

    #[must_use]
    pub fn effect(&self) -> &dyn Effect {
        self.effect.as_ref()
    }

    #[must_use]
    pub fn effect_mut(&mut self) -> &mut dyn Effect {
        self.effect.as_mut()
    }

    /// The key this slot listens to.
    #[must_use]
    pub fn key(&self) -> &SlotKey {
        &self.key
    }

    /// Move the switch, offering it to the effect first.
    pub(super) fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
        self.inside = self.effect.bypass_inside(bypass);
    }

    /// Run this slot over a block.
    ///
    /// Three paths, and the first two are the whole point:
    ///
    /// * **Settled wet** — the effect is handed the buffer and nothing else
    ///   happens to it. No crossfade arithmetic, so a chain of one effect is
    ///   exactly that effect. An effect that took its own bypass is always
    ///   on this path.
    /// * **Settled dry** — the buffer is not read or written at all. Bypass
    ///   is bit-identical because the samples are never touched, not because
    ///   a multiply by one happened to round back to where it started.
    /// * **Crossfading** — the dry signal is copied aside, the effect runs,
    ///   and the two are mixed sample by sample. Linear, because the two ends
    ///   have to land exactly on the steady states above.
    pub(super) fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>, dry: &mut FxScratch) {
        if self.is_settled() {
            if self.inside || !self.bypass {
                crate::rest::run_effect(self.effect.as_mut(), left, right, ctx);
            }
            return;
        }

        let frames = left.len().min(right.len());
        let (dry_l, dry_r) = dry.slices(frames);
        dry_l.copy_from_slice(&left[..frames]);
        dry_r.copy_from_slice(&right[..frames]);

        self.effect.process(left, right, ctx);

        let step = if self.bypass { -self.fade_step } else { self.fade_step };
        let mut fade = self.fade;
        for i in 0..frames {
            fade = (fade + step).clamp(0.0, 1.0);
            left[i] = left[i] * fade + dry_l[i] * (1.0 - fade);
            right[i] = right[i] * fade + dry_r[i] * (1.0 - fade);
        }
        self.fade = fade;

        // The switch has finished closing: drop the tail rather than freezing
        // it. A reverb that is switched back on a bar later starts from
        // silence instead of resuming a stale tail mid-decay, which is what
        // "bypass is hard" means.
        if self.bypass && self.fade <= 0.0 {
            self.effect.reset();
        }
    }

    /// Drop the effect's tail and land the switch where it was heading.
    pub(super) fn reset(&mut self) {
        self.effect.reset();
        self.fade = if self.bypass && !self.inside { 0.0 } else { 1.0 };
    }
}

/// The dry copy a bypass crossfade needs.
///
/// One per mixer rather than one per chain: only one slot is ever mid-fade
/// inside a single `process` call, because the slots run one after another.
/// Sixty-four tracks each holding two spare buffers would be a quarter of a
/// megabyte to make that fact invisible.
pub struct FxScratch {
    l: Vec<f32>,
    r: Vec<f32>,
}

impl FxScratch {
    #[must_use]
    pub fn new(max_buffer_size: usize) -> Self {
        Self {
            l: vec![0.0; max_buffer_size],
            r: vec![0.0; max_buffer_size],
        }
    }

    /// Two buffers of exactly `frames` samples.
    ///
    /// Grows only if a device hands the callback a block larger than the
    /// maximum it promised — the same deliberately-dead branch the mixer's
    /// own buffers carry, for the same reason.
    fn slices(&mut self, frames: usize) -> (&mut [f32], &mut [f32]) {
        if self.l.len() < frames {
            self.l.resize(frames, 0.0);
            self.r.resize(frames, 0.0);
        }
        (&mut self.l[..frames], &mut self.r[..frames])
    }
}

#[cfg(test)]
mod tests {
    use super::super::{FxChain, FxParamInfo};
    use super::*;

    /// An effect that delays by a few samples and takes its own bypass, as
    /// a latent built-in does: bypassed, it passes its input delayed by the
    /// same amount, so a switch never moves the signal in time.
    struct Latent {
        line: [f32; 4],
        at: usize,
        bypassed: bool,
        resets: usize,
    }

    impl Effect for Latent {
        fn name(&self) -> &'static str {
            "latent"
        }
        fn init(&mut self, _: f64, _: usize) {}
        fn process(&mut self, left: &mut [f32], right: &mut [f32], _: &FxContext<'_>) {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                let delayed = std::mem::replace(&mut self.line[self.at], *l);
                self.at = (self.at + 1) % self.line.len();
                // Wet adds a constant on top of the delayed input, so a test
                // can tell the two apart; dry is the delayed input alone.
                *l = delayed + if self.bypassed { 0.0 } else { 0.5 };
                *r = *l;
            }
        }
        fn reset(&mut self) {
            self.resets += 1;
        }
        fn parameter_count(&self) -> usize {
            0
        }
        fn parameter_info(&self, _: usize) -> Option<FxParamInfo> {
            None
        }
        fn get_parameter(&self, _: usize) -> f32 {
            0.0
        }
        fn set_parameter(&mut self, _: usize, _: f32) {}
        fn latency(&self) -> usize {
            self.line.len()
        }
        fn bypass_inside(&mut self, bypassed: bool) -> bool {
            self.bypassed = bypassed;
            true
        }
    }

    fn latent() -> Box<dyn Effect> {
        Box::new(Latent { line: [0.0; 4], at: 0, bypassed: false, resets: 0 })
    }

    /// **An effect that takes its own bypass is always run.** Switched off,
    /// the slot hands it every block, so it keeps passing its input at its
    /// own delay — no step back in time when the switch lands, and the
    /// slot's crossfade (against an undelayed dry) never starts.
    #[test]
    fn a_bypass_taken_inside_keeps_the_effect_running_at_its_delay() {
        let mut chain = FxChain::new(44_100);
        assert!(chain.insert(0, latent()).is_none());
        chain.set_bypass(0, true);
        assert!(chain.slot(0).unwrap().is_bypassed());
        assert!(chain.slot(0).unwrap().is_settled(), "the slot has no fade of its own to run");

        let mut scratch = FxScratch::new(16);
        let mut l: Vec<f32> = (1..=8).map(|i| i as f32).collect();
        let mut r = l.clone();
        chain.process(&mut l, &mut r, &FxContext::bare(44_100.0), &mut scratch);
        assert_eq!(l, [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0], "the dry is the input at the effect's delay");

        // The panic path lands nothing in the slot: the effect keeps running.
        chain.reset();
        assert_eq!(chain.slot(0).unwrap().fade, 1.0);
        chain.set_bypass(0, false);
        let mut l = vec![0.0f32; 8];
        let mut r = l.clone();
        chain.process(&mut l, &mut r, &FxContext::bare(44_100.0), &mut scratch);
        assert_eq!(l[0], 5.0 + 0.5, "back on, the wet carries on from the same delayed input");
    }
}
