//! Where an effect type becomes an effect.
//!
//! One registry, because there were about to be three: a menu selection has
//! to build one, a session load has to build one from a name on disk, and a
//! new session's send buses have to be built with one already in them. Three
//! lists of effects is one list that eventually forgets an effect.
//!
//! **Every one in the menu is registered**, and the rule that got them here
//! stays: [`build`] answers `None` for anything this build cannot actually
//! make, and the caller says so out loud rather than adding a slot that does
//! nothing. That is the whole of what "the menu does not lie" costs, and the
//! day another effect is added it is what will keep the menu honest again.

pub mod channel_eq;
pub mod compressor;
pub mod delay;
pub mod eq;
pub mod factory;
pub mod filter;
pub mod gate;
pub mod limiter;
pub mod limiter_aim;
#[cfg(test)]
mod limiter_aim_tests;
pub mod pitch;
#[cfg(test)]
mod pitch_retime_tests;
pub mod reverb;
pub mod saturator;
pub mod tape;
pub mod time_processor;
pub mod trail;
pub mod tune;
pub mod utility;
pub mod vintage_sampler;
pub mod vocoder;

pub use compressor::Compressor;
pub use delay::Delay;
pub use eq::Eq;
pub use filter::Filter;
pub use gate::Gate;
pub use limiter::Limiter;
pub use pitch::PitchShifter;
pub use reverb::Reverb;
pub use saturator::Saturator;
pub use tape::Tape;
pub use time_processor::TimeProcessor;
pub use tune::Tune;
pub use utility::Utility;
pub use vintage_sampler::VintageSampler;
pub use vocoder::Vocoder;
/// The closed-form curve, for a UI that has an effect's parameters and needs
/// to draw what they mean.
///
/// Re-exported here so that a front end reaches for one door — the same one
/// it built the effect through — rather than for the DSP crate directly. The
/// vector these take is the one [`params_of`] returns, in the units the
/// insert layer's parameters are in.
pub use phosphor_dsp::fx::eq::{eq_from_natural_params, eq_response_db};

use phosphor_core::fx::{Effect, Gain, ReturnSlot};

use crate::state::{FxInstance, FxType};

/// Why `fx_type` cannot go on `track`, in words — or `None` when it can.
/// Asked by every road an effect reaches a strip by: the menu, a paste of
/// one, a paste of a chain. A hardware synth's track takes no audio
/// effect, its sound never coming in; a vocoder goes only where a voice
/// can reach it.
#[must_use]
pub fn refused_on(track: &crate::state::TrackState, fx_type: FxType) -> Option<&'static str> {
    if track.external_out().is_some() {
        return Some(crate::midi_out::NO_AUDIO);
    }
    vocoder::refused_on(track, fx_type)
}

/// The controls a new effect of `fx_type` starts at on a track of `kind`,
/// beyond its defaults: a vocoder's voice and carrier (see
/// [`vocoder::roles_for`]), Tune's range (see [`tune::range_for`]).
#[must_use]
pub fn starts_for(fx_type: FxType, kind: phosphor_core::project::TrackKind) -> Vec<(usize, f32)> {
    match fx_type {
        FxType::Vocoder => vocoder::roles_for(kind),
        FxType::Tune => tune::range_for(kind),
        _ => Vec::new(),
    }
}

/// The effect behind a menu entry, or `None` if this build cannot make one.
///
/// The landing point for each built-in, and every one is here. The
/// `Option` stays because it is what the menu, the session loader and the bus
/// bootstrap all check before they promise a player something: an effect that
/// is registered here works everywhere, and one that is not is refused
/// everywhere rather than half-added.
#[must_use]
pub fn build(fx_type: FxType) -> Option<Box<dyn Effect>> {
    match fx_type {
        FxType::Eq => Some(Box::new(Eq::new())),
        FxType::Compressor => Some(Box::new(Compressor::new())),
        FxType::Reverb => Some(Box::new(Reverb::new())),
        FxType::Delay => Some(Box::new(Delay::new())),
        FxType::Tape => Some(Box::new(Tape::new())),
        FxType::VintageSampler => Some(Box::new(VintageSampler::new())),
        FxType::TimeProcessor => Some(Box::new(TimeProcessor::new())),
        FxType::PitchShifter => Some(Box::new(PitchShifter::new())),
        FxType::Limiter => Some(Box::new(Limiter::new())),
        FxType::Vocoder => Some(Box::new(Vocoder::new())),
        FxType::Filter => Some(Box::new(Filter::new())),
        FxType::Saturator => Some(Box::new(Saturator::new())),
        FxType::Gate => Some(Box::new(Gate::new())),
        FxType::Utility => Some(Box::new(Utility::new())),
        FxType::Tune => Some(Box::new(Tune::new())),
        // Not one of this build's: a plugin is made from its saved state by
        // `crate::plugins::build`, never from its type alone.
        FxType::Plugin(_) => None,
    }
}

