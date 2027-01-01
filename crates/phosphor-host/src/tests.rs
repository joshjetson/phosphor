//! The test plugins, hosted for real in both standards: loaded from their
//! library, played on a thread standing in for the audio thread, saved,
//! restored, and put away. Every test runs against the CLAP and the VST3
//! build of the same plugins, which must behave alike.

use phosphor_core::fx::{Effect, FxContext};
use phosphor_plugin::{MidiEvent, Plugin, TransportInfo};
use phosphor_test_plugin as fixture;

use crate::{live, load_effect, load_instrument, AudioConfig, Format, Saved};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 256;

/// One standard's build of the test plugins.
struct Fixture {
    format: Format,
    path: std::path::PathBuf,
    sine: String,
    gain: String,
    delay: String,
}

/// Installed once for the whole run: tests run in parallel, and one must
/// not load the library while another is still copying it.
fn fixtures() -> &'static [Fixture; 2] {
    static FIXTURES: std::sync::OnceLock<[Fixture; 2]> = std::sync::OnceLock::new();
    FIXTURES.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("phosphor-host-tests-{}", std::process::id()));
        [
            Fixture {
                format: Format::Clap,
                path: fixture::install_into(&dir),
                sine: fixture::SINE_ID.into(),
                gain: fixture::GAIN_ID.into(),
                delay: fixture::DELAY_ID.into(),
            },
            Fixture {
                format: Format::Vst3,
                path: fixture::install_vst3_into(&dir),
                sine: fixture::vst3::id("sine"),
                gain: fixture::vst3::id("gain"),
                delay: fixture::vst3::id("delay"),
            },
        ]
    })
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

pub(crate) fn peak(block: &[f32]) -> f32 {
    block.iter().fold(0.0, |p, s| p.max(s.abs()))
}

#[test]
fn the_sine_plays_the_note_it_is_given_at_the_level_it_is_set_to() {
    home();
    for f in fixtures() {
        let loaded = load_instrument(f.format, &f.path, &f.sine, Saved::default()).expect("the sine loads");
        assert_eq!(loaded.params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["level", "octave"]);
        assert_eq!(loaded.params[1].steps, 5, "the octave is stepped -2..=2 ({:?})", f.format);
        let mut synth = loaded.engine;
        synth.init(RATE, BLOCK);

        let first = play(&mut synth, &[note_on(69)]);
        // A4 at full velocity, level 0.5, one voice of a quarter: 0.125 peak.
        assert!((peak(&first) - 0.125).abs() < 0.01, "peak {} ({:?})", peak(&first), f.format);
        let expected = (std::f64::consts::TAU * 440.0 * 10.0 / RATE).sin() * 0.125;
        assert!((f64::from(first[10]) - expected).abs() < 1e-4, "the sample is the sine: {} vs {expected}", first[10]);

        synth.set_parameter(0, 0.0);
        let silent = play(&mut synth, &[]);
        assert_eq!(peak(&silent), 0.0, "level at the bottom is silence ({:?})", f.format);
        drop(synth);
        live::service();
    }
}

/// A key's own pressure reaches a hosted instrument as that standard's
/// per-note pressure — CLAP's note expression, VST3's poly pressure
/// event — and presses the note on that key alone.
#[test]
fn a_keys_pressure_presses_its_own_note_in_a_hosted_plugin() {
    home();
    for f in fixtures() {
        let loaded = load_instrument(f.format, &f.path, &f.sine, Saved::default()).expect("the sine loads");
        let mut synth = loaded.engine;
        synth.init(RATE, BLOCK);
        let plain = peak(&play(&mut synth, &[note_on(69)]));
        // Pressure on another key presses nothing.
        let elsewhere = MidiEvent { sample_offset: 0, status: 0xA0, data1: 60, data2: 127 };
        let unmoved = peak(&play(&mut synth, &[elsewhere]));
        assert!((unmoved - plain).abs() < 0.01, "pressure on C4 moved A4 ({:?})", f.format);
        let pressed = MidiEvent { sample_offset: 0, status: 0xA0, data1: 69, data2: 127 };
        let full = peak(&play(&mut synth, &[pressed]));
        // Full pressure doubles the test sine's voice.
        assert!((full - 2.0 * plain).abs() < 0.01, "pressed {full} against {plain} ({:?})", f.format);
        drop(synth);
        live::service();
    }
}

