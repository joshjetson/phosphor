use super::panel::{self, Row};
use super::session::{from_session, target_from_key, target_key, to_session, SessionLfo};
use super::*;
use crate::state::FxInstance;
use phosphor_core::fx::ReturnSlot;
use phosphor_core::project::TrackKind;

fn synth_track() -> TrackState {
    let mut track = TrackState::new("synth", 0, false, TrackKind::Instrument, Vec::new());
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    track
}

fn cutoff() -> Target {
    Target::Instrument(phosphor_dsp::synth::P_CUTOFF)
}

#[test]
fn eight_places_and_no_more_one_to_a_control() {
    let mut lfos = Lfos::default();
    for n in 0..MAX_LFOS {
        assert_eq!(lfos.add(Lfo::new(Target::Instrument(n), 1)), Some(n));
    }
    assert!(lfos.is_full());
    assert_eq!(lfos.add(Lfo::new(Target::Pan, 1)), None);
    assert_eq!(lfos.slot_of(Target::Instrument(3)), Some(3));
    assert!(lfos.remove(3).is_some());
    assert_eq!(lfos.add(Lfo::new(Target::Pan, 1)), Some(3), "a freed place is used again");
    assert_eq!(lfos.len(), MAX_LFOS);
}

#[test]
fn an_lfo_follows_its_effect_on_the_screen_as_in_the_engine() {
    let mut lfos = Lfos::default();
    let on = |slot| Target::Effect { slot, param: 1 };
    lfos.add(Lfo::new(on(1), 1));
    lfos.add(Lfo::new(Target::Pan, 1));
    lfos.follow(ChainEdit::Insert(0));
    assert_eq!(lfos.get(0).map(|l| l.target), Some(on(2)));
    lfos.follow(ChainEdit::Remove(2));
    assert_eq!(lfos.get(0), None, "its effect went, and so did it");
    assert_eq!(lfos.get(1).map(|l| l.target), Some(Target::Pan));
}

#[test]
fn a_knob_carries_one_and_a_switch_is_refused() {
    let mut track = synth_track();
    assert_eq!(taper(&track, cutoff()), Ok(Taper::Linear { min: 0.0, max: 1.0 }));
    assert_eq!(taper(&track, Target::Instrument(phosphor_dsp::synth::P_PATCH)), Err(Refusal::Switch));
    assert_eq!(taper(&track, Target::Instrument(10_000)), Err(Refusal::Switch), "no such control");

    let eq = FxInstance::new(FxType::Eq, crate::fx::default_params(FxType::Eq));
    let reverb = FxInstance::new(FxType::Reverb, crate::fx::default_params(FxType::Reverb));
    track.fx_chain = vec![eq, reverb];
    let fx = |slot, param| taper(&track, Target::Effect { slot, param });
    assert_eq!(fx(0, 0), Err(Refusal::Switch), "a band's type is a list");
    assert!(matches!(fx(0, 1), Ok(Taper::Log { .. })), "a frequency travels by ratio");
    assert!(matches!(fx(0, 2), Ok(Taper::Linear { .. })), "a gain travels evenly");
    assert!(matches!(fx(0, 3), Ok(Taper::Log { .. })), "Q travels by ratio");
    assert_eq!(fx(0, 4), Err(Refusal::Switch), "a slope is a list");
    assert_eq!(fx(1, phosphor_dsp::fx::reverb::PARAM_ALGORITHM), Err(Refusal::Switch));
    assert!(matches!(fx(1, phosphor_dsp::fx::reverb::PARAM_SIZE), Ok(Taper::Linear { .. })));
    assert!(matches!(fx(1, phosphor_dsp::fx::reverb::PARAM_DECAY_S), Ok(Taper::Log { .. })));
    assert_eq!(fx(5, 0), Err(Refusal::Switch), "no effect there");

    for strip in [Target::Volume, Target::Pan, Target::Send(ReturnSlot::at(0))] {
        assert!(taper(&track, strip).is_ok());
    }
    let bus = TrackState::new("rvb", 0, false, TrackKind::Return(ReturnSlot::at(0)), Vec::new());
    assert!(!takes_lfos(&bus));
    assert!(takes_lfos(&track));
}

