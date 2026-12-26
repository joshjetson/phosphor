//! An instrument, an effect, a MIDI effect, a track's first pattern and a
//! clip's new recording all arrive ready: applying any of them allocates and
//! frees nothing on the thread that applies it, and whatever each replaces
//! goes home down the retire channel. See [`TrackShape::built`].

use super::tests_retire_clips::{rig, touched_applying};
use super::*;
use crate::clip::ClipAudio;
use crate::fx::{Effect, FxContext, FxParamInfo};
use phosphor_plugin::sample::SamplePcm;

/// An effect whose start builds a delay line, as a real delay's does, so a
/// start on the applying thread would be seen.
struct Lines(Vec<f32>);

impl Effect for Lines {
    fn name(&self) -> &'static str {
        "lines"
    }
    fn init(&mut self, _sample_rate: f64, max_buffer_size: usize) {
        self.0 = vec![0.0; max_buffer_size * 8];
    }
    fn process(&mut self, _left: &mut [f32], _right: &mut [f32], _ctx: &FxContext<'_>) {}
    fn reset(&mut self) {}
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _index: usize) -> Option<FxParamInfo> {
        None
    }
    fn get_parameter(&self, _index: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _index: usize, _value: f32) {}
}

/// `command`, built as the front end builds what it sends.
fn ready(mixer: &Mixer, command: MixerCommand) -> MixerCommand {
    mixer.track_shape().built(command)
}

#[test]
fn an_instrument_set_and_swapped_allocates_and_frees_nothing_there() {
    let (mut mixer, retired) = rig(0);
    let synth = || Box::new(phosphor_dsp::synth::PhosphorSynth::new());
    let first = ready(&mixer, MixerCommand::SetInstrument { track_id: 0, instrument: synth() });
    assert!(matches!(first, MixerCommand::InstallInstrument { .. }), "the instrument was not started before it was sent");
    assert_eq!(touched_applying(&mut mixer, vec![first]), (0, 0), "setting an instrument reached the allocator");
    assert!(retired.try_recv().is_err(), "a track with no instrument had one to send home");

    let swap = ready(&mixer, MixerCommand::SetInstrument { track_id: 0, instrument: synth() });
    assert_eq!(touched_applying(&mut mixer, vec![swap]), (0, 0), "swapping an instrument reached the allocator");
    assert!(matches!(retired.try_recv(), Ok(Retired::Instrument(_))), "the replaced instrument did not go home");

    // One for a track that is gone goes home too, rather than dropping here.
    let stray = ready(&mixer, MixerCommand::SetInstrument { track_id: 9, instrument: synth() });
    assert_eq!(touched_applying(&mut mixer, vec![stray]), (0, 0));
    assert!(matches!(retired.try_recv(), Ok(Retired::Instrument(_))));
}

#[test]
fn an_effect_added_and_removed_allocates_and_frees_nothing_there() {
    let (mut mixer, retired) = rig(0);
    let add = ready(&mixer, MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Lines(Vec::new())) });
    assert!(matches!(add, MixerCommand::InstallFx { .. }), "the effect was not started before it was sent");
    let bus = ready(&mixer, MixerCommand::AddFx { target: FxTarget::Master, slot: 0, effect: Box::new(Lines(Vec::new())) });
    assert_eq!(touched_applying(&mut mixer, vec![add, bus]), (0, 0), "adding an effect reached the allocator");
    let remove = vec![
        MixerCommand::RemoveFx { target: FxTarget::Track(0), slot: 0 },
        MixerCommand::RemoveFx { target: FxTarget::Master, slot: 0 },
    ];
    assert_eq!(touched_applying(&mut mixer, remove), (0, 0), "removing an effect reached the allocator");
    let home = retired.try_iter().filter(|r| matches!(r, Retired::Effect(_))).count();
    assert_eq!(home, 2, "a removed effect did not go home");
}

#[test]
fn a_midi_effect_added_and_removed_allocates_and_frees_nothing_there() {
    let (mut mixer, retired) = rig(0);
    let arp = || Box::new(crate::midi_fx::Arpeggiator::new());
    let add = ready(&mixer, MixerCommand::AddMidiFx { track_id: 0, slot: 0, fx: arp() });
    assert!(matches!(add, MixerCommand::InstallMidiFx { .. }), "the MIDI effect was not started before it was sent");
    assert_eq!(touched_applying(&mut mixer, vec![add]), (0, 0), "adding a MIDI effect reached the allocator");
    let remove = vec![MixerCommand::RemoveMidiFx { track_id: 0, slot: 0 }];
    assert_eq!(touched_applying(&mut mixer, remove), (0, 0), "removing a MIDI effect reached the allocator");
    assert!(matches!(retired.try_recv(), Ok(Retired::MidiFx(_))), "the removed MIDI effect did not go home");

    // A full rack sends the newcomer home.
    let full: Vec<MixerCommand> = (0..=crate::midi_fx::MAX_MIDI_FX_SLOTS)
        .map(|slot| ready(&mixer, MixerCommand::AddMidiFx { track_id: 0, slot, fx: arp() }))
        .collect();
    assert_eq!(touched_applying(&mut mixer, full), (0, 0));
    assert!(matches!(retired.try_recv(), Ok(Retired::MidiFx(_))), "the refused one was dropped in the mix");
}

#[test]
fn a_tracks_first_pattern_allocates_nothing_there() {
    let (mut mixer, _retired) = rig(0);
    let mut block = crate::pattern::PatternBlock::empty();
    block.playing = true;
    let first = vec![MixerCommand::SetPattern { track_id: 0, slot: 0, block }];
    assert_eq!(touched_applying(&mut mixer, first), (0, 0), "the first pattern built its player in the callback");
    assert!(mixer.tracks[0].pattern.is_some(), "the pattern found no player");
}

#[test]
fn a_clips_recording_replaced_frees_nothing_there() {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, 512, 1);
    let (retire_tx, retired) = crossbeam_channel::bounded(8);
    mixer.retire_into(retire_tx);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Audio));
    tx.send(mixer.track_shape().built(MixerCommand::AddTrack { kind: TrackKind::Audio, handle })).unwrap();
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: 960 }).unwrap();
    mixer.apply_pending();
    let recording = || ClipAudio {
        pcm: Arc::new(SamplePcm { data: vec![0.0; 48_000], channels: 1, sample_rate: 48_000.0 }),
        source_start: 0,
        gain: 1.0,
    };
    // The clip holds the only reference to each, so letting one go here
    // would be the free of the whole recording.
    let set = |audio| vec![MixerCommand::SetClipAudio { track_id: 0, clip_index: 0, audio }];
    assert_eq!(touched_applying(&mut mixer, set(Some(recording()))), (0, 0));
    assert_eq!(touched_applying(&mut mixer, set(Some(recording()))), (0, 0), "the replaced recording was freed in the callback");
    assert_eq!(touched_applying(&mut mixer, set(None)), (0, 0), "the taken recording was freed in the callback");
    let home = retired.try_iter().filter(|r| matches!(r, Retired::ClipAudio(_))).count();
    assert_eq!(home, 2, "a recording the clip let go of did not go home");
}