#[test]
fn a_plugin_saves_its_state_and_a_new_one_restores_it() {
    home();
    for f in fixtures() {
        let loaded = load_instrument(f.format, &f.path, &f.sine, Saved::default()).expect("loads");
        let mut synth = loaded.engine;
        synth.init(RATE, BLOCK);
        synth.set_parameter(0, 0.25);
        let _ = play(&mut synth, &[]); // the change reaches the plugin in a block
        let (state, controller) = live::save_state(loaded.key).expect("it saves");
        assert_eq!(controller.is_empty(), f.format == Format::Clap, "a CLAP has one blob, this VST3 two");
        assert!((live::values(loaded.key).unwrap()[0] - 0.25).abs() < 1e-9, "{:?}", f.format);

        let restored = load_instrument(f.format, &f.path, &f.sine, Saved { state: &state, controller: &controller }).expect("restores");
        assert!((live::values(restored.key).unwrap()[0] - 0.25).abs() < 1e-9, "the saved level came back ({:?})", f.format);
        if f.format == Format::Vst3 {
            let (_, again) = live::save_state(restored.key).unwrap();
            assert_eq!(again.last(), Some(&1), "the controller was given its own state back");
        }
        let garbage = Saved { state: b"garbage", controller: &[] };
        assert!(load_instrument(f.format, &f.path, &f.sine, garbage).is_err(), "a foreign blob is refused ({:?})", f.format);
        drop((synth, restored));
        live::service();
    }
}

#[test]
fn the_gain_effect_rewrites_audio_in_place() {
    home();
    for f in fixtures() {
        let loaded = load_effect(f.format, &f.path, &f.gain, Saved::default()).expect("the gain loads");
        let mut gain = loaded.engine;
        gain.init(RATE, BLOCK);
        // Half, in the control's own units: a VST3's are 0–1 across -24..12 dB.
        let half = if f.format == Format::Clap { -6.0206 } else { (24.0 - 6.0206) / 36.0 };
        gain.set_parameter(0, half);
        let mut left = vec![0.5f32; BLOCK];
        let mut right = vec![-0.5f32; BLOCK];
        gain.process(&mut left, &mut right, &FxContext::bare(RATE as f32));
        assert!((left[0] - 0.25).abs() < 1e-4 && (right[100] + 0.25).abs() < 1e-4, "{} {} ({:?})", left[0], right[100], f.format);

        let delay = load_effect(f.format, &f.path, &f.delay, Saved::default()).expect("the delay loads");
        assert_eq!(delay.latency, fixture::DELAY_LATENCY);
        assert_eq!(delay.engine.latency(), fixture::DELAY_LATENCY as usize);
        drop((gain, delay));
        live::service();
    }
}

/// A CLAP plugin that asks to sleep rests until something reaches it — a
/// note, a control turned, sound in — and wakes to the very samples it
/// would have played running all along. A VST3 plugin never rests: its
/// standard has no word for it.
#[test]
fn a_clap_plugin_rests_at_its_word_and_a_vst3_never_does() {
    use phosphor_core::rest::{play_instrument, run_effect};
    home();
    for f in fixtures() {
        let clap = f.format == Format::Clap;
        let load = || {
            let mut synth = load_instrument(f.format, &f.path, &f.sine, Saved::default()).expect("the sine loads").engine;
            synth.init(RATE, BLOCK);
            synth
        };
        let (mut awake, mut resting) = (load(), load());
        let script: [&[MidiEvent]; 5] = [&[], &[], &[note_on(69)], &[], &[MidiEvent { status: 0x80, ..note_on(69) }]];
        for (n, midi) in script.into_iter().chain([&[][..]; 2]).enumerate() {
            let heard = play(&mut awake, midi);
            let (mut left, mut right) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
            let asleep = midi.is_empty() && resting.at_rest();
            play_instrument(&mut resting,&mut [&mut left, &mut right], midi, None);
            assert_eq!(heard, left, "block {n} differs resting ({:?})", f.format);
            assert_eq!(asleep, clap && midi.is_empty() && n != 0 && n != 3, "block {n} rested wrongly ({:?})", f.format);
        }
        resting.set_parameter(0, 0.7);
        assert!(!resting.at_rest(), "a control turned wakes it ({:?})", f.format);

        let mut delay = load_effect(f.format, &f.path, &f.delay, Saved::default()).expect("the delay loads").engine;
        delay.init(RATE, BLOCK);
        let ctx = FxContext::bare(RATE as f32);
        let (mut left, mut right) = (vec![0.5f32; BLOCK], vec![0.5f32; BLOCK]);
        run_effect(&mut delay,&mut left, &mut right, &ctx);
        left.fill(0.0);
        right.fill(0.0);
        assert!(!delay.at_rest(&ctx), "the echo still in the line keeps it awake ({:?})", f.format);
        run_effect(&mut delay,&mut left, &mut right, &ctx);
        assert!(peak(&left) > 0.0, "the echo came out ({:?})", f.format);
        left.fill(0.0);
        right.fill(0.0);
        run_effect(&mut delay,&mut left, &mut right, &ctx);
        assert_eq!(delay.at_rest(&ctx), clap, "an empty line rests it ({:?})", f.format);
        drop((awake, resting, delay));
        live::service();
    }
}

