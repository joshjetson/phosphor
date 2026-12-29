//! Pad keys: a chain keyed off one pad of a drum kit or a sampler hears that
//! pad and nothing else of the instrument; a whole-track key hears it all;
//! nobody pays for taps nobody asked for; and none of it allocates.

use super::tests::{add_fixed_track, apply_all, make_note_on, setup_mixer, KeyCopy};
use super::*;
use phosphor_dsp::drum_rack::DrumRack;
use phosphor_dsp::sampler::Sampler;
use phosphor_midi::message::MidiMessage;
use phosphor_plugin::sample::{PadConfig, PadLayer, SamplePcm, PAD_BASE_NOTE};

const KICK: u8 = 36;
const SNARE: u8 = 38;
const FRAMES: usize = 256;

/// The instrument's track (id 0: armed, and muted, so that only the key
/// is heard) and a keyed track (id 1) whose own sound is silence. With
/// `copy` its chain replaces that silence with its key; without, nothing
/// does until key listen is armed.
fn rig(instrument: Box<dyn Plugin + Send>, pad: Option<PadRange>, copy: bool) -> (Mixer, Sender<MixerCommand>, Arc<Transport>) {
    let (mut mixer, tx, _takes, transport) = setup_mixer();
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
    handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
    handle.config.muted.store(true, std::sync::atomic::Ordering::Relaxed);
    handle.config.set_volume(1.0);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument }).unwrap();
    let _keyed = add_fixed_track(&tx, 1, 0.0);
    // The key is the slot's: without the copier, a unity gain holds it.
    let effect: Box<dyn Effect> = if copy { Box::new(KeyCopy) } else { Box::new(crate::fx::Gain::at(0.0)) };
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(1), slot: 0, effect }).unwrap();
    tx.send(MixerCommand::SetKeySource { track_id: 1, slot: 0, source: Some(0) }).unwrap();
    if pad.is_some() {
        tx.send(MixerCommand::SetKeyPad { track_id: 1, slot: 0, pad, taps: None }).unwrap();
    }
    apply_all(&mut mixer);
    (mixer, tx, transport)
}

/// `blocks` blocks of the mix, `notes` struck at the top of the first.
fn play(mixer: &mut Mixer, transport: &Transport, notes: &[u8], blocks: usize) -> Vec<f32> {
    let struck: Vec<MidiMessage> = notes.iter().map(|&n| make_note_on(n, 110)).collect();
    let mut out = vec![0.0f32; FRAMES * 2];
    let mut all = Vec::with_capacity(FRAMES * 2 * blocks);
    for block in 0..blocks {
        out.fill(0.0);
        mixer.process(&mut out, if block == 0 { &struck } else { &[] }, transport);
        all.extend_from_slice(&out);
        transport.advance(FRAMES as u32, 44_100);
    }
    all
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().map(|s| s.abs()).fold(0.0, f32::max)
}

/// A sampler with a loud sine on C4 and a quiet one on D4.
fn two_pad_sampler() -> Box<Sampler> {
    let sine = |amp: f32| {
        let data = (0..44_100).map(|i| amp * (std::f32::consts::TAU * 220.0 * i as f32 / 44_100.0).sin()).collect();
        Arc::new(SamplePcm { data, channels: 1, sample_rate: 44_100.0 })
    };
    let mut sampler = Box::new(Sampler::new());
    for (note, amp) in [(60u8, 0.5f32), (62, 0.3)] {
        sampler.set_sampler_pad(note - PAD_BASE_NOTE, &PadConfig::for_key(note), &[PadLayer::from_pcm(sine(amp))]);
    }
    sampler
}

/// **The kick pad keys on the kick, never the snare.** A whole-track key
/// on the same kit hears the snare too — which is the whole reason a pad
/// key exists.
#[test]
fn a_kick_pad_key_hears_the_kick_and_not_the_snare() {
    let kick = Some(PadRange::note(KICK));
    let (mut mixer, _tx, transport) = rig(Box::new(DrumRack::new()), kick, true);
    let snare_alone = play(&mut mixer, &transport, &[SNARE], 8);
    assert!(peak(&snare_alone) < 1.0e-6, "the kick pad's key heard the snare: {}", peak(&snare_alone));

    let (mut mixer, _tx, transport) = rig(Box::new(DrumRack::new()), kick, true);
    let kick_alone = play(&mut mixer, &transport, &[KICK], 8);
    assert!(peak(&kick_alone) > 0.05, "the kick pad's key heard nothing: {}", peak(&kick_alone));

    let (mut mixer, _tx, transport) = rig(Box::new(DrumRack::new()), None, true);
    let whole = play(&mut mixer, &transport, &[SNARE], 8);
    assert!(peak(&whole) > 0.05, "a whole-track key missed the snare: {}", peak(&whole));
}

/// The pad's key is the pad as the kit plays it: struck with the snare,
/// the kick's key is what the whole kit plays with the kick struck alone.
#[test]
fn a_pad_key_is_its_pad_as_the_kit_plays_it() {
    let (mut mixer, _tx, transport) = rig(Box::new(DrumRack::new()), Some(PadRange::note(KICK)), true);
    let pad = play(&mut mixer, &transport, &[KICK, SNARE], 8);
    let (mut mixer, _tx, transport) = rig(Box::new(DrumRack::new()), None, true);
    let alone = play(&mut mixer, &transport, &[KICK], 8);
    let worst = pad.iter().zip(&alone).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(worst < 1.0e-4, "the kick's key strayed from the kick by {worst}");
}

