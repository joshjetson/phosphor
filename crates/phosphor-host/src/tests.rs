//! The test plugin, hosted for real: loaded from its library, played on a
//! thread standing in for the audio thread, saved, restored, and put away.

use phosphor_core::fx::{Effect, FxContext};
use phosphor_plugin::{MidiEvent, Plugin, TransportInfo};
use phosphor_test_plugin as fixture;

use crate::{live, load_effect, load_instrument, AudioConfig, Format};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 256;

/// Installed once for the whole run: tests run in parallel, and one must
/// not load the library while another is still copying it.
fn fixture() -> std::path::PathBuf {
    static PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        fixture::install_into(&std::env::temp_dir().join(format!("phosphor-host-tests-{}", std::process::id())))
    })
    .clone()
}

fn home() {
    live::set_audio_config(AudioConfig { sample_rate: RATE, max_block: BLOCK, offline: false });
}

fn note_on(key: u8) -> MidiEvent {
    MidiEvent { sample_offset: 0, status: 0x90, data1: key, data2: 127 }
}

/// A block of the instrument's left channel.
fn play(synth: &mut dyn Plugin, midi: &[MidiEvent]) -> Vec<f32> {
    let mut left = vec![0.0; BLOCK];
    let mut right = vec![0.0; BLOCK];
    synth.transport(&TransportInfo { tempo_bpm: 120.0, ..TransportInfo::default() });
    synth.process(&[], &mut [&mut left, &mut right], midi);
    assert_eq!(left, right, "a mono sine is the same on both sides");
    left
}

fn peak(block: &[f32]) -> f32 {
    block.iter().fold(0.0, |p, s| p.max(s.abs()))
}

#[test]
fn the_sine_plays_the_note_it_is_given_at_the_level_it_is_set_to() {
    home();
    let loaded = load_instrument(Format::Clap, &fixture(), fixture::SINE_ID, &[]).expect("the sine loads");
    assert_eq!(loaded.params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["level", "octave"]);
    assert_eq!(loaded.params[1].steps, 5, "the octave is stepped -2..=2");
    let mut synth = loaded.engine;
    synth.init(RATE, BLOCK);

    let first = play(&mut synth, &[note_on(69)]);
    // A4 at full velocity, level 0.5, one voice of a quarter: 0.125 peak.
    assert!((peak(&first) - 0.125).abs() < 0.01, "peak {}", peak(&first));
    let expected = (std::f64::consts::TAU * 440.0 * 10.0 / RATE).sin() * 0.125;
    assert!((f64::from(first[10]) - expected).abs() < 1e-4, "the sample is the sine: {} vs {expected}", first[10]);

    synth.set_parameter(0, 0.0);
    let silent = play(&mut synth, &[]);
    assert_eq!(peak(&silent), 0.0, "level at the bottom is silence");
    drop(synth);
    live::service();
}

#[test]
fn a_plugin_saves_its_state_and_a_new_one_restores_it() {
    home();
    let loaded = load_instrument(Format::Clap, &fixture(), fixture::SINE_ID, &[]).expect("loads");
    let mut synth = loaded.engine;
    synth.init(RATE, BLOCK);
    synth.set_parameter(0, 0.25);
    let _ = play(&mut synth, &[]); // the change reaches the plugin in a block
    let (state, controller) = live::save_state(loaded.key).expect("it saves");
    assert!(controller.is_empty(), "a CLAP has one blob");
    assert_eq!(live::values(loaded.key).unwrap()[0], 0.25);

    let restored = load_instrument(Format::Clap, &fixture(), fixture::SINE_ID, &state).expect("restores");
    assert_eq!(live::values(restored.key).unwrap()[0], 0.25, "the saved level came back");
    assert!(load_instrument(Format::Clap, &fixture(), fixture::SINE_ID, b"garbage").is_err(), "a foreign blob is refused");
    drop((synth, restored));
    live::service();
}

