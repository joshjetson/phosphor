//! What a Dream Synth patch costs on one core, beside the synths it is
//! made of played alone.
//!
//!     cargo run --release -p phosphor-app --example dream_cpu
//!
//! An 8-note chord across the keyboard, struck again every 48 blocks of
//! 128 frames at 48 kHz (a 2.667 ms budget a block). A layer plays only the
//! keys of its zone, and a layer with nothing to play is not run, so a
//! split costs about what its synths cost playing their own hands, and four
//! layers waiting on a key cost almost nothing. Run it on the machine you
//! mean to play on — a Raspberry Pi 5 is the one to check.

use std::time::Instant;

use phosphor_app::dream::{snapshot, Layer, Patch, Sound, Source};
use phosphor_app::state::InstrumentType;
use phosphor_core::dream::Field;
use phosphor_plugin::{MidiEvent, Plugin};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 128;
const BLOCKS: usize = 4_000;
const RESTRIKE: usize = 48;
const CHORD: [u8; 8] = [36, 43, 48, 52, 55, 59, 62, 67];

fn layer(instrument: InstrumentType, low: i32, high: i32) -> Layer {
    let params = phosphor_app::factory::sound(instrument, 0).map(|s| s.params).unwrap_or_default();
    let mut l = Layer::new(Source::Sound(Sound::new(instrument, params, None).expect("a layer")));
    snapshot::set_value(&mut l, Field::High, high);
    snapshot::set_value(&mut l, Field::Low, low);
    l
}

/// A Dream host playing `layers`, built and started as the engine would.
fn dream(layers: Vec<Layer>) -> Box<dyn Plugin> {
    let mut patch = Patch::new("bench");
    patch.layers = layers;
    let mut host = phosphor_core::dream::DreamHost::new(Some(phosphor_app::dream::build::patch(&patch, &phosphor_app::dream::build::no_routes).0));
    host.init(RATE, BLOCK);
    for (i, v) in snapshot::params(Some(&patch), &[]).into_iter().enumerate() {
        host.set_parameter(i, v);
    }
    Box::new(host)
}

fn alone(instrument: InstrumentType) -> Box<dyn Plugin> {
    let params = phosphor_app::factory::sound(instrument, 0).map(|s| s.params).unwrap_or_default();
    phosphor_app::factory::load(instrument, &params, RATE, BLOCK)
}

/// Average and worst block, in microseconds, playing the chord (or
/// nothing, when `quiet`).
fn measure(mut plugin: Box<dyn Plugin>, quiet: bool) -> (f64, f64) {
    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let (mut total, mut worst) = (0.0f64, 0.0f64);
    for n in 0..BLOCKS {
        let events: Vec<MidiEvent> = match (quiet, n % RESTRIKE) {
            (false, 0) => CHORD.iter().map(|&k| MidiEvent { sample_offset: 0, status: 0x90, data1: k, data2: 100 }).collect(),
            (false, 40) => CHORD.iter().map(|&k| MidiEvent { sample_offset: 0, status: 0x80, data1: k, data2: 0 }).collect(),
            _ => Vec::new(),
        };
        let start = Instant::now();
        plugin.process(&[], &mut [&mut l, &mut r], &events);
        let us = start.elapsed().as_secs_f64() * 1e6;
        total += us;
        worst = worst.max(us);
    }
    (total / BLOCKS as f64, worst)
}

fn main() {
    use InstrumentType as I;
    let budget = BLOCK as f64 / RATE * 1e6;
    println!("budget a block: {budget:.0} us (128 frames at 48 kHz)");
    let report = |name: &str, (avg, worst): (f64, f64)| {
        println!("{name:<44} avg {avg:7.1} us  worst {worst:7.1} us  ({:4.1}% of a core)", avg / budget * 100.0);
    };
    report("Juno-106 alone, the whole chord", measure(alone(I::Juno106), false));
    report("CS-80 alone, the whole chord", measure(alone(I::Cs80), false));
    report("Dream split: Juno-106 < C3 | CS-80 >= C3", measure(dream(vec![layer(I::Juno106, 0, 47), layer(I::Cs80, 48, 127)]), false));
    report("Dream stack: DX7 + Prophet-6, both hands", measure(dream(vec![layer(I::DX7, 0, 127), layer(I::Prophet6, 0, 127)]), false));
    let four = || vec![layer(I::DX7, 0, 127), layer(I::Prophet6, 0, 127), layer(I::Juno106, 0, 47), layer(I::Cs80, 48, 127)];
    report("Dream four layers, the chord", measure(dream(four()), false));
    report("Dream four layers, waiting on a key", measure(dream(four()), true));
}