/// The whole parameter vector a character names, for a front end that is
/// recalling one.
///
/// Re-exported through this door rather than reached for in the DSP crate
/// directly, for the same reason the EQ's closed-form curve is: a caller
/// builds an effect through this module and should read what it means through
/// the same one.
///
/// **Recalling a character is the front end's job and not the effect's.**
/// [`phosphor_dsp::fx::compressor::Compressor::set_param_natural`] writes one
/// control and never eleven, so a session load cannot depend on the order the
/// controls happen to be written in — and the front end, which has to update
/// its own mirror anyway, writes all twelve.
pub use phosphor_dsp::fx::compressor::{
    character_params, matches_character, CHARACTERS, CHARACTER_COUNT,
};

/// The effect a session file names, or `None` if this build has no such
/// effect.
///
/// A session that names an effect this build does not have loses that slot
/// and says so — it does not lose the rest of the chain, and it does not
/// silently substitute something else.
///
/// The trim is here and not in [`build`] on purpose: it is not in the menu,
/// but a session that has one — a test, a hand-written file, a chain saved by
/// a build where it was — still loads.
#[must_use]
pub fn build_by_name(name: &str) -> Option<Box<dyn Effect>> {
    if name == Gain::NAME {
        return Some(Box::new(Gain::new()));
    }
    FxType::from_key(name).and_then(build)
}

/// What control `index` of a built-in effect is — its name, its unit, its
/// travel — read from the effect's own table, without building one. `None`
/// past the end, and for a plugin, whose controls are its layout's.
///
/// The one copy of the table-to-info mapping: each effect's own
/// `parameter_info` answers through here.
#[must_use]
pub fn param_info(fx_type: FxType, index: usize) -> Option<phosphor_core::fx::FxParamInfo> {
    macro_rules! info {
        ($table:path) => {
            $table(index).map(|p| phosphor_core::fx::FxParamInfo {
                name: p.name,
                unit: p.unit,
                min: p.min,
                max: p.max,
                default: p.default,
            })
        };
    }
    match fx_type {
        FxType::Eq => info!(phosphor_dsp::fx::eq::natural_param),
        FxType::Compressor => info!(phosphor_dsp::fx::compressor::natural_param),
        FxType::Reverb => info!(phosphor_dsp::fx::reverb::natural_param),
        FxType::Delay => info!(phosphor_dsp::fx::delay::natural_param),
        FxType::Tape => info!(phosphor_dsp::fx::tape::natural_param),
        FxType::VintageSampler => info!(phosphor_dsp::fx::vintage_sampler::natural_param),
        FxType::TimeProcessor => info!(phosphor_dsp::fx::time_processor::natural_param),
        FxType::PitchShifter => info!(phosphor_dsp::fx::pitch::natural_param),
        FxType::Limiter => info!(phosphor_dsp::fx::limiter::natural_param),
        FxType::Vocoder => info!(phosphor_dsp::fx::vocoder::natural_param),
        FxType::Filter => info!(phosphor_dsp::fx::filter::natural_param),
        FxType::Saturator => info!(phosphor_dsp::fx::saturator::natural_param),
        FxType::Gate => info!(phosphor_dsp::fx::gate::natural_param),
        FxType::Utility => info!(phosphor_dsp::fx::utility::natural_param),
        FxType::Tune => info!(phosphor_dsp::fx::tune::natural_param),
        FxType::Plugin(_) => None,
    }
}

