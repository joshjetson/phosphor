//! A layer's hold, its own effects and its own sends, played out on the
//! probes `tests` writes its events down with.

use phosphor_plugin::sends::SendFeeds;
use phosphor_plugin::{MidiEvent, Plugin};

use super::tests::{host, note, notes, patch, play, Log, BLOCK};
use super::*;
use crate::fx::{Effect, FxContext, FxParamInfo};

fn hold_on(host: &mut DreamHost, layer: usize, on: bool) {
    host.set_parameter(super::hold(layer), if on { 1.0 } else { 0.0 });
}

/// The Kronos way: a chord let go keeps sounding; the next chord, played
/// with every key up, replaces it; a key added while one is down adds.
#[test]
fn a_held_layer_keeps_its_chord_until_the_next() {
    let log = Log::default();
    let mut h = host(&log, 1);
    hold_on(&mut h, 0, true);
    play(&mut h, &[note(0x90, 60, 100), note(0x90, 64, 100)]);
    play(&mut h, &[note(0x80, 60, 0), note(0x80, 64, 0)]);
    assert_eq!(notes(&log), vec![(0, 0x90, 60, 100), (0, 0x90, 64, 100)], "the keys let go ended the held notes");
    // A new chord: the old one lets go first.
    play(&mut h, &[note(0x90, 62, 90)]);
    assert_eq!(notes(&log), vec![(0, 0x80, 60, 0), (0, 0x80, 64, 0), (0, 0x90, 62, 90)]);
    // A key added while 62 is down joins it.
    play(&mut h, &[note(0x90, 65, 90)]);
    assert_eq!(notes(&log), vec![(0, 0x90, 65, 90)]);
    // Hold off: what it latched lets go at the next block, a key still
    // down keeps sounding until it is let go.
    play(&mut h, &[note(0x80, 65, 0)]);
    assert!(notes(&log).is_empty());
    hold_on(&mut h, 0, false);
    play(&mut h, &[]);
    assert_eq!(notes(&log), vec![(0, 0x80, 65, 0)]);
    play(&mut h, &[note(0x80, 62, 0)]);
    assert_eq!(notes(&log), vec![(0, 0x80, 62, 0)]);
}

/// Only the held layer holds: the other, on the same keys, plays as
/// ever; and the pedal means nothing to the held one.
#[test]
fn the_other_layer_and_the_pedal() {
    let log = Log::default();
    let mut h = host(&log, 2);
    hold_on(&mut h, 1, true);
    play(&mut h, &[note(0xB0, 64, 127), note(0x90, 60, 100)]);
    play(&mut h, &[note(0x80, 60, 0)]);
    let pedal: Vec<_> = log.lock().unwrap().iter().filter(|e| e.1 & 0xF0 == 0xB0).map(|e| e.0).collect();
    assert_eq!(pedal, vec![0], "the pedal reached the held layer");
    assert_eq!(notes(&log), vec![(0, 0x90, 60, 100), (1, 0x90, 60, 100), (0, 0x80, 60, 0)]);
}

/// All notes off — a stop, a panic — lets go of everything held.
#[test]
fn all_notes_off_ends_a_hold() {
    let log = Log::default();
    let mut h = host(&log, 1);
    hold_on(&mut h, 0, true);
    play(&mut h, &[note(0x90, 60, 100), note(0x80, 60, 0)]);
    let _ = notes(&log);
    log.lock().unwrap().clear();
    play(&mut h, &[note(0xB0, 123, 0)]);
    assert!(log.lock().unwrap().contains(&(0, 0xB0, 123, 0)), "all notes off did not reach the held layer");
    // And the next chord is a fresh one, nothing let go twice.
    play(&mut h, &[note(0x90, 62, 100)]);
    assert_eq!(notes(&log), vec![(0, 0x90, 62, 100)]);
}

/// The song stopping lets go of a hold, as all notes off does; a key
/// still down rings on.
#[test]
fn a_stop_ends_a_hold() {
    let log = Log::default();
    let mut h = host(&log, 1);
    hold_on(&mut h, 0, true);
    let rolling = phosphor_plugin::TransportInfo { playing: true, ..Default::default() };
    h.transport(&rolling);
    play(&mut h, &[note(0x90, 60, 100), note(0x90, 64, 100), note(0x80, 60, 0)]);
    let _ = notes(&log);
    h.transport(&rolling);
    play(&mut h, &[]);
    assert!(notes(&log).is_empty(), "a hold let go while the song played");
    h.transport(&phosphor_plugin::TransportInfo::default());
    play(&mut h, &[]);
    assert_eq!(notes(&log), vec![(0, 0x80, 60, 0)]);
}