/// An LFO on a plugin's control: a CLAP control that takes modulation is
/// moved by a modulation, so the plugin's own value — and what it saves —
/// stays the player's; a VST3's value itself is moved, once a block. Either
/// way what is heard is the swing, and the face answers the setting.
#[test]
fn an_lfo_moves_what_is_heard_and_a_modulation_leaves_the_setting() {
    home();
    for f in fixtures() {
        let clap = f.format == Format::Clap;
        // The control's own units: decibels on CLAP, 0-1 over -24..12 dB on
        // a VST3.
        let units = |db: f32| if clap { db } else { (db + 24.0) / 36.0 };
        let loaded = load_effect(f.format, &f.path, &f.gain, Saved::default()).expect("the gain loads");
        assert_eq!(loaded.params[0].modulatable, clap, "{:?}", f.format);
        let mut gain = loaded.engine;
        gain.init(RATE, BLOCK);
        let block = |gain: &mut Box<dyn Effect>| {
            let (mut left, mut right) = (vec![0.5f32; BLOCK], vec![0.5f32; BLOCK]);
            gain.process(&mut left, &mut right, &FxContext::bare(RATE as f32));
            left[BLOCK - 1]
        };
        let mut gain: Box<dyn Effect> = Box::new(gain);
        gain.set_parameter(0, units(-6.0206));
        assert!((block(&mut gain) - 0.25).abs() < 1e-3, "the setting ({:?})", f.format);

        gain.modulate_parameter(0, units(0.0));
        assert!((block(&mut gain) - 0.5).abs() < 1e-3, "the swing is heard ({:?})", f.format);
        assert_eq!(gain.get_parameter(0), units(-6.0206), "the face answers the setting ({:?})", f.format);
        let held = live::values(loaded.key).unwrap()[0];
        if clap {
            assert!((held + 6.0206).abs() < 1e-4, "a modulation moved the CLAP's own value: {held}");
            let (state, _) = live::save_state(loaded.key).unwrap();
            let restored = load_effect(f.format, &f.path, &f.gain, Saved { state: &state, controller: &[] }).unwrap();
            assert!((live::values(restored.key).unwrap()[0] + 6.0206).abs() < 1e-4, "the saved state holds the setting, not the swing");
            drop(restored);
        } else {
            assert!((held - f64::from(units(0.0))).abs() < 1e-4, "a VST3's value is what moves: {held}");
        }

        // Back on the knob: the modulation goes to nothing, or the value back.
        gain.modulate_parameter(0, units(-6.0206));
        assert!((block(&mut gain) - 0.25).abs() < 1e-3, "back on its knob ({:?})", f.format);
        drop(gain);
        live::service();
    }
}

/// A VST3 maps MIDI controllers to its controls through its controller;
/// the host builds that table when it loads the plugin, and a CC the
/// plugin mapped turns the control on the audio thread.
#[test]
fn a_vst3_turns_the_control_its_midi_mapping_names() {
    home();
    let f = &fixtures()[1];
    let mut synth = load_instrument(f.format, &f.path, &f.sine, Saved::default()).expect("loads").engine;
    synth.init(RATE, BLOCK);
    let cc = |value| MidiEvent { sample_offset: 0, status: 0xB0, data1: fixture::vst3::MAPPED_CC as u8, data2: value };
    assert!(peak(&play(&mut synth, &[note_on(69)])) > 0.1);
    assert_eq!(peak(&play(&mut synth, &[cc(0)])), 0.0, "CC 7 at zero turned the level down");
    assert!(peak(&play(&mut synth, &[cc(127)])) > 0.1, "and back up");
    drop(synth);
    live::service();
}

