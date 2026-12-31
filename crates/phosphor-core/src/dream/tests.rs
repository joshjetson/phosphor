//! The Dream Synth's routing, played out on probes that write down what
//! they are handed, and once on real synths for the sound.

use std::sync::{Arc, Mutex};

use phosphor_plugin::routed::MidiRoute;
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use super::*;

/// Every (status, note, velocity) a probe was handed, by layer.
type Log = Arc<Mutex<Vec<(usize, u8, u8, u8)>>>;

/// An instrument that writes down its events and plays a constant while a
/// note is down, so a test can hear which layer sounds.
struct Probe {
    layer: usize,
    log: Log,
    down: usize,
    level: f32,
}

impl Plugin for Probe {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "probe".into(), version: String::new(), author: String::new(), category: PluginCategory::Instrument }
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &[&[f32]], outputs: &mut [&mut [f32]], events: &[MidiEvent]) {
        for ev in events {
            self.log.lock().unwrap().push((self.layer, ev.status, ev.data1, ev.data2));
            match ev.status & 0xF0 {
                0x90 if ev.data2 > 0 => self.down += 1,
                0x80 | 0x90 => self.down = self.down.saturating_sub(1),
                _ => {}
            }
        }
        let v = if self.down > 0 { self.level } else { 0.0 };
        for out in outputs.iter_mut() {
            out.fill(v);
        }
    }
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<ParameterInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
}

const BLOCK: usize = 64;

fn patch(log: &Log, layers: usize, levels: &[f32]) -> Box<dyn Plugin> {
    let specs = (0..layers)
        .map(|layer| LayerSpec {
            plugin: Some(Box::new(Probe { layer, log: log.clone(), down: 0, level: levels.get(layer).copied().unwrap_or(0.25) })),
            panel: Vec::new(),
            route: None,
        })
        .collect();
    let mut set = LayerSet::new(specs);
    set.init(48_000.0, BLOCK);
    Box::new(set)
}

fn host(log: &Log, layers: usize) -> DreamHost {
    let mut host = DreamHost::new(Some(patch(log, layers, &[])));
    host.init(48_000.0, BLOCK);
    host
}

fn set(host: &mut DreamHost, layer: usize, field: Field, value: i32) {
    host.set_parameter(index(layer, field), field.encode(value));
}

fn note(status: u8, key: u8, velocity: u8) -> MidiEvent {
    MidiEvent { sample_offset: 0, status, data1: key, data2: velocity }
}

/// One block with `events`, answering the left channel's first sample.
fn play(host: &mut DreamHost, events: &[MidiEvent]) -> f32 {
    let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    host.process(&[], &mut [&mut l, &mut r], events);
    l[BLOCK - 1]
}

fn notes(log: &Log) -> Vec<(usize, u8, u8, u8)> {
    std::mem::take(&mut *log.lock().unwrap()).into_iter().filter(|e| e.1 & 0xF0 == 0x90 || e.1 & 0xF0 == 0x80).collect()
}

/// The owner's split: a bass under C3, a lead from C3 up an octave
/// higher. Each key reaches only its side, transposed where asked.
#[test]
fn a_split_sends_each_hand_to_its_own_synth() {
    let log = Log::default();
    let mut h = host(&log, 2);
    set(&mut h, 0, Field::High, 47);
    set(&mut h, 1, Field::Low, 48);
    set(&mut h, 1, Field::Shift, 12);
    play(&mut h, &[note(0x90, 40, 100), note(0x90, 60, 90)]);
    assert_eq!(notes(&log), vec![(0, 0x90, 40, 100), (1, 0x90, 72, 90)]);
}

/// Overlapping zones stack: one key, both layers.
#[test]
fn overlapping_layers_both_sound() {
    let log = Log::default();
    let mut h = host(&log, 2);
    play(&mut h, &[note(0x90, 60, 100)]);
    assert_eq!(notes(&log), vec![(0, 0x90, 60, 100), (1, 0x90, 60, 100)]);
}

