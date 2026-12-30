//! Every road a wavetable synth is made by hands it the tables its panel
//! names: a mixer's build, a sampler's child and a loaded factory patch.

use std::sync::Arc;

use phosphor_core::mixer::MixerCommand;
use phosphor_core::project::TrackKind;
use phosphor_dsp::wavetable::panel::{osc, osc_param, OSCS};
use phosphor_dsp::wavetable::table::factory;
use phosphor_plugin::wavetable::Wavetable;
use phosphor_plugin::Plugin;

use crate::sampler::PadSource;
use crate::state::{InstrumentType, TrackState};

/// A wavetable panel whose oscillator A names factory table `table`, and
/// each oscillator after it the next.
fn panel(table: usize) -> Vec<f32> {
    let mut params = crate::preset::defaults(InstrumentType::Wavetable);
    for o in 0..OSCS {
        params[osc_param(o, osc::TABLE)] = ((table + o) as f32 + 0.5) / factory::COUNT as f32;
    }
    params
}

/// The table a synth holds now, found by swapping it out twice: the first
/// swap hands back the table it was fading out, the second the one it held.
fn held(plugin: &mut dyn Plugin) -> Arc<Wavetable> {
    let stand_in = factory::table(0);
    drop(plugin.set_wavetable(0, stand_in.clone()));
    plugin.set_wavetable(0, stand_in).expect("a wavetable synth hands its table back")
}

#[test]
fn a_mixers_build_delivers_the_tables_after_the_panel() {
    let mut track = TrackState::new("wave", 0, false, TrackKind::Instrument, Vec::new());
    track.mixer_id = Some(3);
    track.instrument_type = Some(InstrumentType::Wavetable);
    track.synth_params = panel(5);
    let mut out = Vec::new();
    crate::engine_build::body(&track, &phosphor_core::tempo_map::TempoMap::default(), &mut out);
    let last_param = out.iter().rposition(|c| matches!(c, MixerCommand::SetParameter { .. })).unwrap();
    let delivered: Vec<(usize, usize, u64)> = out
        .iter()
        .enumerate()
        .filter_map(|(at, c)| match c {
            MixerCommand::SetWavetable { track_id, osc, table } => Some((at, *track_id * 10 + osc, table.id())),
            _ => None,
        })
        .collect();
    assert_eq!(delivered.len(), OSCS, "not every oscillator was sent its table");
    for (o, &(at, address, id)) in delivered.iter().enumerate() {
        assert!(at > last_param, "oscillator {o}'s table went before the panel");
        assert_eq!((address, id), (30 + o, factory::table(5 + o).id()));
    }
}

#[test]
fn a_samplers_wavetable_child_arrives_holding_its_tables() {
    let child = PadSource { instrument: InstrumentType::Wavetable, params: panel(3) };
    let mut out = Vec::new();
    crate::engine_build::sampler_child(0, Some(&child), &mut out);
    let Some(MixerCommand::SetSamplerChild { child: Some(mut plugin), .. }) = out.into_iter().next() else {
        panic!("no child was sent");
    };
    assert_eq!(held(plugin.as_mut()).id(), factory::table(3).id());
}

#[test]
fn a_loaded_patch_holds_its_tables() {
    let mut plugin = crate::factory::load(InstrumentType::Wavetable, &panel(6), 48_000.0, 128);
    assert_eq!(held(plugin.as_mut()).id(), factory::table(6).id());
}
