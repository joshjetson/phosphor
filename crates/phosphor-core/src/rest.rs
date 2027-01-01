//! Resting: an instrument waiting for its next note, or an effect whose
//! tail has died away, is not run while nothing reaches it.
//!
//! Each instrument and effect says for itself when it is at rest (see
//! [`Plugin::at_rest`] and [`Effect::at_rest`]): only when a block of
//! silence would change nothing in it but what its `rest` moves on in the
//! same way. So there is no threshold, no hold time and nothing to wake:
//! the question is asked afresh every block, after every note, knob, lane
//! and LFO has reached it, and the first block with anything in it runs
//! the ordinary way. The mix is the same samples resting or not.
//!
//! Both doors an instrument or an effect is run through are here, so every
//! place that runs one rests it by the same rule.

use phosphor_plugin::pad_tap::PadTaps;
use phosphor_plugin::{MidiEvent, Plugin};

use crate::fx::{Effect, FxContext};

#[cfg(feature = "test-introspection")]
thread_local!(static KEPT_AWAKE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Run `job` with nothing on this thread resting, everything run every
/// block as before resting existed: what a test holds the resting mix to.
/// A render on one thread is wholly on the calling one.
#[cfg(feature = "test-introspection")]
pub fn kept_awake<T>(job: impl FnOnce() -> T) -> T {
    KEPT_AWAKE.with(|k| k.set(true));
    let out = job();
    KEPT_AWAKE.with(|k| k.set(false));
    out
}

/// Whether resting is allowed here: always, but inside [`kept_awake`].
fn may_rest() -> bool {
    #[cfg(feature = "test-introspection")]
    {
        !KEPT_AWAKE.with(std::cell::Cell::get)
    }
    #[cfg(not(feature = "test-introspection"))]
    {
        true
    }
}

/// Whether both sides of a block are silent, every sample zero.
///
/// A scan, but one that stops at the first sound: a block with anything in
/// it is answered at its first sample, and only a silent block is read to
/// its end — a read that costs a small part of running the effect it may
/// save running.
#[must_use]
pub fn silent(left: &[f32], right: &[f32]) -> bool {
    left.iter().chain(right).all(|&s| s == 0.0)
}

/// Run `effect` over a block in place, or let it rest: it rests when it
/// says it is at rest and nothing reaches it — its input silent, and its
/// sidechain key, if it reads one, silent too.
pub fn run_effect(effect: &mut dyn Effect, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
    if may_rest() && silent(left, right) && ctx.key.is_none_or(|(l, r)| silent(l, r)) && effect.at_rest(ctx) {
        effect.rest(left.len(), ctx);
    } else {
        effect.process(left, right, ctx);
    }
}

/// Play `events` on `instrument` into `outs` — with its pads beside, while
/// something keys off one — or let it rest when no event comes and it says
/// it is at rest. A resting instrument's block is zeros, as its `process`
/// would have written, and its taps stay as they arrive: cleared.
pub fn play_instrument(
    instrument: &mut dyn Plugin,
    outs: &mut [&mut [f32]; 2],
    events: &[MidiEvent],
    taps: Option<&mut PadTaps>,
) {
    if events.is_empty() && may_rest() && instrument.at_rest() {
        for out in outs.iter_mut() {
            out.fill(0.0);
        }
        instrument.rest(outs[0].len());
        return;
    }
    match taps {
        Some(taps) => instrument.process_with_taps(&[], outs, events, taps),
        None => instrument.process(&[], outs, events),
    }
}
