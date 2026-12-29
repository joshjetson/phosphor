//! What the front end builds before it sends: a track, an instrument, an
//! insert, a MIDI effect, a sampler's child — each made and started on the sender's thread at
//! the engine's own rate and largest block, so the audio thread only moves
//! it into place.
//!
//! Starting an instrument builds its voices, and an effect its delay lines;
//! a track is the better part of a megabyte of buffers. Any of that in the
//! callback is the allocator, and an allocation that size is a system call.
//! So the live engine and every render send what [`TrackShape::built`]
//! makes, and the commands it replaces remain only as the road the tools
//! and the tests take, built where they are applied.

use super::*;

/// What a mixer's tracks, instruments and effects are built to — its rate
/// and largest block — so the front end can build them on its own thread
/// and send them ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackShape {
    sample_rate: u32,
    max_block: usize,
}

impl TrackShape {
    #[must_use]
    pub const fn new(sample_rate: u32, max_block: usize) -> Self {
        Self { sample_rate, max_block }
    }

    /// `command`, with whatever it carries built here:
    ///
    /// * an `AddTrack` for an instrument, audio or group track becomes the
    ///   built track's [`MixerCommand::InstallTrack`];
    /// * a `SetInstrument`, `AddFx`, `AddChannel`, `AddMidiFx` or `SetSamplerChild` has
    ///   its box started (`init`) here and becomes the matching `Install…`
    ///   command;
    /// * a `SetKeyPad` naming a pad gets the buffers that pad is rendered
    ///   into.
    ///
    /// Every other command — the buses' and the master's `AddTrack` among
    /// them — is as it was. A hosted plugin's `init` only checks its rate:
    /// it was activated when it was loaded, on the thread its format asks
    /// for, so starting it here changes nothing about where that happens.
    #[must_use]
    pub fn built(self, command: MixerCommand) -> MixerCommand {
        let (rate, block) = (f64::from(self.sample_rate), self.max_block);
        match command {
            MixerCommand::AddTrack { kind: TrackKind::Instrument | TrackKind::Audio | TrackKind::Group, handle } => {
                MixerCommand::InstallTrack(AudioTrack::new(handle, self.sample_rate, self.max_block))
            }
            MixerCommand::SetInstrument { track_id, mut instrument } => {
                instrument.init(rate, block);
                MixerCommand::InstallInstrument { track_id, instrument }
            }
            MixerCommand::AddFx { target, slot, mut effect } => {
                effect.init(rate, block);
                MixerCommand::InstallFx { target, slot, effect }
            }
            MixerCommand::AddChannel { target, mut effect } => {
                effect.init(rate, block);
                MixerCommand::InstallChannel { target, effect }
            }
            MixerCommand::AddMidiFx { track_id, slot, mut fx } => {
                fx.init(rate, block);
                MixerCommand::InstallMidiFx { track_id, slot, fx }
            }
            // The sampler renders its child in blocks of its own size at
            // its own rate, which are the engine's.
            MixerCommand::SetSamplerChild { track_id, mut child } => {
                if let Some(child) = child.as_mut() {
                    child.init(rate, block);
                }
                MixerCommand::InstallSamplerChild { track_id, child }
            }
            // A pad key brings the buffers its pad is rendered into, sized
            // to the engine's largest block.
            MixerCommand::SetKeyPad { track_id, slot, pad: Some(pad), taps: None } => {
                MixerCommand::SetKeyPad { track_id, slot, pad: Some(pad), taps: Some(Box::new(PadTaps::new(block))) }
            }
            other => other,
        }
    }
}