/// A velocity split: soft plays one layer, hard the other.
#[test]
fn velocity_ranges_split_soft_from_hard() {
    let log = Log::default();
    let mut h = host(&log, 2);
    set(&mut h, 0, Field::VelHigh, 89);
    set(&mut h, 1, Field::VelLow, 90);
    play(&mut h, &[note(0x90, 60, 40), note(0x90, 62, 120)]);
    assert_eq!(notes(&log), vec![(0, 0x90, 60, 40), (1, 0x90, 62, 120)]);
}

/// The release reaches the note the press sent, even after the zone and
/// the shift have moved under the held key.
#[test]
fn a_release_finds_its_note_after_the_zone_moves() {
    let log = Log::default();
    let mut h = host(&log, 1);
    set(&mut h, 0, Field::Shift, 7);
    play(&mut h, &[note(0x90, 60, 100)]);
    set(&mut h, 0, Field::Shift, -12);
    set(&mut h, 0, Field::High, 10);
    play(&mut h, &[note(0x80, 60, 0)]);
    assert_eq!(notes(&log), vec![(0, 0x90, 67, 100), (0, 0x80, 67, 0)]);
}

/// A shift that pushes a key off the end of the keyboard drops it rather
/// than folding it somewhere else.
#[test]
fn a_note_shifted_past_the_ends_is_dropped() {
    let log = Log::default();
    let mut h = host(&log, 1);
    set(&mut h, 0, Field::Shift, 48);
    play(&mut h, &[note(0x90, 100, 100), note(0x90, 79, 100)]);
    assert_eq!(notes(&log), vec![(0, 0x90, 127, 100)]);
}

/// A muted layer hears no new notes and makes no sound.
#[test]
fn a_muted_layer_is_silent() {
    let log = Log::default();
    let mut h = host(&log, 1);
    set(&mut h, 0, Field::Mute, 1);
    assert_eq!(play(&mut h, &[note(0x90, 60, 100)]), 0.0);
    assert!(notes(&log).is_empty());
}

/// The pedal reaches only the layers that take it.
#[test]
fn the_pedal_reaches_only_layers_that_take_it() {
    let log = Log::default();
    let mut h = host(&log, 2);
    set(&mut h, 1, Field::Pedal, 0);
    play(&mut h, &[note(0xB0, 64, 127)]);
    let pedal: Vec<_> = log.lock().unwrap().iter().filter(|e| e.1 == 0xB0 && e.2 == 64).copied().collect();
    assert_eq!(pedal, vec![(0, 0xB0, 64, 127)]);
}

/// A switch keeps the held key on the old patch until it is let go, and
/// the next key plays the new patch — the MainStage and Nord way.
#[test]
fn a_switch_lets_held_notes_ring_on_the_old_patch() {
    let old_log = Log::default();
    let new_log = Log::default();
    let mut h = host(&old_log, 1);
    assert!(play(&mut h, &[note(0x90, 60, 100)]) > 0.0);
    let gone = h.set_sampler_child(Some(patch(&new_log, 1, &[0.5])));
    assert!(gone.is_none(), "nothing was two patches back");
    // Old still sounds; a new key plays the new patch on top.
    let both = play(&mut h, &[note(0x90, 64, 100)]);
    assert!((both - 0.75).abs() < 1e-6, "{both}");
    play(&mut h, &[note(0x80, 60, 0)]);
    assert_eq!(notes(&old_log), vec![(0, 0x90, 60, 100), (0, 0x80, 60, 0)]);
    let new_notes = notes(&new_log);
    assert_eq!(new_notes, vec![(0, 0x90, 64, 100)]);
    // A third patch hands back the first, to be freed by the caller.
    assert!(h.set_sampler_child(Some(patch(&Log::default(), 1, &[]))).is_some());
}