/// Samples of delay a built-in effect at `params` adds at `sample_rate`,
/// worked out from its settings without building one — so the mixer's
/// delay compensation can be planned on the screen's thread, from the
/// mirror, as a plugin's is from its own report. Zero for every built-in
/// but the pitch shifter, Tune, the limiter, a gate looking ahead and the
/// two whose oversampling holds the sound back a fraction of a millisecond
/// — the saturator and the vintage sampler — and for a plugin, whose delay
/// is its own report (see [`crate::plugins::latency`]). Each pins this to
/// what the effect reports in its own test.
#[must_use]
pub fn latency_of(fx_type: FxType, params: &[f32], sample_rate: u32) -> usize {
    match fx_type {
        FxType::PitchShifter => phosphor_dsp::fx::pitch::latency(params, f64::from(sample_rate)),
        FxType::Tune => phosphor_dsp::fx::tune::latency(params, f64::from(sample_rate)),
        FxType::Gate => phosphor_dsp::fx::gate::latency(params, f64::from(sample_rate)),
        fixed => reach_of(fixed, sample_rate),
    }
}

/// The most delay a built-in effect can take on by turning its controls,
/// at `sample_rate`: for the pitch shifter, its slowest mode's; for Tune,
/// its lowest range's; for the gate, its longest lookahead; for the rest,
/// the one delay each always has, which is none for most.
#[must_use]
pub fn reach_of(fx_type: FxType, sample_rate: u32) -> usize {
    match fx_type {
        FxType::PitchShifter => phosphor_dsp::fx::pitch::most_latency(f64::from(sample_rate)),
        FxType::Tune => phosphor_dsp::fx::tune::most_latency(f64::from(sample_rate)),
        FxType::Limiter => phosphor_dsp::fx::limiter::latency(f64::from(sample_rate)),
        FxType::Gate => phosphor_dsp::fx::gate::most_latency(f64::from(sample_rate)),
        FxType::Saturator => phosphor_dsp::fx::saturator::LATENCY,
        FxType::VintageSampler => phosphor_dsp::fx::vintage_sampler::LATENCY,
        _ => 0,
    }
}

/// The most delay a loop takes an effect with: a circle has nothing to
/// hold the rest back by, and under a millisecond is closer than any ear
/// places a sound against the beat.
const LOOP_SLACK_SECONDS: f64 = 0.001;

/// Whether a loop refuses `fx_type` for its delay: one that can hold the
/// sound back past [`LOOP_SLACK_SECONDS`] would make the loop land late.
#[must_use]
pub fn too_late_for_a_loop(fx_type: FxType) -> bool {
    // At the lowest rate a song plays at, where a sample is longest.
    const RATE: u32 = 44_100;
    reach_of(fx_type, RATE) as f64 > LOOP_SLACK_SECONDS * f64::from(RATE)
}

/// Frames a built-in effect, its controls just turned to `params`, waits
/// before it crosses to its new delay — and so the frames the mix's lines
/// wait with it: a pitch shifter priming its clean mode.
#[must_use]
pub fn change_wait(fx_type: FxType, params: &[f32], sample_rate: u32) -> usize {
    match fx_type {
        FxType::PitchShifter => phosphor_dsp::fx::pitch::change_wait(params, f64::from(sample_rate)),
        _ => 0,
    }
}

/// Whether a built-in effect delays its sound at any setting — the ones
/// [`latency_of`] can answer more than zero for.
#[must_use]
pub fn delays(fx_type: FxType) -> bool {
    matches!(fx_type, FxType::PitchShifter | FxType::Tune | FxType::Limiter | FxType::Gate | FxType::Saturator | FxType::VintageSampler)
}

/// Whether this build can actually make one of these.
#[must_use]
pub fn is_built(fx_type: FxType) -> bool {
    build(fx_type).is_some()
}

