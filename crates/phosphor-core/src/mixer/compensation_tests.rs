//! Delay compensation in the mix: a click through a late insert and a
//! click through nothing land on the same sample, and so do a bus's return
//! and the dry signal it was sent from.

use std::sync::Arc;

use super::compensation::{Compensation, DelayLine, Latencies, TrackLatency};
use super::*;
use crate::fx::{Effect, FxContext};

/// An instrument that clicks once, on its first sample.
struct Click(bool);

impl Plugin for Click {
    fn info(&self) -> phosphor_plugin::PluginInfo {
        phosphor_plugin::PluginInfo {
            name: "click".into(),
            version: String::new(),
            author: String::new(),
            category: phosphor_plugin::PluginCategory::Instrument,
        }
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &[&[f32]], outputs: &mut [&mut [f32]], _: &[MidiEvent]) {
        for out in outputs.iter_mut() {
            out.fill(0.0);
            if !self.0 {
                out[0] = 1.0;
            }
        }
        self.0 = true;
    }
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<phosphor_plugin::ParameterInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
}

/// An insert that delays by `n` frames and says so, as a hosted plugin
/// with latency does.
struct Late {
    line: compensation::DelayLine,
}

impl Late {
    fn new(n: usize) -> Self {
        Self { line: compensation::DelayLine::new(n) }
    }
}

impl Effect for Late {
    fn name(&self) -> &'static str {
        "late"
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _: &FxContext<'_>) {
        self.line.process(left, right);
    }
    fn reset(&mut self) {}
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<crate::fx::FxParamInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn latency(&self) -> usize {
        self.line.frames()
    }
}

/// The frames of `out`'s left channel that are not silent.
fn sounding(out: &[f32]) -> Vec<usize> {
    out.chunks(2).enumerate().filter(|(_, f)| f[0].abs() > 1e-6).map(|(i, _)| i).collect()
}

fn mix(plan: Option<Latencies>, send_through_late_bus: bool) -> Vec<usize> {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 44_100, 128);
    for id in 0..2 {
        let handle = Arc::new(TrackHandle::new(id, TrackKind::Instrument));
        // Track 1 is the one being played live in `played_live` runs.
        if id == 1 && PLAYED_LIVE.with(std::cell::Cell::get) {
            handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
            handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: id, instrument: Box::new(Click(false)) }).unwrap();
    }
    if send_through_late_bus {
        // Track 1 is heard direct and through a late bus as well. The
        // return is put in its slot first: an empty slot is no strip.
        let a = crate::fx::ReturnSlot::at(0);
        let handle = Arc::new(TrackHandle::new(usize::MAX, TrackKind::Return(a)));
        handle.config.set_volume(1.0);
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Return(a), handle }).unwrap();
        tx.send(MixerCommand::AddFx { target: FxTarget::Return(crate::fx::ReturnSlot::at(0)), slot: 0, effect: Box::new(Late::new(16)) }).unwrap();
        tx.send(MixerCommand::SetSendLevel { track_id: 1, send: crate::fx::ReturnSlot::at(0), gain: 1.0 }).unwrap();
    } else {
        tx.send(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Late::new(32)) }).unwrap();
    }
    if let Some(latencies) = plan {
        tx.send(MixerCommand::SetCompensation(Box::new(Compensation::plan(&latencies)))).unwrap();
    }
    mixer.apply_pending();
    let transport = Transport::new(120.0);
    if PLAYING_BACK.with(std::cell::Cell::get) {
        transport.play();
    }
    let mut out = vec![0.0f32; 128 * 2 * 2];
    let (first, second) = out.split_at_mut(256);
    mixer.process(first, &[], &transport);
    mixer.process(second, &[], &transport);
    sounding(&out)
}

thread_local! {
    /// Whether [`mix`] arms track 1 as the one the keyboard plays.
    static PLAYED_LIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether [`mix`] runs with the song playing back.
    static PLAYING_BACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While the song only plays back, the armed track the keyboard plays is
/// held back like every other: its keys and its clips reach one
/// instrument, and its clips have to stay in time wherever the cursor is.
#[test]
fn an_armed_track_is_held_back_while_the_song_plays_back() {
    PLAYED_LIVE.with(|p| p.set(true));
    PLAYING_BACK.with(|p| p.set(true));
    let latencies = Latencies {
        tracks: vec![TrackLatency { track_id: 0, frames: 32 }, TrackLatency { track_id: 1, frames: 0 }],
        ..Latencies::default()
    };
    let heard = mix(Some(latencies), false);
    PLAYED_LIVE.with(|p| p.set(false));
    PLAYING_BACK.with(|p| p.set(false));
    assert_eq!(heard, [32], "the armed track's clips played ahead of the mix");
}

/// A line passed by keeps taking the strip's sound, so when the strip is
/// held back again it gives out what the strip just played, not what it
/// held when it was last used.
#[test]
fn a_line_passed_by_keeps_up_with_its_strip() {
    let mut line = DelayLine::new(4);
    line.process(&mut [9.0; 4], &mut [9.0; 4]);
    line.feed(&[1.0, 2.0, 3.0, 4.0, 5.0], &[1.0, 2.0, 3.0, 4.0, 5.0]);
    let (mut left, mut right) = ([0.0f32; 4], [0.0f32; 4]);
    line.process(&mut left, &mut right);
    assert_eq!(left, [2.0, 3.0, 4.0, 5.0], "stale sound came out of the line");
    assert_eq!(right, left);
}

/// The track being played live is not held back: it is heard as it is
/// played, and only the rest of the mix waits.
#[test]
fn the_track_being_played_live_is_not_held_back() {
    PLAYED_LIVE.with(|p| p.set(true));
    let latencies = Latencies {
        tracks: vec![TrackLatency { track_id: 0, frames: 32 }, TrackLatency { track_id: 1, frames: 0 }],
        ..Latencies::default()
    };
    let heard = mix(Some(latencies), false);
    PLAYED_LIVE.with(|p| p.set(false));
    assert_eq!(heard, [0, 32], "the played track waited for the late one");
}

#[test]
fn a_late_track_and_a_prompt_one_land_together() {
    assert_eq!(mix(None, false), [0, 32], "uncompensated, the late insert's click comes after");
    let latencies = Latencies {
        tracks: vec![TrackLatency { track_id: 0, frames: 32 }, TrackLatency { track_id: 1, frames: 0 }],
        ..Latencies::default()
    };
    assert_eq!(mix(Some(latencies), false), [32], "compensated, both clicks on the same sample");
}

#[test]
fn a_late_bus_returns_with_the_dry_signal_it_was_sent() {
    assert_eq!(mix(None, true), [0, 16], "uncompensated, the bus's return comes after");
    let latencies = Latencies {
        tracks: vec![TrackLatency { track_id: 0, frames: 0 }, TrackLatency { track_id: 1, frames: 0 }],
        buses: super::compensation::two_returns(16, 0),
        master: 0,
        reach: 0,
        feeds: Vec::new(),
    };
    assert_eq!(mix(Some(latencies), true), [16], "compensated, the dry clicks wait for the return");
}