#[test]
fn the_gain_effect_rewrites_audio_in_place() {
    home();
    let loaded = load_effect(Format::Clap, &fixture(), fixture::GAIN_ID, &[]).expect("the gain loads");
    let mut gain = loaded.engine;
    gain.init(RATE, BLOCK);
    gain.set_parameter(0, -6.0206); // half, in its own units
    let mut left = vec![0.5f32; BLOCK];
    let mut right = vec![-0.5f32; BLOCK];
    gain.process(&mut left, &mut right, &FxContext::bare(RATE as f32));
    assert!((left[0] - 0.25).abs() < 1e-4 && (right[100] + 0.25).abs() < 1e-4, "{} {}", left[0], right[100]);

    let delay = load_effect(Format::Clap, &fixture(), fixture::DELAY_ID, &[]).expect("the delay loads");
    assert_eq!(delay.latency, fixture::DELAY_LATENCY);
    assert_eq!(delay.engine.latency(), fixture::DELAY_LATENCY as usize);
    drop((gain, delay));
    live::service();
}

/// The heart of hosting safely: a plugin's processor dropped on the audio
/// thread never deactivates or destroys the plugin there. It goes home, and
/// home puts it away.
#[test]
fn a_processor_dropped_on_the_audio_thread_is_put_away_at_home() {
    home();
    live::PUT_AWAY_ON.with(|log| log.borrow_mut().clear());
    let before = live::count();
    let loaded = load_instrument(Format::Clap, &fixture(), fixture::SINE_ID, &[]).expect("loads");
    assert_eq!(live::count(), before + 1);
    let mut synth = loaded.engine;
    synth.init(RATE, BLOCK);

    std::thread::spawn(move || {
        let _ = play(&mut synth, &[note_on(60)]);
        assert!(!live::is_home(), "the audio thread is no plugin's home");
        drop(synth);
    })
    .join()
    .unwrap();

    assert_eq!(live::count(), before + 1, "nothing was put away on the audio thread");
    assert!(live::PUT_AWAY_ON.with(|log| log.borrow().is_empty()));
    live::service();
    assert_eq!(live::count(), before, "home put it away");
    assert_eq!(live::PUT_AWAY_ON.with(|log| log.borrow().len()), 1);
}

/// Counts the allocations made on the current thread, so a test can say
/// that a stretch of audio-thread work made none.
struct Counting;

thread_local! {
    static ALLOCATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// SAFETY: every call is passed straight to the system allocator; the count
// is a thread-local `Cell` with a constant initialiser, which allocates
// nothing itself.
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|c| c.set(c.get() + 1));
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// The real-time contract, held to: once a plugin is loaded, playing it —
/// notes, control changes, the transport — allocates nothing on the audio
/// thread. (The test plugin allocates nothing either; a real one is its
/// own author's business.)
#[test]
fn playing_a_hosted_plugin_allocates_nothing_on_the_audio_thread() {
    home();
    let synth = load_instrument(Format::Clap, &fixture(), fixture::SINE_ID, &[]).expect("loads").engine;
    let gain = load_effect(Format::Clap, &fixture(), fixture::GAIN_ID, &[]).expect("loads").engine;
    let (made, back) = std::thread::spawn(move || {
        let (mut synth, mut gain) = (synth, gain);
        synth.init(RATE, BLOCK);
        gain.init(RATE, BLOCK);
        let mut left = vec![0.0f32; BLOCK];
        let mut right = vec![0.0f32; BLOCK];
        let notes = [note_on(60), MidiEvent { sample_offset: 100, status: 0x80, data1: 60, data2: 0 }];
        let transport = TransportInfo { tempo_bpm: 120.0, playing: true, beats: 4.0, seconds: 2.0 };
        // One block to start processing, which is the plugin's first call.
        synth.process(&[], &mut [&mut left, &mut right], &[]);
        let before = ALLOCATIONS.with(std::cell::Cell::get);
        for block in 0..20 {
            synth.set_parameter(0, block as f32 / 20.0);
            synth.transport(&transport);
            synth.process(&[], &mut [&mut left, &mut right], &notes);
            gain.set_parameter(0, -3.0);
            gain.process(&mut left, &mut right, &FxContext::bare(RATE as f32));
        }
        let made = ALLOCATIONS.with(std::cell::Cell::get) - before;
        (made, (synth, gain))
    })
    .join()
    .unwrap();
    assert_eq!(made, 0, "the audio thread allocated {made} times");
    drop(back);
    live::service();
}

#[test]
fn a_plugin_that_is_not_there_says_so() {
    home();
    let missing = load_instrument(Format::Clap, std::path::Path::new("/nowhere/at/all.clap"), "x.y", &[]);
    assert!(missing.err().unwrap().starts_with("would not load"));
    let wrong_id = load_instrument(Format::Clap, &fixture(), "not.in.this.file", &[]);
    assert!(wrong_id.is_err());
}