/// An effect's controls at their defaults, in the effect's own units.
///
/// Read from the effect itself rather than from a table here, so a control
/// whose default moves cannot leave a stale copy behind in the UI.
#[must_use]
pub fn default_params(fx_type: FxType) -> Vec<f32> {
    let Some(effect) = build(fx_type) else {
        return Vec::new();
    };
    params_of(effect.as_ref())
}

/// Every control of an effect, in order.
#[must_use]
pub fn params_of(effect: &dyn Effect) -> Vec<f32> {
    (0..effect.parameter_count())
        .map(|i| effect.get_parameter(i))
        .collect()
}

/// Where a newly added effect goes in a chain that already has slots in it.
///
/// The canonical order is `EQ → comp → vintage sampler → tape → time
/// processor → pitch shifter → delay → reverb → plugins → limiter`, and an
/// effect is *inserted at* its place in it rather than
/// appended. What is already in
/// the chain never moves: a player who put the delay before the compressor
/// meant it, and an editor that quietly re-sorts their chain is an editor
/// they cannot trust with the next one.
#[must_use]
pub fn insert_position(chain: &[FxInstance], fx_type: FxType) -> usize {
    let rank = fx_type.canonical_rank();
    chain
        .iter()
        .position(|slot| slot.fx_type.canonical_rank() > rank)
        .unwrap_or(chain.len())
}

/// What a new session's send buses start with.
///
/// **Send A opens with the plate reverb and Send B with the synced delay,
/// both at 100% wet.** A new session is then one keystroke away from two
/// audible sends — turn either one up on any track — rather than a routing
/// exercise, and the strips label the buses `rvb` and `dly` because that is
/// what a player calls them.
///
/// The delay arrives as it ships: synced on, a dotted eighth, 30% feedback,
/// loop filters at 200 Hz and 6 kHz. Those are the settings that make a send
/// delay sit *behind* the source rather than beside it, and they are the
/// difference between the send being used and being turned off again.
///
/// **The wet/dry override is the point of this function.** Every time-based
/// effect ships with an insert default — 25% for the reverb, 22% for the
/// delay — because that is what it should sound like when it is dropped
/// straight onto a track. On a bus the dry path arrives by another route, so
/// anything less than 100% wet is the send-made-it-phasey trap: the same
/// signal, twice, a few milliseconds apart.
#[must_use]
pub fn bus_default_chain(slot: ReturnSlot) -> Vec<FxInstance> {
    let wanted = match slot.index() {
        0 => FxType::Reverb,
        1 => FxType::Delay,
        // A return the player adds opens empty: they choose what is in it.
        _ => return Vec::new(),
    };
    if !is_built(wanted) {
        return Vec::new();
    }
    let mut params = default_params(wanted);
    all_wet(wanted, &mut params);
    vec![FxInstance::new(wanted, params)]
}

/// An effect's controls set 100% wet, for a place the dry signal reaches
/// by another road: a return. Answers the control it set, if the effect
/// has a wet/dry at all, so the caller can set the live effect's too.
///
/// One rule for a return's defaults and for every effect added to a return
/// later: a reverb added at its 25% insert default is the send-made-it-
/// phasey trap, the same signal twice a few milliseconds apart.
pub fn all_wet(fx_type: FxType, params: &mut [f32]) -> Option<usize> {
    let index = wet_dry_index(fx_type)?;
    *params.get_mut(index)? = 100.0;
    Some(index)
}

/// Which of an effect's controls is its wet/dry, when it has one.
///
/// A short list rather than a convention on the trait: an effect's parameter
/// *names* are its own business, and the alternative — searching for a
/// control called "mix" — would silently pick up a compressor's parallel-blend
/// knob the day one is added and set it to 100% on a bus, which is a very
/// different instruction.
#[must_use]
pub fn wet_dry_index(fx_type: FxType) -> Option<usize> {
    match fx_type {
        FxType::Reverb => Some(phosphor_dsp::fx::reverb::PARAM_MIX),
        FxType::Delay => Some(phosphor_dsp::fx::delay::PARAM_MIX),
        FxType::Tape => Some(phosphor_dsp::fx::tape::PARAM_MIX),
        FxType::VintageSampler => Some(phosphor_dsp::fx::vintage_sampler::PARAM_MIX),
        FxType::TimeProcessor => Some(phosphor_dsp::fx::time_processor::PARAM_MIX),
        FxType::PitchShifter => Some(phosphor_dsp::fx::pitch::PARAM_MIX),
        FxType::Vocoder => Some(phosphor_dsp::fx::vocoder::PARAM_MIX),
        FxType::Filter => Some(phosphor_dsp::fx::filter::PARAM_MIX),
        FxType::Saturator => Some(phosphor_dsp::fx::saturator::PARAM_MIX),
        FxType::Tune => Some(phosphor_dsp::fx::tune::PARAM_MIX),
        FxType::Eq | FxType::Compressor | FxType::Limiter | FxType::Gate | FxType::Utility | FxType::Plugin(_) => None,
    }
}

