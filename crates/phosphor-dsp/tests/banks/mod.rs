//! Every factory patch of every instrument, for the tests that sweep the
//! lot: the headroom sweep and the DC check. One list, so a bank added to
//! the project is checked by both or by neither — never by one and
//! forgotten by the other.

use phosphor_dsp::juno::j106;
use phosphor_dsp::{cs80, dx7, juno, jupiter, odyssey, organ, phatty, prophet6, rhodes, synth, teo5, wavetable};
use phosphor_plugin::Plugin;

/// One factory patch, built fresh each time it is asked for.
pub struct Patch {
    pub instrument: &'static str,
    pub name: &'static str,
    /// Duophonic or monophonic: a single note is this instrument's worst
    /// case rather than a chord, so a sweep plays it both ways.
    pub few_voices: bool,
    pub make: Box<dyn Fn() -> Box<dyn Plugin> + Send + Sync>,
}

/// `measure` on every patch, the patches shared out over every core, the
/// answers handed back in bank order.
///
/// A sweep of the whole bank is thousands of renders and its binary has
/// nothing else to run beside it, so on one thread it left the machine
/// idle for minutes. Each patch is still built fresh and measured alone;
/// only the order the renders happen in changes, and the caller checks
/// the answers in bank order, so a failure names the same patch first.
pub fn measure_each<T: Send>(patches: &[Patch], measure: impl Fn(&Patch) -> T + Sync) -> Vec<T> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(patches.len().max(1));
    let mut answers: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(patch) = patches.get(index) else { break mine };
                        mine.push((index, measure(patch)));
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().expect("a sweep worker panicked")).collect()
    });
    answers.sort_by_key(|&(index, _)| index);
    answers.into_iter().map(|(_, answer)| answer).collect()
}

/// Point a DX7 at one of the 256 factory voices by number. The instrument has
/// two selectors — a cartridge and a voice — so a sweep index is split.
pub fn dx7_voice(index: usize) -> dx7::Dx7Synth {
    let mut synth = dx7::Dx7Synth::new();
    let (bank, patch) = dx7::voice_knobs(index);
    synth.set_parameter(dx7::P_BANK, bank);
    synth.set_parameter(dx7::P_PATCH, patch);
    synth
}

/// Point a Prophet-6 at one of the 500 factory programs by number. Two
/// selectors, a bank and a program, so a sweep index is split.
pub fn p6_program(index: usize) -> prophet6::Prophet6 {
    let mut synth = prophet6::Prophet6::new();
    let (bank, program) = prophet6::program_knobs(index);
    synth.set_parameter(prophet6::P_BANK, bank);
    synth.set_parameter(prophet6::P_PROGRAM, program);
    synth
}

/// Point a TEO-5 at one of the 256 factory programs by number. Two
/// selectors, a bank and a program, so a sweep index is split.
pub fn teo5_program(index: usize) -> teo5::Teo5 {
    let mut synth = teo5::Teo5::new();
    let (bank, program) = teo5::program_knobs(index);
    synth.set_parameter(teo5::P_BANK, bank);
    synth.set_parameter(teo5::P_PROGRAM, program);
    synth
}

/// The wavetable synth on factory patch `index`, with the tables it names.
pub fn wavetable_patch(index: usize) -> wavetable::WavetableSynth {
    let mut synth = wavetable::WavetableSynth::new();
    synth.set_parameter(wavetable::panel::P_PATCH, wavetable::bank::patch_knob(index));
    synth.deliver_factory_tables();
    synth
}

/// An instrument whose patch is one knob, `param`, set to `knob(index)`.
fn knobbed<P: Plugin + 'static>(new: fn() -> P, param: usize, knob: fn(usize) -> f32, index: usize) -> Box<dyn Plugin> {
    let mut synth = new();
    synth.set_parameter(param, knob(index));
    Box::new(synth)
}

/// Every patch in every factory bank, bank by bank.
pub fn every_patch() -> Vec<Patch> {
    let mut all = Vec::new();
    let mut bank = |instrument: &'static str, count: usize, few_voices: bool, name: fn(usize) -> &'static str, make: fn(usize) -> Box<dyn Plugin>| {
        for index in 0..count {
            all.push(Patch { instrument, name: name(index), few_voices, make: Box::new(move || make(index)) });
        }
    };
    bank("dx7", dx7::VOICE_COUNT, false, dx7::voice_name, |i| Box::new(dx7_voice(i)));
    bank("jupiter", jupiter::PATCH_COUNT, false, |i| jupiter::PATCH_LABELS[i], |i| {
        knobbed(jupiter::Jupiter8Synth::new, jupiter::P_PATCH, jupiter::patch_knob, i)
    });
    bank("odyssey", odyssey::PATCH_COUNT, true, |i| odyssey::PATCH_NAMES[i], |i| {
        knobbed(odyssey::OdysseySynth::new, odyssey::P_PATCH, odyssey::patch_knob, i)
    });
    bank("juno", juno::PATCH_COUNT, false, |i| juno::PATCH_LABELS[i], |i| {
        knobbed(juno::Juno60Synth::new, juno::P_PATCH, juno::patch_knob, i)
    });
    bank("juno106", j106::PATCH_COUNT, false, |i| j106::PATCH_LABELS[i], |i| {
        knobbed(j106::Juno106Synth::new, j106::P_PATCH, j106::patch_knob, i)
    });
    bank("rhodes", rhodes::PATCH_COUNT, false, |i| rhodes::PATCH_NAMES[i], |i| {
        knobbed(rhodes::RhodesPiano::new, rhodes::P_PATCH, rhodes::patch_knob, i)
    });
    bank("b3", organ::PATCH_COUNT, false, |i| organ::PATCH_NAMES[i], |i| {
        knobbed(organ::B3Organ::new, organ::P_PATCH, organ::patch_knob, i)
    });
    bank("cs80", cs80::PATCH_COUNT, false, |i| cs80::PATCH_NAMES[i], |i| {
        knobbed(cs80::Cs80::new, cs80::P_PATCH, cs80::patch_knob, i)
    });
    bank("wavetable", wavetable::bank::PATCH_COUNT, false, |i| wavetable::bank::PATCH_NAMES[i], |i| {
        Box::new(wavetable_patch(i))
    });
    bank("phatty", phatty::PATCH_COUNT, true, |i| phatty::PATCH_NAMES[i], |i| {
        knobbed(phatty::LittlePhatty::new, phatty::P_PATCH, phatty::patch_knob, i)
    });
    bank("prophet6", prophet6::PROGRAM_COUNT, false, prophet6::program_name, |i| Box::new(p6_program(i)));
    bank("teo5", teo5::PROGRAM_COUNT, false, teo5::program_name, |i| Box::new(teo5_program(i)));
    bank("phosphor", synth::PATCH_COUNT, false, |i| synth::PATCH_NAMES[i], |i| {
        knobbed(synth::PhosphorSynth::new, synth::P_PATCH, synth::patch_knob, i)
    });
    all
}