#[test]
fn the_fader_swings_in_decibels_round_its_own_setting() {
    let track = synth_track();
    let taper = taper(&track, Target::Volume).unwrap();
    let at = taper.position(track.volume);
    assert!((taper.value(at) - track.volume).abs() < 1e-5, "the setting reads back");
    assert!((taper.value(1.0) - phosphor_core::project::TrackConfig::MAX_VOLUME).abs() < 1e-4, "the top is the fader's top");
}

#[test]
fn names_are_the_players_words() {
    let mut track = synth_track();
    assert_eq!(name(&track, cutoff()), "cutoff");
    track.fx_chain = vec![
        FxInstance::new(FxType::Eq, crate::fx::default_params(FxType::Eq)),
        FxInstance::new(FxType::Reverb, crate::fx::default_params(FxType::Reverb)),
    ];
    assert_eq!(name(&track, Target::Effect { slot: 0, param: 13 }), "eq 3freq");
    assert_eq!(name(&track, Target::Effect { slot: 1, param: phosphor_dsp::fx::reverb::PARAM_MIX }), "rvb mix");
    assert_eq!(name(&track, Target::Send(ReturnSlot::at(1))), "send b");
}

#[test]
fn every_target_survives_its_own_words() {
    let all = [
        Target::Instrument(31),
        Target::Effect { slot: 2, param: 11 },
        Target::Volume,
        Target::Pan,
        Target::Send(ReturnSlot::at(0)),
        Target::Send(ReturnSlot::at(1)),
    ];
    for target in all {
        assert_eq!(target_from_key(&target_key(target)), Some(target), "{}", target_key(target));
    }
    assert_eq!(target_key(Target::Pan), "mix/pan");
    for key in ["", "mix/fader", "fx/1", "instrument/x", "plugin/clap:x/1", "mix/pan/extra"] {
        assert_eq!(target_from_key(key), None, "{key}");
    }
}

#[test]
fn a_saved_song_holds_the_setting_not_the_swing() {
    let mut track = synth_track();
    track.synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.4;
    let lfo = Lfo { depth: -60, phase: 45, muted: true, sync: false, hz: 3.0, ..Lfo::new(cutoff(), 99) };
    track.lfos.add_place(Place::on(&track, lfo));
    track.lfos.add_place(Place::on(&track, Lfo::new(Target::Pan, 7)));
    let saved = to_session(&track);
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0].base, 0.4);
    assert_eq!(saved[0].target, "instrument/31");

    // A plugin's state read back mid-swing: the panel holds the swing, and
    // the song puts the setting back over it.
    let mut opened = synth_track();
    opened.synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.93;
    assert_eq!(from_session(&mut opened, &saved), 0);
    assert_eq!(opened.synth_params[phosphor_dsp::synth::P_CUTOFF], 0.4);
    assert_eq!(opened.lfos, track.lfos, "every setting of every LFO came back");
    assert_eq!(to_session(&opened), saved);
}

/// A plugin's own ids keep an LFO on its control when an update reorders
/// the panel, and an update that drops the control leaves the LFO waiting,
/// red, with nothing written anywhere.
#[test]
fn a_plugin_lfo_follows_its_control_by_the_plugins_own_id() {
    use crate::plugins::{intern, set_layout, Layout, Origin, Param};
    let plugin = intern(Origin::Unknown("test-lfo-reorder".into()));
    let param = |id: u32| Param { id, name: format!("c{id}"), min: 0.0, max: 1.0, default: 0.0, steps: 0, modulatable: false };
    set_layout(plugin, Layout::new(vec![param(10), param(20), param(30)]));
    let mut track = TrackState::new("plug", 0, false, TrackKind::Instrument, Vec::new());
    track.instrument_type = Some(InstrumentType::Plugin(plugin));
    track.synth_params = vec![0.1, 0.2, 0.3];
    track.lfos.add_place(Place::on(&track, Lfo::new(Target::Instrument(1), 1)));
    let saved = to_session(&track);
    assert_eq!(saved[0].param_id, Some(20));
    assert_eq!(saved[0].base, 0.2);

    // The update: the same controls in another order. The panel read back
    // from the plugin is in the new order, with c20 first.
    set_layout(plugin, Layout::new(vec![param(20), param(10), param(30)]));
    let mut opened = TrackState { synth_params: vec![0.9, 0.1, 0.3], ..track.clone() };
    opened.lfos = Lfos::default();
    assert_eq!(from_session(&mut opened, &saved), 0);
    assert_eq!(opened.lfos.get(0).map(|l| l.target), Some(Target::Instrument(0)), "the LFO stayed on c20");
    assert_eq!(opened.synth_params, vec![0.2, 0.1, 0.3], "the setting went onto c20, and nothing else moved");
    assert_eq!(spec(&opened, 0).map(|s| s.lfo.target), Some(Target::Instrument(0)));

    // Another update drops c20: the LFO waits, and writes nothing.
    set_layout(plugin, Layout::new(vec![param(10), param(30), param(40)]));
    let mut dropped = TrackState { synth_params: vec![0.5, 0.6, 0.7], ..track.clone() };
    dropped.lfos = Lfos::default();
    assert_eq!(from_session(&mut dropped, &saved), 0);
    assert_eq!(dropped.synth_params, vec![0.5, 0.6, 0.7], "a control the LFO is not on was written");
    assert!(spec(&dropped, 0).is_none(), "the LFO moved an unrelated control");
    assert!(!is_live(&dropped, 0));
    assert_eq!(to_session(&dropped)[0].param_id, Some(20), "the id is kept for the day it comes back");

    // An old file — no id — keeps its place, as it always did.
    let old = SessionLfo { param_id: None, ..saved[0].clone() };
    let mut legacy = TrackState { synth_params: vec![0.5, 0.6, 0.7], ..track.clone() };
    legacy.lfos = Lfos::default();
    from_session(&mut legacy, &[old]);
    assert_eq!(legacy.lfos.get(0).map(|l| l.target), Some(Target::Instrument(1)));
}

