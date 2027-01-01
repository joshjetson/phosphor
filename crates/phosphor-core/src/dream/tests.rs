//! The Dream Synth's routing, played out on probes that write down what
//! they are handed, and once on real synths for the sound.

use std::sync::{Arc, Mutex};

use phosphor_plugin::routed::MidiRoute;
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use super::*;

/// Every (status, note, velocity) a probe was handed, by layer.
pub(super) type Log = Arc<Mutex<Vec<(usize, u8, u8, u8)>>>;

/// An instrument that writes down its events and plays a constant while a
/// note is down, so a test can hear which layer sounds.
pub(super) struct Probe {
    layer: usize,
    log: Log,
    down: usize,
    level: f32,
}

impl Probe {
    /// Layer `layer`'s probe, writing into `log`, at `level` while a note
    /// is down.
    pub(super) fn new(layer: usize, log: Log, level: f32) -> Self {
        Self { layer, log, down: 0, level }
    }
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

pub(super) const BLOCK: usize = 64;

pub(super) fn patch(log: &Log, layers: usize, levels: &[f32]) -> Box<dyn Plugin> {
    let specs = (0..layers)
        .map(|layer| LayerSpec {
            plugin: Some(Box::new(Probe { layer, log: log.clone(), down: 0, level: levels.get(layer).copied().unwrap_or(0.25) })),
            ..LayerSpec::default()
        })
        .collect();
    let mut set = LayerSet::new(specs);
    set.init(48_000.0, BLOCK);
    Box::new(set)
}

pub(super) fn host(log: &Log, layers: usize) -> DreamHost {
    let mut host = DreamHost::new(Some(patch(log, layers, &[])));
    host.init(48_000.0, BLOCK);
    host
}

pub(super) fn set(host: &mut DreamHost, layer: usize, field: Field, value: i32) {
    host.set_parameter(index(layer, field), field.encode(value));
}

pub(super) fn note(status: u8, key: u8, velocity: u8) -> MidiEvent {
    MidiEvent { sample_offset: 0, status, data1: key, data2: velocity }
}

/// One block with `events`, answering the left channel's first sample.
pub(super) fn play(host: &mut DreamHost, events: &[MidiEvent]) -> f32 {
    let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    host.process(&[], &mut [&mut l, &mut r], events);
    l[BLOCK - 1]
}

pub(super) fn notes(log: &Log) -> Vec<(usize, u8, u8, u8)> {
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
    // Three patches ring out; the fourth switch hands one back, to be
    // freed by the caller.
    assert!(h.set_sampler_child(Some(patch(&Log::default(), 1, &[]))).is_none());
    assert!(h.set_sampler_child(Some(patch(&Log::default(), 1, &[]))).is_none());
    assert!(h.set_sampler_child(Some(patch(&Log::default(), 1, &[]))).is_some());
}

/// Stepping quickly through a set list while every patch still rings —
/// a key held on each — never cuts a tail: no sample jumps by more than
/// the fade's own step, and the oldest patch fades away rather than
/// stopping.
#[test]
fn quick_switches_never_cut_a_ringing_tail() {
    let log = Log::default();
    let mut h = DreamHost::new(Some(patch(&log, 1, &[0.2])));
    h.init(48_000.0, BLOCK);
    let mut out = Vec::new();
    let run = |h: &mut DreamHost, events: &[MidiEvent], out: &mut Vec<f32>| {
        let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
        h.process(&[], &mut [&mut l, &mut r], events);
        out.extend_from_slice(&l);
    };
    run(&mut h, &[note(0x90, 40, 100)], &mut out);
    for key in [50, 60, 70] {
        h.set_sampler_child(Some(patch(&log, 1, &[0.2])));
        run(&mut h, &[note(0x90, key, 100)], &mut out);
    }
    for _ in 0..60 {
        run(&mut h, &[], &mut out);
    }
    // Each new note steps up by one patch's level, which is a note being
    // played, not a cut; a cut would step down.
    let worst_fall = out.windows(2).map(|w| w[0] - w[1]).fold(0.0f32, f32::max);
    assert!(worst_fall < 0.01, "a tail was cut: a fall of {worst_fall}");
    let last = *out.last().unwrap();
    assert!((last - 0.6).abs() < 1e-4, "the oldest did not fade away, or another went with it: {last}");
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
    let mut set = LayerSet::new(vec![LayerSpec { route: Some(route), ..LayerSpec::default() }]);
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
            LayerSpec { plugin: Some(Box::new(phosphor_dsp::juno::Juno60Synth::new())), ..LayerSpec::default() },
            LayerSpec { plugin: Some(Box::new(phosphor_dsp::dx7::Dx7Synth::new())), ..LayerSpec::default() },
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

/// Four layers waiting on a key cost almost nothing: a layer quiet for a
/// second, holding nothing, is not run, and wakes on its next note.
#[test]
fn a_resting_layer_wakes_on_its_next_note() {
    let log = Log::default();
    let mut h = host(&log, 1);
    for _ in 0..(48_000 / BLOCK + 10) {
        play(&mut h, &[]);
    }
    log.lock().unwrap().clear();
    assert!(play(&mut h, &[note(0x90, 60, 100)]) > 0.0);
    assert_eq!(notes(&log), vec![(0, 0x90, 60, 100)]);
}

/// An instrument whose sound starts `delay` frames after its note — a
/// sample's lead-in, a pre-delay, a step list's first rest — and holds
/// while the key does.
struct Late {
    delay: usize,
    since: Option<usize>,
}

impl Plugin for Late {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "late".into(), version: String::new(), author: String::new(), category: PluginCategory::Instrument }
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &[&[f32]], outputs: &mut [&mut [f32]], events: &[MidiEvent]) {
        let n = outputs[0].len();
        let mut next = events.iter().peekable();
        for i in 0..n {
            while let Some(ev) = next.next_if(|e| e.sample_offset as usize == i) {
                self.since = (ev.status & 0xF0 == 0x90 && ev.data2 > 0).then_some(0);
            }
            let v = match self.since.as_mut() {
                Some(t) => {
                    *t += 1;
                    if *t > self.delay { 0.5 } else { 0.0 }
                }
                None => 0.0,
            };
            for out in outputs.iter_mut() {
                out[i] = v;
            }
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
    fn reset(&mut self) {
        self.since = None;
    }
}

/// Two seconds of a held note whose sound starts after one and a half,
/// at `block` frames a block, the note struck after `lead` frames of
/// silence long enough for the layer to rest first.
fn render_late(block: usize, lead: usize) -> Vec<f32> {
    let mut set = LayerSet::new(vec![LayerSpec { plugin: Some(Box::new(Late { delay: 72_000, since: None })), ..LayerSpec::default() }]);
    set.init(48_000.0, block);
    let mut h = DreamHost::new(Some(Box::new(set)));
    h.init(48_000.0, block);
    let total = lead + 96_000;
    let mut out = Vec::with_capacity(total);
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let mut at = 0;
    while at < total {
        let n = block.min(total - at);
        let events: Vec<MidiEvent> = (at..at + n)
            .filter(|&f| f == lead)
            .map(|f| MidiEvent { sample_offset: (f - at) as u32, status: 0x90, data1: 60, data2: 100 })
            .collect();
        h.process(&[], &mut [&mut l[..n], &mut r[..n]], &events);
        out.extend_from_slice(&l[..n]);
        at += n;
    }
    out
}

/// A held note whose sound starts late is heard — the layer is playing
/// while it holds a key, silent or not — and the same at 64 and at 512
/// frames a block, before a rest and after one.
#[test]
fn a_held_note_that_starts_late_is_heard_at_any_block_size() {
    for lead in [0, 60_000] {
        let small = render_late(64, lead);
        let large = render_late(512, lead);
        assert!(small[lead + 80_000] > 0.4, "the late sound was never heard (lead {lead})");
        assert_eq!(small, large, "64 and 512 frames a block differ (lead {lead})");
    }
}

/// A layer plays what its instrument plays on a track, to the bit: a
/// Wavetable — which adds its voices into what it is handed — alone at
/// full level in the centre, against the same synth given cleared buffers
/// every block, as a track gives them.
#[test]
fn a_wavetable_layer_plays_what_the_wavetable_plays_on_a_track() {
    use phosphor_dsp::wavetable::WavetableSynth;
    let mut set = LayerSet::new(vec![LayerSpec { plugin: Some(Box::new(WavetableSynth::new())), ..LayerSpec::default() }]);
    set.init(48_000.0, BLOCK);
    let mut alone = WavetableSynth::new();
    alone.init(48_000.0, BLOCK);
    alone.reset();
    let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    let mut loudest = 0.0f32;
    for block in 0..400 {
        let events: Vec<MidiEvent> = match block {
            10 => vec![note(0x90, 60, 100), note(0x90, 67, 90)],
            150 => vec![note(0x80, 60, 0), note(0x80, 67, 0)],
            _ => Vec::new(),
        };
        set.process(&[], &mut [&mut l, &mut r], &events);
        let (mut tl, mut tr) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
        alone.process(&[], &mut [&mut tl, &mut tr], &events);
        assert!(l == tl && r == tr, "block {block}: the layer differs from the synth on a track");
        loudest = tl.iter().chain(&tr).fold(loudest, |m, s| m.max(s.abs()));
    }
    assert!(loudest > 0.01, "the chord never sounded");
}
