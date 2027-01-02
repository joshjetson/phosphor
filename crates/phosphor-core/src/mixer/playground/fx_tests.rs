//! A circle's own effects through the whole mixer: what a deck and the cue
//! play through, a knob and a bypass reaching the chain playing, two decks
//! each on their own chain, a change of shape, the tails a stop and a
//! switch leave ringing, and the audio path never allocating or freeing.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::*;
use super::tests::{audio, gate_track, steady, track_source, Rig, BAR, BAR_FRAMES, RATE};
use super::*;
use crate::fx::{db_to_gain, Effect, FxChain, FxParamInfo, Gain};

/// A chain of `effects`, built and started as the screen builds one.
fn chain_of(effects: Vec<Box<dyn Effect>>) -> FxChain {
    let mut chain = FxChain::new(RATE);
    for mut effect in effects {
        effect.init(f64::from(RATE), 1024);
        let _ = chain.insert(chain.len(), effect);
    }
    chain
}

fn gain(db: f32) -> FxChain {
    chain_of(vec![Box::new(Gain::at(db))])
}

fn fx(rig: &Rig, command: LoopFx) {
    rig.tx.send(MixerCommand::LoopFx(command)).unwrap();
}

fn stage(rig: &Rig, player: PlayerId, slot: u16, chain: FxChain) {
    fx(rig, LoopFx::Stage { player, slot, chain });
}

fn launch(rig: &Rig, player: PlayerId, source: Source) {
    rig.send(PlaygroundCommand::Launch { player, source });
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

/// A feedback echo of one sample: `y = x + y·0.99`, so its tail falls by a
/// hundredth a sample once the input stops — a reverb's tail, small enough
/// to reason about, and long enough to outlast a loop's few-millisecond
/// fade.
struct Echo([f32; 2]);

impl Effect for Echo {
    fn name(&self) -> &'static str {
        "echo"
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _: &FxContext<'_>) {
        for (side, buf) in [left, right].into_iter().enumerate() {
            for s in buf.iter_mut() {
                self.0[side] = *s + self.0[side] * 0.99;
                *s = self.0[side];
            }
        }
    }
    fn reset(&mut self) {
        self.0 = [0.0; 2];
    }
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<FxParamInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
}

fn echo() -> FxChain {
    chain_of(vec![Box::new(Echo([0.0; 2]))])
}

/// A circle with a gain on it plays through it on its deck: the main is
/// the dry loop times the gain, from the first frame.
#[test]
fn a_deck_plays_its_circle_through_the_circles_chain() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut dry = Rig::new(120.0);
    launch(&dry, PlayerId::A, audio(0, &pcm, BAR));
    dry.run(4_096, 256);
    let mut wet = Rig::new(120.0);
    stage(&wet, PlayerId::A, 0, gain(-6.0));
    launch(&wet, PlayerId::A, audio(0, &pcm, BAR));
    wet.run(4_096, 256);
    let g = db_to_gain(-6.0);
    assert!(dry.main[100] > 0.4, "the loop did not play");
    assert!(dry.main.iter().zip(&wet.main).all(|(d, w)| close(d * g, *w)), "the chain was not what the deck played through");
}

/// A song track's circle: its chain comes after the track's own, so a gain
/// on the circle sounds as the same gain on the track.
#[test]
fn a_song_tracks_circle_chain_sounds_as_the_same_effect_on_the_track() {
    let mut on_track = Rig::new(120.0);
    let _ = gate_track(&mut on_track);
    let effect = Box::new(Gain::at(-6.0));
    on_track.tx.send(MixerCommand::AddFx { target: FxTarget::Track(7), slot: 0, effect }).unwrap();
    launch(&on_track, PlayerId::A, track_source(3));
    on_track.run(BAR_FRAMES, 512);
    let mut on_circle = Rig::new(120.0);
    let _ = gate_track(&mut on_circle);
    stage(&on_circle, PlayerId::A, 3, gain(-6.0));
    launch(&on_circle, PlayerId::A, track_source(3));
    on_circle.run(BAR_FRAMES, 512);
    assert!(on_track.main.iter().any(|&s| s != 0.0), "the track did not play");
    assert!(on_track.main.iter().zip(&on_circle.main).all(|(a, b)| close(*a, *b)));
}

