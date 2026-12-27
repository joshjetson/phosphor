//! An instrument, an effect, a MIDI effect, a sampler's child, a track's
//! first pattern, a clip's new recording, a sampler's pads, phrases and
//! auditions, a progression, the tempo and chord maps, a record tap, a
//! frozen region and a bus's handle all arrive ready: applying any of them
//! allocates and frees nothing on the thread that applies it, and whatever
//! each replaces, or came in, goes home down the retire channel. See
//! [`TrackShape::built`].

use super::tests_retire_clips::{rig, touched_applying};
use super::*;
use crate::clip::{ClipAudio, ClipEvent};
use crate::fx::{Effect, FxContext, FxParamInfo};
use phosphor_plugin::sample::{PadConfig, PadLayer, PadPhrase, PhraseEvent, PreviewLayer, PreviewMode, SamplePcm};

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

/// How many of what came home `is` picks out, emptying the channel.
fn home(retired: &Receiver<Retired>, is: impl Fn(&Retired) -> bool) -> usize {
    retired.try_iter().filter(|r| is(r)).count()
}

/// `rig`'s track with a sampler on it, already installed.
fn sampler_rig() -> (Mixer, Receiver<Retired>) {
    let (mut mixer, retired) = rig(0);
    let sampler = ready(&mixer, MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(phosphor_dsp::sampler::Sampler::new()) });
    mixer.apply_command(sampler);
    (mixer, retired)
}

#[test]
fn a_sampler_child_set_and_swapped_allocates_and_frees_nothing_there() {
    let (mut mixer, retired) = sampler_rig();
    let synth = || Some(Box::new(phosphor_dsp::synth::PhosphorSynth::new()) as Box<dyn Plugin + Send>);
    let first = ready(&mixer, MixerCommand::SetSamplerChild { track_id: 0, child: synth() });
    assert!(matches!(first, MixerCommand::InstallSamplerChild { .. }), "the child was not started before it was sent");
    assert_eq!(touched_applying(&mut mixer, vec![first]), (0, 0), "setting a child reached the allocator");
    let swap = ready(&mixer, MixerCommand::SetSamplerChild { track_id: 0, child: synth() });
    assert_eq!(touched_applying(&mut mixer, vec![swap]), (0, 0), "swapping a child reached the allocator");
    let gone = ready(&mixer, MixerCommand::SetSamplerChild { track_id: 0, child: None });
    assert_eq!(touched_applying(&mut mixer, vec![gone]), (0, 0), "taking a child away reached the allocator");
    assert_eq!(home(&retired, |r| matches!(r, Retired::Instrument(_))), 2, "a replaced child did not go home");

    // A track that is not there, or holds no sampler, hands the child back.
    let stray = ready(&mixer, MixerCommand::SetSamplerChild { track_id: 9, child: synth() });
    assert_eq!(touched_applying(&mut mixer, vec![stray]), (0, 0));
    assert_eq!(home(&retired, |r| matches!(r, Retired::Instrument(_))), 1);
}

#[test]
fn sampler_deliveries_free_nothing_there() {
    let (mut mixer, retired) = sampler_rig();
    // The front end's own references, kept as the ownership contract asks:
    // what the sampler lets go of is then a count going down.
    let pcm = Arc::new(SamplePcm { data: vec![0.0; 4_800], channels: 1, sample_rate: 48_000.0 });
    let events: Arc<[PhraseEvent]> = Arc::from(vec![PhraseEvent { frame: 0, status: 0x90, data1: 60, data2: 100 }]);
    let layers = || vec![PadLayer::from_pcm(Arc::clone(&pcm))];
    let phrases = || vec![PadPhrase::from_events(Arc::clone(&events), 100)];
    let config = PadConfig::for_key(60);
    let preview = PreviewLayer { config, layer: PadLayer::from_pcm(Arc::clone(&pcm)), mode: PreviewMode::Once };
    let commands = || {
        vec![
            MixerCommand::SetSamplerPad { track_id: 0, pad: 3, config, layers: layers() },
            MixerCommand::SetSamplerPhrases { track_id: 0, pad: 3, phrases: phrases() },
            MixerCommand::SetSamplerRange { track_id: 0, pads: vec![(4, config, layers(), phrases())] },
            MixerCommand::SetSamplerPreview { track_id: 0, preview: Some(preview.clone()) },
            // A track that is not there sends what it was given home too.
            MixerCommand::SetSamplerPad { track_id: 9, pad: 3, config, layers: layers() },
        ]
    };
    // Twice: the second time every slot already holds something to replace.
    for pass in 0..2 {
        assert_eq!(touched_applying(&mut mixer, commands()), (0, 0), "a sampler delivery reached the allocator, pass {pass}");
        let back = home(&retired, |r| matches!(r, Retired::Layers(_) | Retired::Phrases(_) | Retired::Range(_) | Retired::Preview(_)));
        assert_eq!(back, 5, "a delivery's lists were freed in the mix");
    }
}

