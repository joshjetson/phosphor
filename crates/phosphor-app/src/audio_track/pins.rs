//! What the live engine holds of the audio tracks, held here as well, so
//! that its drop of one is never the last.
//!
//! The ownership contract in `phosphor_plugin::sample` asks the side that
//! builds a buffer to keep a reference to it for as long as any plugin
//! might hold one, so that every drop on the audio thread is a refcount and
//! the free — of a recording that can be hundreds of megabytes, or a track's
//! four-second record ring — happens somewhere that is allowed to take its
//! time. A clip's takes are held by the clip and by the undo history, and
//! either can let go first: a clip deleted, then its undo step pushed off
//! the bottom of the stack, would leave the engine holding the last
//! reference when its `RemoveClip` lands. A record ring is held by the
//! writer as well, which forgets a track the moment it is removed. So every
//! such allocation handed to the live engine is held here too, and let go
//! only once nothing else anywhere holds it — engine included.

use std::any::Any;
use std::cell::RefCell;
use std::sync::Arc;

use phosphor_core::mixer::playground::{PlaygroundCommand, Sound, Source};
use phosphor_core::mixer::MixerCommand;

/// Everything handed to the live engine and still alive somewhere.
#[derive(Default)]
pub struct Pins {
    held: RefCell<Vec<Arc<dyn Any + Send + Sync>>>,
}

impl Pins {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hold whatever recording `command` carries to the engine.
    pub fn hold(&self, command: &MixerCommand) {
        match command {
            MixerCommand::SetClipAudio { audio: Some(audio), .. } => self.hold_any(audio.pcm.clone()),
            // A frozen track's audio is a region like a clip's.
            MixerCommand::SetFrozen { region: Some(region), .. } => {
                if let Some(audio) = &region.audio {
                    self.hold_any(audio.pcm.clone());
                }
            }
            // A playground loop: its recording, or the render it plays.
            MixerCommand::Playground(
                PlaygroundCommand::Launch { source: Source { sound: Sound::Audio(audio), .. }, .. }
                | PlaygroundCommand::LaunchAt { source: Source { sound: Sound::Audio(audio), .. }, .. }
                | PlaygroundCommand::Refresh { sound: Sound::Audio(audio), .. },
            ) => self.hold_any(audio.pcm.clone()),
            // A rehearsal's two loops, on the cue.
            MixerCommand::Playground(PlaygroundCommand::Rehearse { from, into, .. }) => {
                for source in [from, into] {
                    if let Sound::Audio(audio) = &source.sound {
                        self.hold_any(audio.pcm.clone());
                    }
                }
            }
            _ => {}
        }
    }

    /// Hold one shared allocation. A linear look for the same one, on the
    /// screen's thread, over the song's recordings and rings — tens.
    pub fn hold_any(&self, shared: Arc<dyn Any + Send + Sync>) {
        let mut held = self.held.borrow_mut();
        let address = Arc::as_ptr(&shared).cast::<()>();
        if !held.iter().any(|p| Arc::as_ptr(p).cast::<()>() == address) {
            held.push(shared);
        }
    }

    /// Let go of everything nothing else holds any more — not a clip, not
    /// the undo history, not the engine, not the writer, not a command on
    /// its way. Nobody can take a new reference to something only this
    /// holds, so the free this makes is final, and it happens here.
    pub fn release_unused(&self) {
        self.held.borrow_mut().retain(|p| Arc::strong_count(p) > 1);
    }

    /// How many allocations are held.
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
    use phosphor_plugin::sample::SamplePcm;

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

    /// A track's record ring outlives both of its ends: the writer letting
    /// go first leaves the audio thread's drop a refcount.
    #[test]
    fn a_record_ring_is_held_until_both_ends_are_gone() {
        let pins = Pins::new();
        let (tap, reader, keep) = phosphor_core::record_tap::record_tap(48_000);
        for part in keep.into_parts() {
            pins.hold_any(part);
        }
        drop(reader);
        pins.release_unused();
        assert_eq!(pins.len(), 3, "let go while the audio thread still held its end");
        drop(tap);
        pins.release_unused();
        assert!(pins.is_empty());
    }
}