/// The heart of hosting safely: a plugin's processor dropped on the audio
/// thread never deactivates or destroys the plugin there. It goes home, and
/// home puts it away.
#[test]
fn a_processor_dropped_on_the_audio_thread_is_put_away_at_home() {
    home();
    for f in fixtures() {
        live::PUT_AWAY_ON.with(|log| log.borrow_mut().clear());
        let before = live::count();
        let loaded = load_instrument(f.format, &f.path, &f.sine, Saved::default()).expect("loads");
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

        assert_eq!(live::count(), before + 1, "nothing was put away on the audio thread ({:?})", f.format);
        assert!(live::PUT_AWAY_ON.with(|log| log.borrow().is_empty()));
        live::service();
        assert_eq!(live::count(), before, "home put it away ({:?})", f.format);
        assert_eq!(live::PUT_AWAY_ON.with(|log| log.borrow().len()), 1);
    }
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

/// Allocations made on this thread so far.
pub(crate) fn allocations() -> usize {
    ALLOCATIONS.with(std::cell::Cell::get)
}

/// The real-time contract, held to: once a plugin is loaded, playing it —
/// notes, control changes, controllers, the transport — allocates nothing
/// on the audio thread. (The test plugins allocate nothing either; a real
/// one is its own author's business.)
#[test]
fn playing_a_hosted_plugin_allocates_nothing_on_the_audio_thread() {
    home();
    for f in fixtures() {
        let synth = load_instrument(f.format, &f.path, &f.sine, Saved::default()).expect("loads").engine;
        let gain = load_effect(f.format, &f.path, &f.gain, Saved::default()).expect("loads").engine;
        let (made, back) = std::thread::spawn(move || {
            let (mut synth, mut gain) = (synth, gain);
            synth.init(RATE, BLOCK);
            gain.init(RATE, BLOCK);
            let mut left = vec![0.0f32; BLOCK];
            let mut right = vec![0.0f32; BLOCK];
            let notes = [
                note_on(60),
                MidiEvent { sample_offset: 50, status: 0xB0, data1: 7, data2: 90 },
                MidiEvent { sample_offset: 60, status: 0xE0, data1: 0, data2: 80 },
                MidiEvent { sample_offset: 100, status: 0x80, data1: 60, data2: 0 },
            ];
            let transport = TransportInfo { playing: true, beats: 4.0, seconds: 2.0, bar: 1, bar_beats: 4.0, ..TransportInfo::default() };
            // One block to start processing, which is the plugin's first call.
            synth.process(&[], &mut [&mut left, &mut right], &[]);
            let before = ALLOCATIONS.with(std::cell::Cell::get);
            for block in 0..20 {
                synth.set_parameter(0, block as f32 / 20.0);
                synth.transport(&transport);
                synth.process(&[], &mut [&mut left, &mut right], &notes);
                gain.set_parameter(0, 0.5);
                gain.process(&mut left, &mut right, &FxContext::bare(RATE as f32));
            }
            let made = ALLOCATIONS.with(std::cell::Cell::get) - before;
            (made, (synth, gain))
        })
        .join()
        .unwrap();
        assert_eq!(made, 0, "the audio thread allocated {made} times ({:?})", f.format);
        drop(back);
        live::service();
    }
}

#[test]
fn a_plugin_that_is_not_there_says_so() {
    home();
    for f in fixtures() {
        let nowhere = std::path::Path::new("/nowhere/at/all").with_extension(f.format.extension());
        let missing = load_instrument(f.format, &nowhere, &f.sine, Saved::default());
        assert!(missing.err().unwrap().starts_with("would not load"), "{:?}", f.format);
        let wrong_id = load_instrument(f.format, &f.path, "00000000000000000000000000000000", Saved::default());
        assert!(wrong_id.is_err());
    }
}

/// A VST3 bundle with no moduleinfo.json is read by loading it, in the
/// scanning child.
#[test]
fn a_vst3_without_module_info_is_scanned_by_loading_it() {
    let found = crate::vst::scan_binary(&fixtures()[1].path).expect("it scans");
    let names: Vec<_> = found.iter().map(|p| (p.name.as_str(), p.instrument)).collect();
    assert_eq!(names, [("Test Sine", true), ("Test Gain", false), ("Test Delay", false)]);
    assert_eq!(found[0].id, fixtures()[1].sine);
    assert_eq!(found[0].vendor, "Phosphor");
}