/// A knob turned while the circle plays reaches the chain it plays
/// through; a knob on another circle does not.
#[test]
fn a_knob_turned_reaches_the_chain_playing() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut rig = Rig::new(120.0);
    stage(&rig, PlayerId::A, 0, gain(0.0));
    launch(&rig, PlayerId::A, audio(0, &pcm, BAR));
    rig.run(2_048, 256);
    fx(&rig, LoopFx::Param { slot: 9, fx: 0, param: 0, value: -12.0 });
    rig.run(2_048, 256);
    assert!(close(rig.main[4_000], 0.5), "another circle's knob moved this one");
    fx(&rig, LoopFx::Param { slot: 0, fx: 0, param: 0, value: -6.0 });
    rig.run(2_048, 256);
    assert!(close(rig.main[6_000], 0.5 * db_to_gain(-6.0)));
}

/// The bypass crossfades the effect out, and back in.
#[test]
fn a_bypassed_effect_is_out_of_the_circles_sound() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut rig = Rig::new(120.0);
    stage(&rig, PlayerId::A, 0, gain(-6.0));
    launch(&rig, PlayerId::A, audio(0, &pcm, BAR));
    rig.run(2_048, 256);
    fx(&rig, LoopFx::Bypass { slot: 0, fx: 0, bypass: true });
    rig.run(4_096, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5), "bypassed, the loop is dry");
    fx(&rig, LoopFx::Bypass { slot: 0, fx: 0, bypass: false });
    rig.run(4_096, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5 * db_to_gain(-6.0)));
}

/// Two decks, two circles, two chains: each deck plays through its own,
/// and a knob on one leaves the other alone.
#[test]
fn two_decks_play_through_two_chains() {
    let (a, b) = (steady(BAR_FRAMES, 0.5), steady(BAR_FRAMES, 0.5));
    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    stage(&rig, PlayerId::A, 0, gain(-6.0));
    launch(&rig, PlayerId::A, audio(0, &a, BAR));
    stage(&rig, PlayerId::B, 1, gain(-12.0));
    launch(&rig, PlayerId::B, audio(1, &b, BAR));
    rig.run(2_048, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5 * db_to_gain(-6.0)), "deck A alone at the fader's A end");
    rig.send(PlaygroundCommand::Crossfader(1.0));
    rig.run(2_048, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5 * db_to_gain(-12.0)), "deck B alone at its end");
    fx(&rig, LoopFx::Param { slot: 0, fx: 0, param: 0, value: 0.0 });
    rig.run(2_048, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5 * db_to_gain(-12.0)), "A's knob moved B");
}

/// The cue's preview plays the circle through its chain too: what is in
/// the headphones is what the deck will play.
#[test]
fn the_cue_hears_the_circles_effects() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    stage(&rig, PlayerId::Preview, 0, gain(-6.0));
    launch(&rig, PlayerId::Preview, audio(0, &pcm, BAR));
    rig.run(4_096, 256);
    assert!(close(*rig.cue.last().unwrap(), 0.5 * db_to_gain(-6.0)));
    assert!(rig.main.iter().all(|&s| s == 0.0), "the preview reached the main");
}

/// A chain staged and not launched with at once goes: the next launch
/// plays dry, as does a launch of another circle than the one staged.
#[test]
fn a_chain_goes_only_with_the_launch_it_was_staged_for() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    stage(&rig, PlayerId::A, 0, gain(-6.0));
    rig.send(PlaygroundCommand::Crossfader(0.0));
    launch(&rig, PlayerId::A, audio(0, &pcm, BAR));
    rig.run(2_048, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5), "a chain outlived the command after it");
    stage(&rig, PlayerId::A, 5, gain(-6.0));
    launch(&rig, PlayerId::A, audio(1, &pcm, BAR));
    rig.run(2_048, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5), "another circle's chain was played");
}

/// A change of shape while the circle plays: the fresh chain takes over;
/// with none for the deck, it plays dry.
#[test]
fn a_fresh_chain_takes_over_the_circle_playing() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut rig = Rig::new(120.0);
    stage(&rig, PlayerId::A, 0, gain(-6.0));
    launch(&rig, PlayerId::A, audio(0, &pcm, BAR));
    rig.run(2_048, 256);
    let mut chains: Holders = Default::default();
    chains[holder(PlayerId::A, false)] = Some(gain(-12.0));
    fx(&rig, LoopFx::Replace { slot: 0, chains });
    rig.run(2_048, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5 * db_to_gain(-12.0)));
    fx(&rig, LoopFx::Replace { slot: 0, chains: Default::default() });
    rig.run(2_048, 256);
    assert!(close(*rig.main.last().unwrap(), 0.5));
}

/// The first frame from `at` on where `samples` is silent.
fn silent_from(samples: &[f32], at: usize) -> usize {
    at + samples[at..].iter().position(|&s| s == 0.0).expect("it never fell silent")
}