/// An LFO made on one instrument waits while the track plays another —
/// a sequencer's child swapped — rather than moving the new instrument's
/// control of the same number; swapping back brings it back.
#[test]
fn an_lfo_waits_while_its_instrument_is_swapped_out() {
    let mut track = synth_track();
    track.lfos.add_place(Place::on(&track, Lfo::new(cutoff(), 1)));
    assert!(spec(&track, 0).is_some());
    track.instrument_type = Some(InstrumentType::DX7);
    track.synth_params = crate::preset::defaults(InstrumentType::DX7);
    assert!(spec(&track, 0).is_none(), "the LFO moved the DX7's control 31");
    let saved = to_session(&track);
    assert_eq!(saved[0].instrument.as_deref(), Some("synth"), "{saved:?}");
    let mut opened = TrackState { lfos: Lfos::default(), ..track.clone() };
    from_session(&mut opened, &saved);
    assert!(spec(&opened, 0).is_none(), "an open forgot what the LFO was made on");
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    assert!(spec(&track, 0).is_some(), "swapping back did not bring it back");
}

/// An undo that takes an LFO off a control sets that control back to the
/// mirror's value, after whatever the engine let go of it at.
#[test]
fn a_control_an_undo_takes_the_lfo_off_is_set_to_the_mirror() {
    let mut track = synth_track();
    track.mixer_id = Some(2);
    track.synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.35;
    let mut before = Lfos::default();
    before.add(Lfo::new(cutoff(), 1));
    let mut out = Vec::new();
    released(&before, &track, false, &mut out);
    assert!(matches!(out.as_slice(), [MixerCommand::SetParameter { track_id: 2, value, .. }] if *value == 0.35));
    out.clear();
    released(&before, &track, true, &mut out);
    assert!(out.is_empty(), "a control of a lent slot was set");
    track.lfos = before;
    released(&before, &track, false, &mut out);
    assert!(out.is_empty(), "a control that keeps its LFO was set");
}

/// While a track's instrument slot is lent (a sampler's source mode), an
/// LFO on an instrument control waits; one on the strip carries on.
#[test]
fn a_lent_slot_keeps_its_instrument_lfos_waiting() {
    let mut track = synth_track();
    track.mixer_id = Some(1);
    track.lfos.add_place(Place::on(&track, Lfo::new(cutoff(), 1)));
    track.lfos.add_place(Place::on(&track, Lfo::new(Target::Pan, 2)));
    let mut out = Vec::new();
    resync(&track, true, &mut out);
    let held: Vec<(usize, bool)> = out
        .iter()
        .filter_map(|c| match c {
            MixerCommand::SetLfo { slot, spec, .. } => Some((*slot, spec.is_some())),
            _ => None,
        })
        .take(2)
        .collect();
    assert_eq!(held, vec![(0, false), (1, true)]);
    assert!(!out.iter().any(|c| matches!(c, MixerCommand::SetParameter { .. })), "the lent instrument was set");
}