/// A wavetable delivered to a track's synth is a pointer moved in; the
/// table it was fading out comes back and goes home, and so does one sent
/// to a track that is not there. Each table here is the last reference to
/// itself, so a free in the mix would be seen.
#[test]
fn a_wavetable_delivery_frees_nothing_there() {
    use phosphor_dsp::wavetable::{table::build, WavetableSynth};
    let (mut mixer, retired) = rig(0);
    let synth = ready(&mixer, MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(WavetableSynth::new()) });
    mixer.apply_command(synth);
    let table = || {
        let cycle: Vec<f64> = (0..2048).map(|i| (std::f64::consts::TAU * i as f64 / 2048.0).sin()).collect();
        Arc::new(build::from_cycles("test", &cycle, 2048, true))
    };
    for pass in 0..3 {
        let delivery = vec![MixerCommand::SetWavetable { track_id: 0, osc: 0, table: table() }];
        assert_eq!(touched_applying(&mut mixer, delivery), (0, 0), "a delivery reached the allocator, pass {pass}");
        // The synth holds the table it fades out until the next delivery
        // hands it back: none home the first time, one each time after.
        assert_eq!(home(&retired, |r| matches!(r, Retired::Wavetable(_))), usize::from(pass > 0), "pass {pass}");
    }
    let stray = vec![MixerCommand::SetWavetable { track_id: 9, osc: 0, table: table() }];
    assert_eq!(touched_applying(&mut mixer, stray), (0, 0));
    assert_eq!(home(&retired, |r| matches!(r, Retired::Wavetable(_))), 1, "a table for no track did not go home");
}

/// A modulation tap is a pointer moved in, and the one it replaces goes
/// home — as does one for a track that is not there, and one an
/// instrument without a matrix hands straight back.
#[test]
fn a_mod_tap_delivery_frees_nothing_there() {
    use phosphor_dsp::wavetable::{panel::PARAM_COUNT, WavetableSynth};
    use phosphor_plugin::modtap::ModTap;
    let (mut mixer, retired) = rig(0);
    let synth = ready(&mixer, MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(WavetableSynth::new()) });
    mixer.apply_command(synth);
    let tap = || Arc::new(ModTap::new(PARAM_COUNT));
    for pass in 0..3 {
        let delivery = vec![MixerCommand::SetModTap { track_id: 0, tap: tap() }];
        assert_eq!(touched_applying(&mut mixer, delivery), (0, 0), "a tap reached the allocator, pass {pass}");
        assert_eq!(home(&retired, |r| matches!(r, Retired::ModTap(_))), usize::from(pass > 0), "pass {pass}");
    }
    let stray = vec![MixerCommand::SetModTap { track_id: 9, tap: tap() }];
    assert_eq!(touched_applying(&mut mixer, stray), (0, 0));
    assert_eq!(home(&retired, |r| matches!(r, Retired::ModTap(_))), 1, "a tap for no track did not go home");
    let plain = ready(&mixer, MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(phosphor_dsp::synth::PhosphorSynth::new()) });
    mixer.apply_command(plain);
    let refused = vec![MixerCommand::SetModTap { track_id: 0, tap: tap() }];
    assert_eq!(touched_applying(&mut mixer, refused), (0, 0));
    assert_eq!(home(&retired, |r| matches!(r, Retired::ModTap(_))), 1, "a tap no matrix took did not go home");
}