/// A stop lets the chain's tail ring out past the loop's own fade, and the
/// chain rests, sent back to be dropped, once it has been quiet a while.
#[test]
fn a_stopped_decks_tail_rings_out_and_then_rests() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let (retire_tx, retired) = crossbeam_channel::bounded(16);
    let mut runs = Vec::new();
    for wet in [false, true] {
        let mut rig = Rig::new(120.0);
        rig.mixer.retire_into(retire_tx.clone());
        rig.send(PlaygroundCommand::Quantum(Quantum::None));
        if wet {
            stage(&rig, PlayerId::A, 0, echo());
        }
        launch(&rig, PlayerId::A, audio(0, &pcm, BAR));
        rig.run(4_096, 256);
        rig.send(PlaygroundCommand::Stop { player: PlayerId::A });
        rig.run(4_096, 256);
        runs.push(rig);
    }
    let gone = silent_from(&runs[0].main, 4_096);
    assert!(runs[1].main[gone + 2] > 1e-3, "the tail stopped with the loop");
    // Other things come home too — the map a song's setup replaced — so
    // only a chain says it went early.
    assert!(!retired.try_iter().any(|r| matches!(r, Retired::Chain(_))), "the chain went while it rang");
    let rig = &mut runs[1];
    rig.run((super::fx::REST_SECONDS * f64::from(RATE)) as usize + 4_096, 1024);
    assert!(rig.main[rig.main.len() - 1_024..].iter().all(|&s| s == 0.0));
    assert!(retired.try_iter().any(|r| matches!(r, Retired::Chain(_))), "a rested chain was kept");
}

/// A driver handing a block past the maximum it promised: a chain's tail
/// still rings through it rather than taking the audio thread down.
#[test]
fn a_block_past_the_drivers_maximum_still_rings() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    stage(&rig, PlayerId::A, 0, echo());
    launch(&rig, PlayerId::A, audio(0, &pcm, BAR));
    rig.run(4_096, 256);
    rig.send(PlaygroundCommand::Stop { player: PlayerId::A });
    // The rig's mixer was promised 1024 frames a block at most.
    rig.run(4_096, 4_096);
    assert!(rig.main[4_096 + 1_000] > 1e-3, "the tail did not ring through the oversized block");
}

/// The cue's tail after a stop rings in the headphones alone: the main
/// stays silent all the while.
#[test]
fn a_stopped_previews_tail_rings_on_the_cue_alone() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut rig = Rig::new(120.0);
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    stage(&rig, PlayerId::Preview, 0, echo());
    launch(&rig, PlayerId::Preview, audio(0, &pcm, BAR));
    rig.run(4_096, 256);
    rig.send(PlaygroundCommand::Stop { player: PlayerId::Preview });
    rig.run(4_096, 256);
    assert!(rig.cue[4_096 + 1_000] > 1e-3, "the cue's tail was cut");
    assert!(rig.main.iter().all(|&s| s == 0.0), "the preview's tail reached the main");
}

/// A switch to another circle lets the one left ring out beside it.
#[test]
fn a_switch_lets_the_circle_left_ring_out() {
    let (loud, silence) = (steady(BAR_FRAMES, 0.5), steady(BAR_FRAMES, 0.0));
    let mut runs = Vec::new();
    for wet in [false, true] {
        let mut rig = Rig::new(120.0);
        rig.send(PlaygroundCommand::Quantum(Quantum::None));
        if wet {
            stage(&rig, PlayerId::A, 0, echo());
        }
        launch(&rig, PlayerId::A, audio(0, &loud, BAR));
        rig.run(4_096, 256);
        launch(&rig, PlayerId::A, audio(1, &silence, BAR));
        rig.run(4_096, 256);
        assert_eq!(rig.mixer.playground_meter().view(PlayerId::A).slot, Some(1));
        runs.push(rig);
    }
    let gone = silent_from(&runs[0].main, 4_096);
    assert!(runs[1].main[gone + 2] > 1e-3, "the tail was cut at the switch");
}

/// An effect that counts its own drops.
struct Probe(Arc<AtomicUsize>);