#[test]
fn an_lfo_this_build_does_not_know_is_left_out_and_counted() {
    let mut track = synth_track();
    let mut saved = to_session(&{
        let mut t = synth_track();
        t.lfos.add(Lfo::new(cutoff(), 1));
        t
    });
    saved.push(super::session::SessionLfo { target: "mix/wobble".into(), ..saved[0].clone() });
    saved.push(saved[0].clone());
    assert_eq!(from_session(&mut track, &saved), 2, "one unknown, one a second on the same control");
    assert_eq!(track.lfos.len(), 1);
}

#[test]
fn the_engine_is_told_the_setting_then_the_lfo() {
    let mut track = synth_track();
    track.mixer_id = Some(4);
    track.synth_params[phosphor_dsp::synth::P_CUTOFF] = 0.3;
    track.lfos.add(Lfo::new(cutoff(), 1));
    let mut out = Vec::new();
    commands(&track, &mut out);
    assert!(matches!(
        out.as_slice(),
        [MixerCommand::SetParameter { track_id: 4, value, .. }, MixerCommand::SetLfo { track_id: 4, slot: 0, spec: Some(spec) }]
            if *value == 0.3 && spec.base == 0.3
    ));
    let mut all = Vec::new();
    resync(&track, false, &mut all);
    assert_eq!(all.iter().filter(|c| matches!(c, MixerCommand::SetLfo { spec: None, .. })).count(), MAX_LFOS - 1);
}

/// Every control of every built-in effect, read as a knob (and which way)
/// or a switch: a new control fails this until it is looked at.
#[test]
fn every_built_in_effect_control_is_read_as_its_panel_shows_it() {
    let mut seen = Vec::new();
    for &fx_type in FxType::ALL {
        let mut track = synth_track();
        track.fx_chain = vec![FxInstance::new(fx_type, crate::fx::default_params(fx_type))];
        for param in 0.. {
            let Some(info) = crate::fx::param_info(fx_type, param) else { break };
            let kind = match taper(&track, Target::Effect { slot: 0, param }) {
                Ok(Taper::Log { .. }) => "log",
                Ok(Taper::Linear { .. }) => "linear",
                Ok(Taper::Decibels { .. }) => "decibels",
                Err(_) => "switch",
            };
            let line = format!("{} {} {kind}", fx_type.key(), info.name);
            if !seen.contains(&line) {
                seen.push(line);
            }
        }
    }
    let seen = seen.join("\n");
    assert_eq!(seen, EXPECTED_KINDS.trim());
}