/// What a return is called on the track strip, `letter` the one it wears.
///
/// The first effect in it, when it has one — `rvb`, `dly` — because "the
/// reverb" is what the player calls that return, and `snd a` is what a
/// routing matrix calls it. An empty return is `ret` and its letter, worked
/// out as it is drawn: the letter is the return's place, and moves when one
/// before it is deleted.
#[must_use]
pub fn bus_label(chain: &[FxInstance], letter: char) -> std::borrow::Cow<'static, str> {
    match chain.first() {
        Some(first) => first.fx_type.short(),
        None => format!("ret {}", letter.to_ascii_lowercase()).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built effect survives being built twice, with the same controls.
    #[test]
    fn a_built_effect_reports_the_registrys_own_defaults() {
        for &fx_type in FxType::ALL {
            let effect = build(fx_type).expect("built");
            assert_eq!(effect.name(), fx_type.key());
            assert_eq!(params_of(effect.as_ref()), default_params(fx_type));
            assert_eq!(build_by_name(&fx_type.key()).map(|e| e.name()), Some(&*fx_type.key()));
        }
    }

    /// The menu offers the real effects and no more: the gate and the
    /// limiter that once sat in it unbuilt are both real ones now. The
    /// newest are last, so the ones a hand already knows stay where they
    /// were.
    #[test]
    fn the_menu_is_the_real_effects() {
        let labels: Vec<String> = FxType::ALL.iter().map(|f| f.label().into_owned()).collect();
        assert_eq!(
            labels,
            [
                "eq",
                "comp",
                "tape",
                "delay",
                "reverb",
                "vintage sampler 1",
                "time processor 1",
                "pitch shifter 1",
                "limiter",
                "vocoder",
                "filter",
                "saturator",
                "gate",
                "utility",
                "tune",
            ]
        );
        // The trim is real, and deliberately not in the menu.
        assert!(build_by_name(Gain::NAME).is_some());
        assert!(!labels.iter().any(|l| l == Gain::NAME));
    }

    /// Every menu entry has a stable on-disk name, and every name comes back
    /// to the entry it was written from.
    #[test]
    fn names_round_trip() {
        for &fx_type in FxType::ALL {
            let key = fx_type.key();
            assert_eq!(FxType::from_key(&key), Some(fx_type), "key {key}");
            assert!(!fx_type.short().is_empty());
        }
        assert_eq!(FxType::from_key("noise-gate-9"), None);
    }

    /// An effect this build cannot make answers `None` rather than a slot
    /// that does nothing.
    #[test]
    fn an_unbuilt_effect_is_refused_rather_than_faked() {
        for &fx_type in FxType::ALL {
            assert_eq!(build(fx_type).is_some(), is_built(fx_type));
        }
        assert!(build_by_name("nothing-like-this").is_none());
    }

    /// Adding an effect drops it at its canonical place among the slots that
    /// are there — and moves none of them.
    #[test]
    fn a_new_effect_lands_in_canonical_order() {
        let chain = vec![
            FxInstance::new(FxType::Compressor, vec![]),
            FxInstance::new(FxType::Reverb, vec![]),
        ];
        assert_eq!(insert_position(&chain, FxType::Eq), 0, "EQ goes first");
        assert_eq!(insert_position(&chain, FxType::Tape), 1, "tape after the comp");
        assert_eq!(insert_position(&chain, FxType::Delay), 1, "delay before the reverb");
        assert_eq!(insert_position(&chain, FxType::Reverb), 2, "a second reverb goes last");
        assert_eq!(insert_position(&[], FxType::Delay), 0);
        // The sampler colours the source: after the dynamics, before the tape.
        let taped = vec![
            FxInstance::new(FxType::Compressor, vec![]),
            FxInstance::new(FxType::Tape, vec![]),
        ];
        assert_eq!(insert_position(&taped, FxType::VintageSampler), 1, "between comp and tape");
        // Modulation after the colour, before time and space.
        let spaced = vec![
            FxInstance::new(FxType::Tape, vec![]),
            FxInstance::new(FxType::Delay, vec![]),
        ];
        assert_eq!(insert_position(&spaced, FxType::TimeProcessor), 1, "between tape and delay");
        // Pitch after the modulation, before the echoes.
        let modulated = vec![
            FxInstance::new(FxType::TimeProcessor, vec![]),
            FxInstance::new(FxType::Delay, vec![]),
        ];
        assert_eq!(insert_position(&modulated, FxType::PitchShifter), 1, "between time processor and delay");
        // The limiter is the last thing on a chain, after any plugin.
        let finished = vec![
            FxInstance::new(FxType::Reverb, vec![]),
            FxInstance::new(FxType::Plugin(crate::plugins::intern(crate::plugins::Origin::Unknown("test-chain-kazoo".into()))), vec![]),
        ];
        assert_eq!(insert_position(&finished, FxType::Limiter), 2, "the limiter goes last");
        assert_eq!(insert_position(&[FxInstance::new(FxType::Limiter, vec![])], FxType::Reverb), 0, "before a limiter");
    }

    /// Only the pitch shifter, Tune, the limiter, the gate, the saturator
    /// and the vintage sampler can delay their sound; every other built-in
    /// plans as zero, whatever its settings. The gate's lookahead starts
    /// off, so a new gate plans none. A loop refuses the four that can be
    /// late by more than a millisecond and takes the two that never are.
    #[test]
    fn only_the_effects_that_delay_have_a_latency() {
        let delaying = |t: FxType| matches!(t, FxType::PitchShifter | FxType::Tune | FxType::Limiter | FxType::Gate | FxType::Saturator | FxType::VintageSampler);
        for &fx_type in FxType::ALL {
            let late = latency_of(fx_type, &default_params(fx_type), 48_000);
            assert_eq!(late > 0, delays(fx_type) && fx_type != FxType::Gate, "{fx_type:?} plans {late}");
            assert_eq!(delays(fx_type), delaying(fx_type));
            assert_eq!(reach_of(fx_type, 48_000) > 0, delays(fx_type));
            assert_eq!(too_late_for_a_loop(fx_type), matches!(fx_type, FxType::PitchShifter | FxType::Tune | FxType::Limiter | FxType::Gate), "{fx_type:?}");
            if !delays(fx_type) {
                assert_eq!(build(fx_type).unwrap().latency(), 0, "{fx_type:?} reports a delay");
            }
        }
    }

    /// A chain the player arranged out of canonical order stays that way: the
    /// new effect still lands at the first slot that ranks above it, and
    /// nothing that is already there moves.
    #[test]
    fn an_out_of_order_chain_is_not_re_sorted() {
        let chain = vec![
            FxInstance::new(FxType::Reverb, vec![]),
            FxInstance::new(FxType::Eq, vec![]),
        ];
        // The first slot ranking above a compressor is the reverb, at zero.
        assert_eq!(insert_position(&chain, FxType::Compressor), 0);
        // ...and the caller inserting there leaves the player's own order
        // intact behind it.
        let mut after = chain.clone();
        after.insert(0, FxInstance::new(FxType::Compressor, vec![]));
        assert_eq!(after[1].fx_type, FxType::Reverb);
        assert_eq!(after[2].fx_type, FxType::Eq);
    }

    /// The buses are labelled by what is in them, and both of them now have
    /// something in them.
    #[test]
    fn the_buses_are_labelled_by_what_is_in_them() {
        let send_a = bus_default_chain(ReturnSlot::at(0));
        assert_eq!(send_a.len(), 1);
        assert_eq!(send_a[0].fx_type, FxType::Reverb);
        assert_eq!(bus_label(&send_a, 'A'), "rvb");

        let send_b = bus_default_chain(ReturnSlot::at(1));
        assert_eq!(send_b.len(), 1);
        assert_eq!(send_b[0].fx_type, FxType::Delay);
        assert_eq!(bus_label(&send_b, 'B'), "dly");

        // An emptied return goes back to its letter; one the player adds
        // opens empty.
        assert_eq!(bus_label(&[], 'A'), "ret a");
        assert_eq!(bus_label(&[], 'B'), "ret b");
        assert!(bus_default_chain(ReturnSlot::at(2)).is_empty());
    }

    /// **Send B opens with the delay, synced, fully wet.**
    ///
    /// The bootstrap the strip reads `dly` from, checked control by control
    /// against the delay's own factory settings so that a default which moves
    /// cannot leave a stale copy in the bus.
    #[test]
    fn the_send_b_delay_is_synced_and_fully_wet() {
        use phosphor_dsp::fx::delay::{
            SYNC_DEFAULT, SYNC_LABELS, PARAM_DIVISION, PARAM_FEEDBACK, PARAM_HIGH_CUT_HZ,
            PARAM_LOW_CUT_HZ, PARAM_MIX, PARAM_ROUTING, PARAM_SYNC,
        };

        let bus = bus_default_chain(ReturnSlot::at(1));
        let params = &bus[0].params;
        assert_eq!(params.len(), phosphor_dsp::fx::delay::PARAM_COUNT);
        assert!(!bus[0].bypass, "the shipped delay arrived bypassed");
        assert_eq!(params[PARAM_MIX], 100.0, "a send bus must be fully wet");
        assert_eq!(params[PARAM_SYNC], 1.0, "the send delay is not synced");
        assert_eq!(params[PARAM_DIVISION], SYNC_DEFAULT as f32);
        assert_eq!(SYNC_LABELS[SYNC_DEFAULT], "1/8D");
        assert_eq!(params[PARAM_FEEDBACK], 30.0);
        assert_eq!(params[PARAM_LOW_CUT_HZ], 200.0, "the loop filters ship on");
        assert_eq!(params[PARAM_HIGH_CUT_HZ], 6_000.0);
        assert_eq!(params[PARAM_ROUTING], 0.0, "ping-pong ships off");

        // ...and nothing else about it moved off the insert default.
        let insert = default_params(FxType::Delay);
        assert_eq!(insert[PARAM_MIX], 22.0, "an insert delay ships at 22% wet");
        for (index, (a, b)) in insert.iter().zip(params).enumerate() {
            if index != PARAM_MIX {
                assert_eq!(a, b, "index {index} differs between insert and bus");
            }
        }
    }

    /// **A send bus is 100% wet, and an insert is not.**
    ///
    /// The dry signal reaches the master by its own path, so a bus that
    /// passed any of it would be sending the same signal twice a few
    /// milliseconds apart — which is the phasey-send trap, and it is the
    /// reason a player who tries a send once never tries it again.
    #[test]
    fn the_send_bus_reverb_is_fully_wet_and_the_insert_default_is_not() {
        let mix = wet_dry_index(FxType::Reverb).expect("the reverb has a wet/dry");
        let insert = default_params(FxType::Reverb);
        assert_eq!(insert[mix], 25.0, "an insert reverb ships at 25% wet");

        let bus = bus_default_chain(ReturnSlot::at(0));
        assert_eq!(bus[0].params[mix], 100.0, "a bus reverb ships fully wet");
        // ...and nothing else about it moved.
        for (index, (a, b)) in insert.iter().zip(&bus[0].params).enumerate() {
            if index != mix {
                assert_eq!(a, b, "index {index} differs between insert and bus");
            }
        }
        assert!(!bus[0].bypass, "the bus reverb ships in the signal path");

        // An effect with no wet/dry is not given one.
        assert_eq!(wet_dry_index(FxType::Eq), None);
    }
}