impl Drop for Probe {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl Effect for Probe {
    fn name(&self) -> &'static str {
        "probe"
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &mut [f32], _: &mut [f32], _: &FxContext<'_>) {}
    fn reset(&mut self) {}
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<FxParamInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
}

/// Chains staged, launched, swapped, turned and let go of while the decks
/// play: the audio thread never reaches the allocator, and never drops a
/// chain — every one it is done with comes back down the retire channel.
#[test]
fn a_chain_swap_never_allocates_or_frees_on_the_audio_thread() {
    let mut rig = Rig::new(120.0);
    let (retire_tx, retired) = crossbeam_channel::bounded(64);
    rig.mixer.retire_into(retire_tx);
    let drops = Arc::new(AtomicUsize::new(0));
    let probe = || chain_of(vec![Box::new(Probe(Arc::clone(&drops))), Box::new(Gain::at(-3.0))]);
    let pcm = steady(BAR_FRAMES, 0.3);
    rig.send(PlaygroundCommand::Quantum(Quantum::None));
    stage(&rig, PlayerId::A, 0, probe());
    launch(&rig, PlayerId::A, audio(0, &pcm, BAR));
    let mut out = vec![0.0f32; 512 * 2];
    let mut cue = vec![0.0f32; 512 * 2];
    for _ in 0..4 {
        rig.mixer.process(&mut out, &[], &rig.transport);
    }
    // A switch to another circle with its chain, a fresh shape for it, a
    // knob, a bypass, the preview on the first, and a stop of the deck.
    stage(&rig, PlayerId::A, 1, probe());
    launch(&rig, PlayerId::A, audio(1, &pcm, BAR));
    let mut chains: Holders = Default::default();
    chains[holder(PlayerId::A, false)] = Some(probe());
    chains[holder(PlayerId::B, false)] = Some(probe());
    fx(&rig, LoopFx::Replace { slot: 1, chains });
    fx(&rig, LoopFx::Param { slot: 1, fx: 1, param: 0, value: -9.0 });
    fx(&rig, LoopFx::Bypass { slot: 1, fx: 1, bypass: true });
    stage(&rig, PlayerId::Preview, 0, probe());
    launch(&rig, PlayerId::Preview, audio(0, &pcm, BAR));
    let before = drops.load(Ordering::SeqCst);
    let allocations = crate::alloc_count::allocations_during(|| {
        for _ in 0..400 {
            rig.mixer.process(&mut out, &[], &rig.transport);
            rig.mixer.cue_into(&mut cue);
        }
    });
    assert_eq!(allocations, 0, "a circle's chain reached the allocator");
    assert_eq!(drops.load(Ordering::SeqCst), before, "a chain was dropped on the audio thread");
    let back: Vec<Retired> = retired.try_iter().collect();
    let chains = back.iter().filter(|r| matches!(r, Retired::Chain(_))).count();
    assert!(chains >= 2, "the chains let go of did not come back: {chains}");
    drop(back);
    assert!(drops.load(Ordering::SeqCst) > before, "dropped where they were received");
}

/// The effect tap on a circle hears its chain on the deck playing it —
/// the gain's input and, six decibels down, its output — lent to that
/// chain a block at a time without the mix allocating, and goes home
/// when it is taken away.
#[test]
fn a_circles_tap_hears_its_chain_on_the_deck_playing_it() {
    let pcm = steady(BAR_FRAMES, 0.5);
    let mut rig = Rig::new(120.0);
    let (retire_tx, retired) = crossbeam_channel::bounded(64);
    rig.mixer.retire_into(retire_tx);
    stage(&rig, PlayerId::A, 0, gain(-6.0));
    launch(&rig, PlayerId::A, audio(0, &pcm, BAR));
    let (tap, mut reader, _keep) = crate::fx::tap::fx_tap(0, 16_384);
    rig.tx.send(MixerCommand::SetFxTap { at: crate::fx::tap::TapAt::Circle(0), tap: Some(tap) }).unwrap();
    rig.run(1_024, 256);
    let mut out = vec![0.0f32; 256 * 2];
    let allocations = crate::alloc_count::allocations_during(|| {
        for _ in 0..8 {
            rig.mixer.process(&mut out, &[], &rig.transport);
        }
    });
    assert_eq!(allocations, 0, "the circle's tap reached the allocator");
    let mut pre = vec![0.0; 8_192];
    let mut post = vec![0.0; 8_192];
    let (a, b) = (reader.pre.read(&mut pre), reader.post.read(&mut post));
    assert!(a > 1_000 && a == b, "{a} frames in, {b} out");
    let last = |v: &[f32], n: usize| v[(n - 1) * 2];
    assert!(last(&pre, a) > 0.4, "the tap did not hear the loop");
    assert!((last(&post, b) / last(&pre, a) - db_to_gain(-6.0)).abs() < 1e-3, "not the chain's -6 dB");
    rig.tx.send(MixerCommand::SetFxTap { at: crate::fx::tap::TapAt::Circle(0), tap: None }).unwrap();
    rig.run(256, 256);
    assert!(retired.try_iter().any(|r| matches!(r, Retired::FxTap(_))), "the tap did not go home");
}