/// A sampler's pad keys on its own sample, never its neighbour's.
#[test]
fn a_sampler_pad_key_hears_its_own_sample() {
    let c4 = Some(PadRange::note(60));
    let (mut mixer, _tx, transport) = rig(two_pad_sampler(), c4, true);
    let other = play(&mut mixer, &transport, &[62], 4);
    assert!(peak(&other) < 1.0e-6, "C4's key heard D4: {}", peak(&other));
    let (mut mixer, _tx, transport) = rig(two_pad_sampler(), c4, true);
    let own = play(&mut mixer, &transport, &[60, 62], 4);
    assert!(peak(&own) > 0.2, "C4's key heard nothing of C4: {}", peak(&own));
    // A zone's range keys off every key in it.
    let (mut mixer, _tx, transport) = rig(two_pad_sampler(), Some(PadRange::span(60, 62)), true);
    let zone = play(&mut mixer, &transport, &[62], 4);
    assert!(peak(&zone) > 0.1, "a range missed a key inside it: {}", peak(&zone));
}

/// **Key listen plays the pad alone**, sample for sample the key the
/// compressor hears.
#[test]
fn key_listen_plays_the_pad_alone() {
    let kick = Some(PadRange::note(KICK));
    let (mut mixer, tx, transport) = rig(Box::new(DrumRack::new()), kick, false);
    tx.send(super::tests::listen(Some(1))).unwrap();
    apply_all(&mut mixer);
    let heard = play(&mut mixer, &transport, &[KICK, SNARE], 6);
    let (mut mixer, _tx, transport) = rig(Box::new(DrumRack::new()), kick, true);
    let key = play(&mut mixer, &transport, &[KICK, SNARE], 6);
    assert!(peak(&heard) > 0.05, "key listen played nothing");
    for (i, (a, b)) in heard.iter().zip(&key).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "sample {i}: listened {a}, the key was {b}");
    }
}

/// **Nobody pays for taps nobody asked for.** A whole-track key gives its
/// track no taps at all; a pad key put back to the whole track hands its
/// track's taps back to be freed, so the instrument renders as it always
/// did.
#[test]
fn taps_cost_nothing_until_a_pad_is_asked_for() {
    let (mut mixer, tx, transport) = rig(Box::new(DrumRack::new()), None, true);
    let _ = play(&mut mixer, &transport, &[KICK], 2);
    assert!(mixer.tracks[0].pad_taps.is_none(), "a whole-track key gave its track taps");

    tx.send(MixerCommand::SetKeyPad { track_id: 1, slot: 0, pad: Some(PadRange::note(KICK)), taps: None }).unwrap();
    apply_all(&mut mixer);
    let _ = play(&mut mixer, &transport, &[KICK], 2);
    assert!(mixer.tracks[0].pad_taps.as_ref().is_some_and(|t| !t.is_empty()), "the pad key was not served");

    tx.send(MixerCommand::SetKeySource { track_id: 1, slot: 0, source: Some(0) }).unwrap();
    apply_all(&mut mixer);
    let _ = play(&mut mixer, &transport, &[], 1);
    assert!(mixer.tracks[0].pad_taps.is_none(), "a gone pad key's taps were kept");
    assert!(mixer.tracks[1].chain.slot(0).unwrap().key().spare.is_none(), "a gone pad key's spare was kept");
}

/// **A slot taken out takes its pad key's buffers home.** Its spare goes
/// back to be freed off the audio thread, and its source's taps with it
/// once nothing names them.
#[test]
fn a_removed_slot_hands_its_pad_buffers_back() {
    let (mut mixer, tx, transport) = rig(Box::new(DrumRack::new()), Some(PadRange::note(KICK)), true);
    let _ = play(&mut mixer, &transport, &[KICK], 2);
    assert!(mixer.tracks[0].pad_taps.is_some(), "the pad key was not served");
    tx.send(MixerCommand::RemoveFx { target: FxTarget::Track(1), slot: 0 }).unwrap();
    apply_all(&mut mixer);
    let _ = play(&mut mixer, &transport, &[], 1);
    assert!(mixer.tracks[0].pad_taps.is_none(), "a removed slot's pad taps were kept");
}

/// A pad key whose track is deleted falls back to the keyed track's own
/// sound that same block — here, silence.
#[test]
fn a_pad_key_whose_track_goes_falls_back() {
    let (mut mixer, tx, transport) = rig(Box::new(DrumRack::new()), Some(PadRange::note(KICK)), true);
    assert!(peak(&play(&mut mixer, &transport, &[KICK], 2)) > 0.05);
    tx.send(MixerCommand::RemoveTrack { track_id: 0 }).unwrap();
    apply_all(&mut mixer);
    assert_eq!(peak(&play(&mut mixer, &transport, &[], 2)), 0.0, "the keyed track kept reading a gone pad");
}

/// **Real-time safe.** Serving a pad key — the spare handed over, the pad
/// asked for each block, the instrument filling it — never reaches the
/// allocator.
#[test]
fn serving_a_pad_key_does_not_allocate() {
    let (mut mixer, _tx, transport) = rig(Box::new(DrumRack::new()), Some(PadRange::note(KICK)), true);
    let mut out = vec![0.0f32; FRAMES * 2];
    let struck = [make_note_on(KICK, 110), make_note_on(SNARE, 100)];
    let allocations = crate::alloc_count::allocations_during(|| {
        for block in 0..16 {
            mixer.process(&mut out, if block % 4 == 0 { &struck } else { &[] }, &transport);
            transport.advance(FRAMES as u32, 44_100);
        }
    });
    assert_eq!(allocations, 0, "serving a pad key reached the allocator");
    assert!(mixer.tracks[0].pad_taps.is_some());
}