/// A new patch is told the wheel and bend as last played, so nothing
/// jumps on a switch.
#[test]
fn a_new_patch_hears_the_wheel_where_it_was() {
    let log = Log::default();
    let new_log = Log::default();
    let mut h = host(&log, 1);
    play(&mut h, &[note(0xB0, 1, 99), note(0xE0, 0, 80)]);
    h.set_sampler_child(Some(patch(&new_log, 1, &[])));
    play(&mut h, &[]);
    let got = new_log.lock().unwrap().clone();
    assert!(got.contains(&(0, 0xB0, 1, 99)), "{got:?}");
    assert!(got.contains(&(0, 0xE0, 0, 80)), "{got:?}");
}

/// Level and pan: a layer turned down 6 dB plays at half.
#[test]
fn a_layer_level_scales_its_sound() {
    let log = Log::default();
    let mut h = host(&log, 1);
    set(&mut h, 0, Field::Db, -6);
    play(&mut h, &[note(0x90, 60, 100)]);
    let level = play(&mut h, &[]);
    assert!((level - 0.25 * 10f32.powf(-0.3)).abs() < 1e-4, "{level}");
}

/// A hardware layer's notes are listed with its route, and the layer
/// makes no sound of its own.
#[test]
fn a_hardware_layer_lists_its_notes_with_its_route() {
    let route = MidiRoute { port: 2, channel: 5, latency_us: 0 };
    let mut set = LayerSet::new(vec![LayerSpec { plugin: None, panel: Vec::new(), route: Some(route) }]);
    set.init(48_000.0, BLOCK);
    let mut h = DreamHost::new(Some(Box::new(set)));
    h.init(48_000.0, BLOCK);
    assert_eq!(play(&mut h, &[note(0x90, 60, 100)]), 0.0);
    let routed = h.routed_midi();
    assert_eq!(routed.len(), 1);
    assert_eq!(routed[0].route, route);
    assert_eq!((routed[0].event.status, routed[0].event.data1), (0x90, 60));
}

/// Real-time: a block of notes on a two-layer patch of real synths, a
/// switch and the block after it, never reach the allocator.
#[test]
fn playing_and_switching_never_allocate() {
    let real = |rate| -> Box<dyn Plugin> {
        let specs = vec![
            LayerSpec { plugin: Some(Box::new(phosphor_dsp::juno::Juno60Synth::new())), panel: Vec::new(), route: None },
            LayerSpec { plugin: Some(Box::new(phosphor_dsp::dx7::Dx7Synth::new())), panel: Vec::new(), route: None },
        ];
        let mut set = LayerSet::new(specs);
        set.init(rate, BLOCK);
        Box::new(set)
    };
    let mut h = DreamHost::new(Some(real(48_000.0)));
    h.init(48_000.0, BLOCK);
    let next = real(48_000.0);
    let chord = [note(0x90, 48, 100), note(0x90, 60, 100), note(0x90, 64, 100)];
    play(&mut h, &[]);
    let mut gone = None;
    let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    let allocations = [
        crate::alloc_count::allocations_during(|| h.process(&[], &mut [&mut l, &mut r], &chord)),
        crate::alloc_count::allocations_during(|| gone = Some(h.set_sampler_child(Some(next)))),
        crate::alloc_count::allocations_during(|| h.process(&[], &mut [&mut l, &mut r], &[note(0x90, 67, 100)])),
        crate::alloc_count::allocations_during(|| h.process(&[], &mut [&mut l, &mut r], &[note(0x80, 48, 0)])),
    ];
    assert_eq!(allocations, [0; 4]);
    drop(gone);
}

/// Four layers waiting on a key cost almost nothing: an idle layer is not
/// run, and wakes on its next note.
#[test]
fn an_idle_layer_wakes_on_its_next_note() {
    let log = Log::default();
    let mut h = host(&log, 1);
    for _ in 0..40 {
        play(&mut h, &[]);
    }
    assert!(play(&mut h, &[note(0x90, 60, 100)]) > 0.0);
}
