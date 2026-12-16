//! The live engine's recordings, held so its drop of one is never the last.
//!
//! The ownership contract in `phosphor_plugin::sample` asks the side that
//! builds a buffer to keep a reference to it for as long as any plugin
//! might hold one, so that every drop on the audio thread is a refcount and
//! the free — of a recording that can be hundreds of megabytes — happens
//! somewhere that is allowed to take its time. A clip's takes are held by
//! the clip and by the undo history, and either can let go first: a clip
//! deleted, then its undo step pushed off the bottom of the stack, would
//! leave the engine holding the last reference when its `RemoveClip`
//! lands. So every buffer handed to the live engine is held here as well,
//! and let go only once nothing else anywhere holds it — engine included.

use std::cell::RefCell;
use std::sync::Arc;

use phosphor_core::mixer::MixerCommand;
use phosphor_plugin::sample::SamplePcm;

/// Every recording handed to the live engine and still alive somewhere.
#[derive(Default)]
pub struct Pins {
    held: RefCell<Vec<Arc<SamplePcm>>>,
}

impl Pins {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hold whatever recording `command` carries to the engine. A linear
    /// look for the same buffer, on the screen's thread, over the song's
    /// recordings — tens of them.
    pub fn hold(&self, command: &MixerCommand) {
        let MixerCommand::SetClipAudio { audio: Some(audio), .. } = command else { return };
        let mut held = self.held.borrow_mut();
        if !held.iter().any(|p| Arc::ptr_eq(p, &audio.pcm)) {
            held.push(Arc::clone(&audio.pcm));
        }
    }

    /// Let go of every recording nothing else holds any more — not a clip,
    /// not the undo history, not the engine, not a command on its way to
    /// it. Nobody can take a new reference to a buffer only this holds, so
    /// the free this makes is final, and it happens here.
    pub fn release_unused(&self) {
        self.held.borrow_mut().retain(|p| Arc::strong_count(p) > 1);
    }

    /// How many recordings are held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.held.borrow().len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::clip::ClipAudio;

    fn send(pcm: &Arc<SamplePcm>) -> MixerCommand {
        MixerCommand::SetClipAudio {
            track_id: 0,
            clip_index: 0,
            audio: Some(ClipAudio { pcm: Arc::clone(pcm), source_start: 0, gain: 1.0 }),
        }
    }

    #[test]
    fn a_recording_is_held_until_nothing_else_holds_it() {
        let pins = Pins::new();
        let pcm = Arc::new(SamplePcm { data: vec![0.0; 4], channels: 1, sample_rate: 48_000.0 });
        let command = send(&pcm);
        pins.hold(&command);
        pins.hold(&send(&pcm));
        assert_eq!(pins.len(), 1, "one buffer was held twice");

        // The engine still has it: the command stands in for its copy.
        drop(pcm);
        pins.release_unused();
        assert_eq!(pins.len(), 1, "let go while the engine still held it");

        // The engine drops it; now the pin is the last, and goes here.
        drop(command);
        pins.release_unused();
        assert!(pins.is_empty());
    }
}
