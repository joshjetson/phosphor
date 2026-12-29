//! A circle's own effects, the screen-free half: what a launch stages, a
//! change of shape sending every holder a fresh chain, the session and the
//! clipboard carrying the chain, and an undo step putting it back.

use phosphor_core::mixer::playground::{holder, LoopFx, PlayerId, PlaygroundCommand};
use phosphor_core::mixer::MixerCommand;

use super::super::tests::{map, read_slot, tracks};
use super::super::{PlaygroundState, Song};
use crate::engine_build::Commands;
use crate::state::FxType;

fn stages(out: &Commands) -> Vec<(PlayerId, u16, usize)> {
    out.iter()
        .filter_map(|c| match c {
            MixerCommand::LoopFx(LoopFx::Stage { player, slot, chain }) => Some((*player, *slot, chain.len())),
            _ => None,
        })
        .collect()
}

/// A circle with no effects launches exactly as it always did; one with
/// effects stages its chain just before its launch, built with them.
#[test]
fn a_launch_stages_the_circles_chain_just_before_it() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut pg = PlaygroundState::default();
    let circle = read_slot(&mut pg);
    let mut out = Commands::new();
    pg.launch(circle, song, &mut out).unwrap();
    assert!(stages(&out).is_empty(), "a circle without effects sent a chain");
    assert_eq!(out.len(), 1);

    let mut out = Commands::new();
    assert_eq!(pg.add_fx(circle, FxType::Reverb, &mut out), Ok(0));
    assert_eq!(pg.add_fx(circle, FxType::Eq, &mut out), Ok(0), "an eq goes in ahead of a reverb");
    let mut out = Commands::new();
    pg.cue_slot(circle, song, &mut out).unwrap();
    assert_eq!(stages(&out), [(PlayerId::Preview, pg.slots[circle].id, 2)]);
    assert!(matches!(out.last(), Some(MixerCommand::Playground(PlaygroundCommand::Launch { player: PlayerId::Preview, .. }))));
}

/// A change of shape on a circle that plays sends a fresh chain to each
/// player holding it, at its holder's places; knobs and bypasses go by
/// the circle.
#[test]
fn a_held_circles_new_shape_reaches_every_holder() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut pg = PlaygroundState::default();
    let circle = read_slot(&mut pg);
    let mut out = Commands::new();
    pg.add_fx(circle, FxType::Delay, &mut out).unwrap();
    assert!(out.is_empty(), "a circle nothing plays told the engine of its chain");
    pg.launch(circle, song, &mut out).unwrap();
    let mut out = Commands::new();
    pg.add_fx(circle, FxType::Eq, &mut out).unwrap();
    let Some(MixerCommand::LoopFx(LoopFx::Replace { slot, chains })) = out.first() else { panic!("no fresh chain") };
    assert_eq!(*slot, pg.slots[circle].id);
    for player in PlayerId::ALL {
        let held = player == PlayerId::A;
        assert_eq!(chains[holder(player, false)].as_ref().map(|c| c.len()), held.then_some(2), "{player:?}");
    }
    let mut out = Commands::new();
    pg.set_fx_param(circle, 1, 0, 1.0, &mut out);
    pg.set_fx_bypass(circle, 0, true, &mut out);
    assert!(matches!(out.as_slice(), [MixerCommand::LoopFx(LoopFx::Param { fx: 1, param: 0, .. }), MixerCommand::LoopFx(LoopFx::Bypass { fx: 0, bypass: true, .. })]));
    assert!(pg.slots[circle].fx[0].bypass && pg.slots[circle].fx[1].params[0] == 1.0, "the mirror did not move");
}

/// Only the built-in effects go on a loop, and no more than six.
#[test]
fn a_loop_takes_the_built_in_effects_and_six_at_most() {
    let mut pg = PlaygroundState::default();
    let circle = read_slot(&mut pg);
    let mut out = Commands::new();
    let plugin = FxType::Plugin(crate::plugins::intern(crate::plugins::Origin::Unknown("test-loop-fx-kazoo".into())));
    assert_eq!(pg.add_fx(circle, plugin, &mut out), Err(super::PLUGINS_REFUSED.to_string()));
    for _ in 0..phosphor_core::fx::MAX_FX_SLOTS {
        pg.add_fx(circle, FxType::Tape, &mut out).unwrap();
    }
    assert!(pg.add_fx(circle, FxType::Tape, &mut out).unwrap_err().contains("full"));
}

/// A vocoder on a loop sings the loop on its own robot: a loop has no
/// other track to key it, so a voice from the key would leave it dry for
/// good.
#[test]
fn a_loop_vocoder_sings_the_loop_on_its_robot() {
    use phosphor_dsp::fx::vocoder::{carrier_of, role_of, Carrier, Role};
    let mut pg = PlaygroundState::default();
    let circle = read_slot(&mut pg);
    let mut out = Commands::new();
    let at = pg.add_fx(circle, FxType::Vocoder, &mut out).unwrap();
    let params = &pg.slots[circle].fx[at].params;
    assert_eq!((role_of(params), carrier_of(params)), (Role::Track, Carrier::Robot));
}

