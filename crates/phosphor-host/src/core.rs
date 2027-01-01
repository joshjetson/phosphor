//! The audio-thread half of a plugin of either standard, as the faces in
//! [`crate::faces`] drive it. One enum rather than a trait object: two
//! kinds, known here, and a match is the cheaper call on the audio thread.

use phosphor_plugin::{MidiEvent, TransportInfo};

/// Events one block can carry to a plugin: notes, controllers and control
/// changes together. Past this, a block's later events are dropped — a
/// thousand in a few milliseconds is a stuck controller, not music.
pub(crate) const EVENTS: usize = 1024;

pub(crate) enum Core {
    Clap(crate::clap::Core),
    Vst3(crate::vst::Core),
}

impl Core {
    /// Turn control `index` to `value` (in the plugin's own units) at the
    /// start of the next block.
    pub fn queue(&mut self, index: usize, value: f64) {
        match self {
            Self::Clap(core) => core.queue(index, value),
            Self::Vst3(core) => core.queue(index, value),
        }
    }

    /// Put control `index` at `plain` for now, on behalf of an LFO, where
    /// the player has it at `base`: a CLAP control that takes modulation is
    /// sent the difference as a modulation and keeps its value; any other
    /// is sent the value, at the start of the next block.
    pub fn modulate(&mut self, index: usize, plain: f64, base: f64) {
        match self {
            Self::Clap(core) => core.modulate(index, plain, base),
            Self::Vst3(core) => core.queue(index, plain),
        }
    }

    /// Stop processing, on the audio thread, before being sent away.
    pub fn release(&mut self) {
        match self {
            Self::Clap(core) => core.release(),
            Self::Vst3(core) => core.release(),
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::Clap(core) => core.reset(),
            Self::Vst3(core) => core.reset(),
        }
    }

    /// Whether the plugin may rest this block, by its own word. CLAP has
    /// one — its sleep — and is taken at it. VST3's silence flags are only
    /// a hint about a block already made, so a VST3 plugin always runs.
    pub fn asleep(&self) -> bool {
        match self {
            Self::Clap(core) => core.asleep(),
            Self::Vst3(_) => false,
        }
    }

    /// `frames` frames it rests through instead of running.
    pub fn sleep(&mut self, frames: usize) {
        if let Self::Clap(core) = self {
            core.sleep(frames);
        }
    }

    /// One block into `io`; an effect reads it first.
    pub fn run(&mut self, effect: bool, io: (&mut [f32], &mut [f32]), midi: &[MidiEvent], transport: &TransportInfo) {
        match self {
            Self::Clap(core) => core.run(effect, io, midi, transport),
            Self::Vst3(core) => core.run(effect, io, midi, transport),
        }
    }
}