/// A patch switched away from lets go of what its held layer latched —
/// nothing would be left to end it — while a key still down rings on.
#[test]
fn a_switch_lets_the_held_chord_go() {
    let (old_log, new_log) = (Log::default(), Log::default());
    let mut h = host(&old_log, 1);
    hold_on(&mut h, 0, true);
    play(&mut h, &[note(0x90, 60, 100), note(0x90, 64, 100), note(0x80, 60, 0)]);
    let _ = notes(&old_log);
    assert!(h.set_sampler_child(Some(patch(&new_log, 1, &[]))).is_none());
    play(&mut h, &[]);
    assert_eq!(notes(&old_log), vec![(0, 0x80, 60, 0)], "the latched note was not let go");
    play(&mut h, &[note(0x80, 64, 0)]);
    assert_eq!(notes(&old_log), vec![(0, 0x80, 64, 0)]);
    assert!(notes(&new_log).is_empty());
}

/// An effect that multiplies by a constant, so a test can hear it.
struct Times(f32);

impl Effect for Times {
    fn name(&self) -> &'static str {
        "times"
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _: &FxContext<'_>) {
        left.iter_mut().chain(right.iter_mut()).for_each(|s| *s *= self.0);
    }
    fn reset(&mut self) {}
    fn parameter_count(&self) -> usize {
        1
    }
    fn parameter_info(&self, _: usize) -> Option<FxParamInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        self.0
    }
    fn set_parameter(&mut self, _: usize, value: f32) {
        self.0 = value;
    }
}

/// A one-layer patch on `plugin`, its effects `effects`.
fn with_effects(plugin: Box<dyn Plugin + Send>, effects: Vec<(Box<dyn Effect>, bool)>) -> DreamHost {
    let spec = LayerSpec { plugin: Some(plugin), effects, ..LayerSpec::default() };
    let mut set = LayerSet::new(vec![spec]);
    set.init(48_000.0, BLOCK);
    let mut h = DreamHost::new(Some(Box::new(set)));
    h.init(48_000.0, BLOCK);
    h
}

/// A layer's own effects run on its sound, in order, a bypassed one
/// leaving it as it was; a knob turned reaches the effect.
#[test]
fn a_layer_plays_through_its_own_effects() {
    let probe = Box::new(super::tests::Probe::new(0, Log::default(), 0.25));
    let mut h = with_effects(probe, vec![(Box::new(Times(2.0)), false), (Box::new(Times(10.0)), true)]);
    let out = play(&mut h, &[note(0x90, 60, 100)]);
    assert!((out - 0.5).abs() < 1e-6, "{out}");
    h.set_part_effect_param(0, 0, 0, 3.0);
    let out = play(&mut h, &[]);
    assert!((out - 0.75).abs() < 1e-6, "{out}");
}

/// A layer's send: its sound after its level, into the return it names,
/// at the send's level, and nothing into any other.
#[test]
fn a_layer_sends_after_its_level() {
    let log = Log::default();
    let mut h = host(&log, 2);
    h.set_parameter(super::send(1, 3), 0.5);
    super::tests::set(&mut h, 1, Field::Db, -6);
    play(&mut h, &[note(0x90, 60, 100)]);
    play(&mut h, &[]);
    let feeds: &SendFeeds = h.send_feeds().expect("the layer sent nothing");
    assert_eq!(feeds.fed(), 1 << 3);
    let level = 10f32.powf(-6.0 / 20.0) * crate::fx::pan_gains(0.0).0;
    let (left, _) = feeds.feed(3).unwrap();
    assert!((left[BLOCK - 1] - 0.25 * level * 0.5).abs() < 1e-6, "{}", left[BLOCK - 1]);
    // Sent nowhere: no feeds at all.
    h.set_parameter(super::send(1, 3), 0.0);
    play(&mut h, &[]);
    play(&mut h, &[]);
    assert!(h.send_feeds().is_none());
}

/// Real time: holding, effects and sends add nothing the allocator sees.
#[test]
fn holds_effects_and_sends_never_allocate() {
    let juno = Box::new(phosphor_dsp::juno::Juno60Synth::new());
    let mut h = with_effects(juno, vec![(Box::new(Times(2.0)), false)]);
    hold_on(&mut h, 0, true);
    h.set_parameter(super::send(0, 1), 0.7);
    play(&mut h, &[]);
    let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    let chord: [MidiEvent; 2] = [note(0x90, 60, 100), note(0x90, 64, 100)];
    let allocations = [
        crate::alloc_count::allocations_during(|| h.process(&[], &mut [&mut l, &mut r], &chord)),
        crate::alloc_count::allocations_during(|| h.process(&[], &mut [&mut l, &mut r], &[note(0x80, 60, 0)])),
        crate::alloc_count::allocations_during(|| h.process(&[], &mut [&mut l, &mut r], &[note(0x90, 67, 100)])),
        crate::alloc_count::allocations_during(|| hold_on(&mut h, 0, false)),
        crate::alloc_count::allocations_during(|| h.process(&[], &mut [&mut l, &mut r], &[])),
    ];
    assert_eq!(allocations, [0; 5]);
}