/// A set of LFO curves is a pointer moved in; the set it replaces goes
/// home, as does one for no track.
#[test]
fn a_curve_delivery_frees_nothing_there() {
    use phosphor_dsp::wavetable::{default_curves, WavetableSynth};
    let (mut mixer, retired) = rig(0);
    let synth = ready(&mixer, MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(WavetableSynth::new()) });
    mixer.apply_command(synth);
    for pass in 0..3 {
        let delivery = vec![MixerCommand::SetLfoCurves { track_id: 0, curves: default_curves() }];
        assert_eq!(touched_applying(&mut mixer, delivery), (0, 0), "curves reached the allocator, pass {pass}");
        assert_eq!(home(&retired, |r| matches!(r, Retired::Curves(_))), 1, "pass {pass}");
    }
    let stray = vec![MixerCommand::SetLfoCurves { track_id: 9, curves: default_curves() }];
    assert_eq!(touched_applying(&mut mixer, stray), (0, 0));
    assert_eq!(home(&retired, |r| matches!(r, Retired::Curves(_))), 1, "curves for no track did not go home");
}

#[test]
fn a_progression_and_the_maps_free_nothing_there() {
    let (mut mixer, retired) = rig(0);
    let chord = ready(&mixer, MixerCommand::AddMidiFx { track_id: 0, slot: 0, fx: Box::new(crate::midi_fx::ChordDevice::new()) });
    mixer.apply_command(chord);
    let user = crate::midi_fx::UserChord { root: 0, quality: 0, bass: 0, custom: [0; 8], custom_len: 0 };
    let progression = vec![MixerCommand::SetMidiFxProgression { track_id: 0, slot: 0, chords: vec![user; 4] }];
    assert_eq!(touched_applying(&mut mixer, progression), (0, 0), "a progression was freed in the mix");
    assert_eq!(home(&retired, |r| matches!(r, Retired::Chords(_))), 1);

    // The mixer holds the only reference to each map it lets go of.
    for _ in 0..2 {
        let maps = vec![
            MixerCommand::SetTempoMap(Arc::new(crate::tempo_map::TempoMap::constant(12_000))),
            MixerCommand::SetChordMap(Arc::new(crate::chord_map::ChordMap::new(vec![(0, None)]))),
        ];
        assert_eq!(touched_applying(&mut mixer, maps), (0, 0), "a replaced map was freed in the mix");
        assert_eq!(home(&retired, |r| matches!(r, Retired::TempoMap(_) | Retired::ChordMap(_))), 2);
    }
}

#[test]
fn a_tap_a_frozen_region_and_a_bus_handle_replaced_free_nothing_there() {
    let (mut mixer, retired) = rig(0);
    // Only the tap holds its rings: the screen's ends are let go of here.
    let tap = || crate::record_tap::record_tap(48_000).0;
    let region = || Some(crate::clip::MidiClip::new(0, 960, vec![ClipEvent::new(0, 0x90, 60, 100)]));
    let bus = || Arc::new(TrackHandle::new(usize::MAX, TrackKind::Return(ReturnSlot::at(0))));
    for _ in 0..2 {
        let commands = vec![
            MixerCommand::SetRecordTap { track_id: 0, tap: tap() },
            MixerCommand::SetSetTap(tap()),
            MixerCommand::SetFrozen { track_id: 0, region: region(), ring_from: i64::MAX },
            MixerCommand::AddTrack { kind: TrackKind::Return(ReturnSlot::at(0)), handle: bus() },
        ];
        assert_eq!(touched_applying(&mut mixer, commands), (0, 0), "a replaced tap, region or handle was freed in the mix");
    }
    // The first pass had nothing to replace; the second replaced all four.
    let back = home(&retired, |r| matches!(r, Retired::Tap(_) | Retired::Clip(_) | Retired::Handle(_)));
    assert_eq!(back, 4, "something replaced did not go home");
}