/// Times and frequencies that can reach zero (a predelay, a sidechain
/// filter that can be off) travel evenly: a ratio has no zero.
const EXPECTED_KINDS: &str = "
eq type switch
eq freq log
eq gain linear
eq q log
eq slope switch
eq on switch
eq trim linear
comp char switch
comp thresh linear
comp ratio linear
comp knee linear
comp attack log
comp releas log
comp arel switch
comp makeup linear
comp mkauto switch
comp mix linear
comp sense switch
comp schpf linear
tape speed switch
tape drive linear
tape sat linear
tape bias linear
tape wow linear
tape flutr linear
tape bump linear
tape azimth linear
tape hiss linear
tape trim linear
tape mkauto switch
tape mix linear
delay mode switch
delay route switch
delay sync switch
delay div switch
delay time log
delay offset linear
delay tmode switch
delay fb linear
delay freeze switch
delay locut log
delay hicut log
delay duck linear
delay width linear
delay heads switch
delay wander linear
delay mix linear
reverb alg switch
reverb predly linear
reverb decay log
reverb size linear
reverb damp log
reverb locut log
reverb early linear
reverb diff linear
reverb mrate log
reverb mdepth linear
reverb width linear
reverb mix linear
vintage-sampler-1 input linear
vintage-sampler-1 bw log
vintage-sampler-1 filter linear
vintage-sampler-1 brill linear
vintage-sampler-1 hiss linear
vintage-sampler-1 mono switch
vintage-sampler-1 output linear
vintage-sampler-1 mix linear
time-processor-1 sound switch
time-processor-1 delayA log
time-processor-1 depthA linear
time-processor-1 phaseA switch
time-processor-1 delayB log
time-processor-1 depthB linear
time-processor-1 phaseB switch
time-processor-1 sweepB switch
time-processor-1 rate log
time-processor-1 wave switch
time-processor-1 sync switch
time-processor-1 div switch
time-processor-1 feedbk linear
time-processor-1 bal linear
time-processor-1 spread linear
time-processor-1 route switch
time-processor-1 mix linear
time-processor-1 input linear
time-processor-1 output linear
pitch-shifter-1 sound switch
pitch-shifter-1 mode switch
pitch-shifter-1 semi linear
pitch-shifter-1 cents linear
pitch-shifter-1 glide log
pitch-shifter-1 formnt switch
pitch-shifter-1 feedbk linear
pitch-shifter-1 delay linear
pitch-shifter-1 detune linear
pitch-shifter-1 mix linear
limiter style switch
limiter gain linear
limiter ceil linear
limiter releas log
limiter clip linear
vocoder sound switch
vocoder carr switch
vocoder gate linear
vocoder attack log
vocoder releas log
vocoder hold switch
vocoder voice switch
vocoder bands switch
vocoder low log
vocoder high log
vocoder width linear
vocoder formnt linear
vocoder even linear
vocoder noise linear
vocoder hiss linear
vocoder sibil linear
vocoder sgate switch
vocoder note switch
vocoder spread linear
vocoder chorus switch
vocoder voicdb linear
vocoder mix linear
vocoder out linear
filter sound switch
filter cutoff log
filter res linear
filter drive linear
filter type switch
filter lfo linear
filter rate log
filter phase linear
filter wave switch
filter sync switch
filter div switch
filter env linear
filter attack log
filter releas log
filter mix linear
filter output linear
saturator sound switch
saturator drive linear
saturator bias linear
saturator tone linear
saturator mode switch
saturator auto switch
saturator bits linear
saturator rate log
saturator mix linear
saturator output linear
gate sound switch
gate thresh linear
gate return linear
gate range linear
gate flip switch
gate attack log
gate hold linear
gate releas log
gate ahead switch
gate hp log
gate lp log
utility gain linear
utility pan linear
utility law switch
utility width linear
utility bass log
utility mono switch
utility chans switch
utility inv l switch
utility inv r switch
utility dc switch
tune-1 sound switch
tune-1 key switch
tune-1 scale switch
tune-1 speed linear
tune-1 flex linear
tune-1 human linear
tune-1 vib linear
tune-1 warble switch
tune-1 ref A log
tune-1 range switch
tune-1 mix linear
tune-1 C switch
tune-1 C# switch
tune-1 D switch
tune-1 D# switch
tune-1 E switch
tune-1 F switch
tune-1 F# switch
tune-1 G switch
tune-1 G# switch
tune-1 A switch
tune-1 A# switch
tune-1 B switch
tune-1 from switch
tune-1 rest switch
";

#[test]
fn the_panel_turns_each_row_its_own_way() {
    let mut lfo = Lfo::new(cutoff(), 1);
    panel::turn(&mut lfo, Row::Rate, 1, false);
    assert_eq!(lfo.division.label(), "1/2.", "l is faster");
    panel::turn(&mut lfo, Row::Rate, 1, true);
    assert_eq!(lfo.division.label(), "1/2", "a stride lands on a straight value");
    panel::turn(&mut lfo, Row::Sync, -1, false);
    assert!(!lfo.sync);
    panel::turn(&mut lfo, Row::Rate, 1, false);
    assert_eq!(panel::reading(&lfo, Row::Rate), "1.5 Hz");
    panel::turn(&mut lfo, Row::Sync, 1, false);
    assert_eq!(panel::reading(&lfo, Row::Rate), "1/2", "each mode keeps its own rate");
    panel::turn(&mut lfo, Row::Depth, -6, true);
    assert_eq!(panel::reading(&lfo, Row::Depth), "\u{2212}35%", "straight through zero");
    panel::turn(&mut lfo, Row::Depth, -20, true);
    assert_eq!(lfo.depth, -100);
    panel::turn(&mut lfo, Row::Phase, -1, false);
    assert_eq!(lfo.phase, 345, "phase goes round");
    panel::turn(&mut lfo, Row::Shape, -1, false);
    assert_eq!(lfo.shape, Shape::SampleHold, "shapes go round");
    assert_eq!(panel::summary(&Lfo::new(cutoff(), 1)), "sine 1/1 \u{00b1}25%");
}