/// The pitch shifter and the limiter delay their sound, and a circle has
/// nothing to hold the rest back by, so each is refused there with where to
/// put it instead.
#[test]
fn a_loop_refuses_the_effects_that_delay() {
    for fx_type in [FxType::PitchShifter, FxType::Limiter] {
        let mut pg = PlaygroundState::default();
        let circle = read_slot(&mut pg);
        let mut out = Commands::new();
        let refused = Err(super::latent_refused(fx_type));
        assert_eq!(pg.add_fx(circle, fx_type, &mut out), refused);
        let instance = crate::state::FxInstance::new(fx_type, crate::fx::default_params(fx_type));
        assert_eq!(pg.add_fx_instance(circle, instance, &mut out), refused, "a paste is refused too");
        assert!(pg.slots[circle].fx.is_empty() && out.is_empty());
    }
    assert_eq!(super::latent_refused(FxType::Limiter), "limiter goes on a track \u{b7} loops can't keep its delay");
    // A quarter of a millisecond is no delay against the beat: a loop
    // takes the saturator and the vintage sampler as it always took the
    // sampler.
    for fx_type in [FxType::Saturator, FxType::VintageSampler] {
        let mut pg = PlaygroundState::default();
        let circle = read_slot(&mut pg);
        assert!(pg.add_fx(circle, fx_type, &mut Commands::new()).is_ok(), "{fx_type:?}");
    }
}

/// `B`: the whole chain out, then back in.
#[test]
fn the_chain_bypass_takes_every_effect_out_and_back() {
    let mut pg = PlaygroundState::default();
    let circle = read_slot(&mut pg);
    let mut out = Commands::new();
    assert_eq!(pg.toggle_fx_bypass(circle, &mut out), None, "a circle without effects has nothing to bypass");
    pg.add_fx(circle, FxType::Eq, &mut out).unwrap();
    pg.add_fx(circle, FxType::Reverb, &mut out).unwrap();
    pg.set_fx_bypass(circle, 1, true, &mut out);
    assert_eq!(pg.toggle_fx_bypass(circle, &mut out), Some(true), "one in: all go out");
    assert!(pg.slots[circle].fx.iter().all(|f| f.bypass));
    assert_eq!(pg.toggle_fx_bypass(circle, &mut out), Some(false));
    assert!(pg.slots[circle].fx.iter().all(|f| !f.bypass));
}

/// The chain is saved with the song and comes back as it was; a song
/// whose circles have none writes none, as it always did.
#[test]
fn a_circles_chain_round_trips_through_a_session() {
    let mut pg = PlaygroundState::default();
    let plain = read_slot(&mut pg);
    let mut out = Commands::new();
    let saved = pg.to_session(|_| None).unwrap();
    let json = serde_json::to_string(&saved).unwrap();
    assert!(!json.contains("\"fx\""), "a circle without effects wrote them: {json}");
    let circle = read_slot(&mut pg);
    pg.add_fx(circle, FxType::Delay, &mut out).unwrap();
    pg.set_fx_param(circle, 0, 1, 0.5, &mut out);
    pg.set_fx_bypass(circle, 0, true, &mut out);
    let saved = pg.to_session(|_| None).unwrap();
    let mut back = PlaygroundState::default();
    back.restore(Some(&saved), (std::path::Path::new("/songs"), &[]), 120.0, &mut Commands::new());
    assert!(back.slots[plain].fx.is_empty());
    assert_eq!(back.slots[circle].fx, pg.slots[circle].fx);
}

/// A circle copied and pasted brings its chain; an undo step puts a
/// chain back, and tells the deck that plays it.
#[test]
fn copy_carries_the_chain_and_undo_puts_it_back() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut pg = PlaygroundState::default();
    let circle = read_slot(&mut pg);
    let mut out = Commands::new();
    pg.add_fx(circle, FxType::Compressor, &mut out).unwrap();
    let copied = pg.copy(circle).unwrap();
    let pasted = pg.paste(&copied, 1);
    assert_eq!(pg.slots[pasted].fx, pg.slots[circle].fx);
    assert_ne!(pg.slots[pasted].id, pg.slots[circle].id);

    pg.launch(circle, song, &mut out).unwrap();
    let before = pg.circles();
    pg.add_fx(circle, FxType::Reverb, &mut out).unwrap();
    assert!(!pg.circles().same_as(&before), "an effect added is no change to the circles");
    let mut out = Commands::new();
    pg.put_circles(&before, song, &mut out);
    assert_eq!(pg.slots[circle].fx.len(), 1);
    assert!(out.iter().any(|c| matches!(c, MixerCommand::LoopFx(LoopFx::Replace { chains, .. }) if chains[holder(PlayerId::A, false)].as_ref().is_some_and(|c| c.len() == 1))));
}
