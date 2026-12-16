//! Steinberg's own example plugins, hosted through the same calls the app
//! makes: every class in every bundle of a built VST3 SDK is scanned,
//! loaded, played, turned, saved, restored and put away, and a line per
//! plugin says how it went.
//!
//! The SDK is not shipped with Phosphor, so these only run when asked:
//!
//! ```text
//! PHOSPHOR_VST3_SDK_PLUGINS=<sdk>/build/VST3/Release \
//!     cargo test -p phosphor-host sdk -- --ignored --nocapture --test-threads=1
//! ```

use std::cell::RefCell;
use std::path::PathBuf;

use phosphor_core::fx::{Effect, FxContext};
use phosphor_plugin::{MidiEvent, Plugin, TransportInfo};
use vst3::Steinberg::Vst::{
    IAttributeListTrait, IComponentTrait, IConnectionPoint, IConnectionPointTrait, IEditControllerTrait, IMessage,
    IMessageTrait,
};
use vst3::Steinberg::{kResultOk, tresult};
use vst3::{Class, ComRef, ComWrapper};

use crate::scan::Found;
use crate::tests::{allocations, peak};
use crate::{live, load_effect, load_instrument, AudioConfig, Format, PluginEffect, PluginInstrument, Saved};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 512;
/// Blocks a plugin is played for: about four tenths of a second.
const BLOCKS: usize = 40;

/// The built SDK's plugin folder, or `None` when the run did not ask.
fn sdk_folder() -> Option<PathBuf> {
    std::env::var_os("PHOSPHOR_VST3_SDK_PLUGINS").map(PathBuf::from)
}

/// Every plugin class in the folder's bundles, the way the app's scan finds
/// them: from `moduleinfo.json`, else by loading the binary.
fn every_class(folder: &std::path::Path) -> Vec<Found> {
    let mut bundles: Vec<PathBuf> = std::fs::read_dir(folder)
        .expect("the SDK folder can be read")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "vst3"))
        .collect();
    bundles.sort();
    bundles
        .iter()
        .flat_map(|b| {
            crate::scan::vst3::from_moduleinfo(b)
                .or_else(|| crate::scan::scan_here(Format::Vst3, b).ok())
                .unwrap_or_default()
        })
        .collect()
}

fn class(folder: &std::path::Path, name: &str) -> Found {
    every_class(folder).into_iter().find(|f| f.name == name).unwrap_or_else(|| panic!("{name} is in the SDK build"))
}

fn home() {
    live::set_audio_config(AudioConfig { sample_rate: RATE, max_block: BLOCK, offline: false });
}

/// Either face, driven the way the engine drives it.
enum Engine {
    Instrument(PluginInstrument),
    Effect(PluginEffect),
}

impl Engine {
    fn block(&mut self, left: &mut [f32], right: &mut [f32], midi: &[MidiEvent], transport: &TransportInfo) {
        match self {
            Self::Instrument(synth) => {
                synth.transport(transport);
                synth.process(&[], &mut [left, right], midi);
            }
            Self::Effect(fx) => {
                let ctx = FxContext { transport: *transport, ..FxContext::bare(RATE as f32) };
                fx.process(left, right, &ctx);
            }
        }
    }

    fn set(&mut self, index: usize, value: f32) {
        match self {
            Self::Instrument(synth) => synth.set_parameter(index, value),
            Self::Effect(fx) => fx.set_parameter(index, value),
        }
    }

    fn init(&mut self) {
        match self {
            Self::Instrument(synth) => synth.init(RATE, BLOCK),
            Self::Effect(fx) => fx.init(RATE, BLOCK),
        }
    }
}

/// A plugin loaded the way the app loads it: its key, its controls, its
/// latency and the box the audio thread runs.
struct Hosted {
    engine: Engine,
    key: u64,
    params: Vec<live::ParamDesc>,
    latency: u32,
}

fn load(found: &Found, saved: Saved<'_>) -> Result<Hosted, String> {
    let mut hosted = if found.instrument {
        let l = load_instrument(Format::Vst3, &found.path, &found.id, saved)?;
        Hosted { engine: Engine::Instrument(l.engine), key: l.key, params: l.params, latency: l.latency }
    } else {
        let l = load_effect(Format::Vst3, &found.path, &found.id, saved)?;
        Hosted { engine: Engine::Effect(l.engine), key: l.key, params: l.params, latency: l.latency }
    };
    hosted.engine.init();
    Ok(hosted)
}

/// The transport at block `n` of a song rolling from the top at `bpm`.
fn rolling(n: usize, bpm: f64) -> TransportInfo {
    let seconds = (n * BLOCK) as f64 / RATE;
    let beats = seconds * bpm / 60.0;
    TransportInfo {
        tempo_bpm: bpm,
        playing: true,
        beats,
        seconds,
        bar: (beats / 4.0).floor() as i64,
        bar_beats: (beats / 4.0).floor() * 4.0,
        ..TransportInfo::default()
    }
}

/// The stimulus for block `n`: for an instrument, middle C held for most of
/// the run; for an effect, a 440 Hz sine at half scale on both sides.
fn stimulus(instrument: bool, n: usize, left: &mut [f32], right: &mut [f32]) -> Vec<MidiEvent> {
    if instrument {
        left.fill(0.0);
        right.fill(0.0);
        match n {
            0 => vec![MidiEvent { sample_offset: 10, status: 0x90, data1: 60, data2: 100 }],
            30 => vec![MidiEvent { sample_offset: 0, status: 0x80, data1: 60, data2: 0 }],
            _ => Vec::new(),
        }
    } else {
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            let t = (n * BLOCK + i) as f64 / RATE;
            *l = (0.5 * (std::f64::consts::TAU * 440.0 * t).sin()) as f32;
            *r = *l;
        }
        Vec::new()
    }
}

/// What a run gave: the output, left then right per block; the input the
/// effect was given, the same way; and how many allocations the plugin's
/// blocks made on this thread.
struct Run {
    out: Vec<f32>,
    input: Vec<f32>,
    allocations: usize,
}

fn render(engine: &mut Engine, instrument: bool, bpm: f64) -> Run {
    let mut out = Vec::with_capacity(BLOCKS * BLOCK * 2);
    let mut input = Vec::with_capacity(BLOCKS * BLOCK * 2);
    let mut left = vec![0.0f32; BLOCK];
    let mut right = vec![0.0f32; BLOCK];
    let mut made = 0;
    for n in 0..BLOCKS {
        let midi = stimulus(instrument, n, &mut left, &mut right);
        input.extend_from_slice(&left);
        input.extend_from_slice(&right);
        let before = allocations();
        engine.block(&mut left, &mut right, &midi, &rolling(n, bpm));
        made += allocations() - before;
        out.extend_from_slice(&left);
        out.extend_from_slice(&right);
    }
    Run { out, input, allocations: made }
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / samples.len().max(1) as f64).sqrt()
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
}

/// One silent block: what a control change or a restored state needs to
/// reach the processor before the run starts.
fn settle(engine: &mut Engine) {
    let mut left = vec![0.0f32; BLOCK];
    let mut right = vec![0.0f32; BLOCK];
    engine.block(&mut left, &mut right, &[], &TransportInfo::default());
}

/// The control the run turns: the first one that is not a bypass.
fn control_to_turn(params: &[live::ParamDesc]) -> Option<usize> {
    params.iter().position(|p| !p.name.eq_ignore_ascii_case("bypass"))
}

fn put_away(hosted: Hosted) {
    drop(hosted.engine);
    live::service();
}

/// The SDK's instruments that are tests of a host feature, not sounds: their
/// processors write no audio from notes (read from their sources).
const SILENT_BY_DESIGN: &[&str] = &["Test Channel Context", "Note Expression Text", "PitchNames", "VST3 Host Checker"];

/// Faults of the SDK's own examples, read in their sources, which no host
/// can mend: these fail the run's checks for reasons of their own.
const PLUGIN_FAULTS: &[(&str, &str)] = &[
    ("Advanced Tutorial", "getState writes a number that setState does not read back"),
    ("PitchNames", "keeps no state"),
    ("SyncDelay", "setActive resets its delay to a whole note, so a state given before it is lost"),
];

/// How one plugin fared.
#[derive(Default)]
struct Report {
    name: String,
    kind: &'static str,
    params: usize,
    latency: u32,
    sound: String,
    control: String,
    state: String,
    allocations: String,
    failures: Vec<String>,
}

fn check(found: &Found) -> Report {
    let mut report =
        Report { name: found.name.clone(), kind: if found.instrument { "inst" } else { "fx" }, ..Report::default() };
    let before = live::count();
    let mut plain = match load(found, Saved::default()) {
        Ok(h) => h,
        Err(why) => {
            report.failures.push(format!("would not load: {why}"));
            return report;
        }
    };
    report.params = plain.params.len();
    report.latency = plain.latency;
    if let Some(p) = plain.params.iter().find(|p| p.name.contains('\u{FFFD}') || p.name.is_empty()) {
        report.failures.push(format!("a control's name is unreadable: {:?}", p.name));
    }
    // Every control's text from the plugin, which is a controller call.
    for (i, p) in plain.params.iter().enumerate() {
        let _ = live::value_text(plain.key, i, p.default);
    }

    // Played on a thread of its own, as the audio thread plays it, with the
    // allocations counted from the second block on.
    let instrument = found.instrument;
    let (engine, Run { out, input, allocations: made }) = std::thread::spawn(move || {
        let mut engine = plain.engine;
        settle(&mut engine);
        let run = render(&mut engine, instrument, 120.0);
        (engine, run)
    })
    .join()
    .expect("the audio thread came back");
    plain.engine = engine;
    report.allocations = made.to_string();
    if out.iter().any(|s| !s.is_finite()) {
        report.failures.push("NaN or infinity in the output".into());
    }
    report.sound = if instrument {
        format!("peak {:.3}", peak(&out))
    } else {
        let (i, o) = (rms(&input), rms(&out));
        let change = max_diff(&input, &out);
        format!("rms {:.3}->{:.3}{}", i, o, if change < 1e-6 { " (passes)" } else { "" })
    };
    if instrument && peak(&out) < 1e-4 && !SILENT_BY_DESIGN.contains(&found.name.as_str()) {
        report.failures.push("silent after a note".into());
    }

    // A control turned, then saved, then restored into a fresh instance.
    let Some(index) = control_to_turn(&plain.params) else {
        report.control = "none".into();
        report.state = "n/a".into();
        put_away(plain);
        return finish(report, before);
    };
    let default = plain.params[index].default;
    let target: f32 = if default > 0.5 { 0.0 } else { 1.0 };
    let mut turned = load(found, Saved::default()).expect("a second instance loads");
    turned.engine.set(index, target);
    settle(&mut turned.engine);
    let heard = live::values(turned.key).map(|v| v[index]);
    let Some((state, controller)) = live::save_state(turned.key) else {
        report.failures.push("would not save its state".into());
        put_away(plain);
        put_away(turned);
        return finish(report, before);
    };
    let turned_out = render(&mut turned.engine, instrument, 120.0).out;
    let name = &plain.params[index].name;
    let changed = max_diff(&out, &turned_out) > 1e-5;
    report.control = match heard {
        Some(v) if (v - f64::from(target)).abs() < 0.02 => format!("{name}: {}", if changed { "heard" } else { "set, inaudible" }),
        Some(v) => format!("{name}: panel reads {v:.2}, not {target}{}", if changed { " (sound changed)" } else { "" }),
        None => format!("{name}: no value"),
    };

    match load(found, Saved { state: &state, controller: &controller }) {
        Err(why) => report.failures.push(format!("refused its own saved state: {why}")),
        Ok(mut restored) => {
            let back = live::values(restored.key).map(|v| v[index]);
            settle(&mut restored.engine);
            let restored_out = render(&mut restored.engine, instrument, 120.0).out;
            let diff = max_diff(&turned_out, &restored_out);
            report.state = if diff < 1e-6 {
                "identical".into()
            } else {
                // A plugin with noise or free-running randomness differs from
                // itself: a second plain run says whether it is that.
                let mut again = load(found, Saved::default()).expect("loads");
                settle(&mut again.engine);
                let again_out = render(&mut again.engine, instrument, 120.0).out;
                put_away(again);
                if max_diff(&out, &again_out) > 1e-6 {
                    format!("differs {diff:.1e} (not deterministic)")
                } else {
                    report.failures.push(format!("restored output differs by {diff:.1e}"));
                    format!("DIFFERS {diff:.1e}")
                }
            };
            if back.is_some_and(|b| heard.is_some_and(|h| (b - h).abs() > 1e-6)) {
                report.failures.push(format!("the panel read {heard:?} before saving and {back:?} after restoring"));
            }
            put_away(restored);
        }
    }
    put_away(plain);
    put_away(turned);
    finish(report, before)
}

fn finish(mut report: Report, before: usize) -> Report {
    if live::count() != before {
        report.failures.push(format!("{} instances left behind", live::count() - before));
    }
    report
}

/// Every class of every bundle: loaded, played, turned, saved, restored and
/// put away, with a line each.
#[test]
#[ignore = "needs a built VST3 SDK: PHOSPHOR_VST3_SDK_PLUGINS"]
fn sdk_every_plugin() {
    let Some(folder) = sdk_folder() else { return };
    home();
    let classes = every_class(&folder);
    assert!(!classes.is_empty(), "no plugins in {}", folder.display());
    println!("{:<34} {:<4} {:>4} {:>5} {:<26} {:<34} {:<26} {:>6}  failures", "plugin", "kind", "ctl", "lat", "sound", "control", "state", "allocs");
    let mut failed = 0;
    for found in &classes {
        let r = check(found);
        let name: String = r.name.chars().take(34).collect();
        let control: String = r.control.chars().take(34).collect();
        println!(
            "{:<34} {:<4} {:>4} {:>5} {:<26} {:<34} {:<26} {:>6}  {}",
            name,
            r.kind,
            r.params,
            r.latency,
            r.sound,
            control,
            r.state,
            r.allocations,
            r.failures.join("; ")
        );
        let known = PLUGIN_FAULTS.iter().find(|(name, _)| *name == r.name);
        match (r.failures.is_empty(), known) {
            (false, Some((_, why))) => println!("    (the plugin's own fault: {why})"),
            (false, None) => failed += 1,
            _ => {}
        }
    }
    println!("{} plugins, {failed} with failures of the host's", classes.len());
    assert_eq!(failed, 0, "plugins failed");
}

/// The scan reads every class's name the same from `moduleinfo.json` and
/// from the binary, Unicode included.
#[test]
#[ignore = "needs a built VST3 SDK: PHOSPHOR_VST3_SDK_PLUGINS"]
fn sdk_names_read_the_same_from_the_file_and_the_binary() {
    let Some(folder) = sdk_folder() else { return };
    for found in every_class(&folder) {
        let binary = crate::vst::scan_binary(&found.path).expect("the binary scans");
        let same = binary.iter().find(|b| b.id == found.id).unwrap_or_else(|| panic!("{} is in its binary", found.name));
        assert_eq!((&same.name, same.instrument), (&found.name, found.instrument), "{}", found.path.display());
    }
    let utf16 = class(&folder, "UTF16Name öüäéèê-やあ-مرحبًا");
    assert_eq!(utf16.id, "04F0CA5C1A1650F69F2EE4F3C216D8B5");
}

/// SyncDelay's delay time, in samples, set to a quarter note: where the
/// echo of one click lands. Its output is the echo alone.
fn echo_at(found: &Found, bpm: f64) -> Option<usize> {
    let mut hosted = load(found, Saved::default()).expect("loads");
    // Its "Delay" is a list of 18 note values; the third is a quarter.
    let delay = hosted.params.iter().position(|p| p.name == "Delay").expect("a Delay control");
    hosted.engine.set(delay, 2.5 / 18.0);
    let mut left = vec![0.0f32; BLOCK];
    let mut right = vec![0.0f32; BLOCK];
    let mut heard = None;
    for n in 0..(2 * RATE as usize / BLOCK) {
        left.fill(0.0);
        right.fill(0.0);
        if n == 0 {
            left[0] = 1.0;
            right[0] = 1.0;
        }
        hosted.engine.block(&mut left, &mut right, &[], &rolling(n, bpm));
        if heard.is_none() {
            heard = left.iter().position(|s| s.abs() > 0.1).map(|i| n * BLOCK + i);
        }
    }
    put_away(hosted);
    heard
}

/// SyncDelay follows the tempo Phosphor passes it: half the tempo, twice
/// the delay.
#[test]
#[ignore = "needs a built VST3 SDK: PHOSPHOR_VST3_SDK_PLUGINS"]
fn sdk_sync_delay_follows_the_tempo() {
    let Some(folder) = sdk_folder() else { return };
    home();
    let sync = class(&folder, "SyncDelay");
    let fast = echo_at(&sync, 120.0).expect("an echo at 120");
    let slow = echo_at(&sync, 60.0).expect("an echo at 60");
    println!("SyncDelay echo: {fast} samples at 120 bpm, {slow} at 60 bpm");
    // A quarter note: half a second at 120, a second at 60.
    assert_eq!((fast, slow), (24_000, 48_000));
}

/// The level of a C major chord a little after `released` of its notes
/// are let go.
fn chord_after_release(found: &Found, released: &[u8]) -> f64 {
    let mut hosted = load(found, Saved::default()).expect("loads");
    let mut left = vec![0.0f32; BLOCK];
    let mut right = vec![0.0f32; BLOCK];
    let mut tail = Vec::new();
    for n in 0..40 {
        left.fill(0.0);
        right.fill(0.0);
        let midi: Vec<MidiEvent> = match n {
            0 => [60, 64, 67].iter().map(|&key| MidiEvent { sample_offset: 0, status: 0x90, data1: key, data2: 100 }).collect(),
            10 => released.iter().map(|&key| MidiEvent { sample_offset: 0, status: 0x80, data1: key, data2: 0 }).collect(),
            _ => Vec::new(),
        };
        hosted.engine.block(&mut left, &mut right, &midi, &rolling(n, 120.0));
        if n >= 30 {
            tail.extend_from_slice(&left);
        }
    }
    put_away(hosted);
    rms(&tail)
}

/// Letting go of one note of a chord stops that note, not the chord.
#[test]
#[ignore = "needs a built VST3 SDK: PHOSPHOR_VST3_SDK_PLUGINS"]
fn sdk_a_chord_keeps_its_other_notes_when_one_is_let_go() {
    let Some(folder) = sdk_folder() else { return };
    home();
    for name in ["mda JX10", "mda DX10", "mda Piano", "mda EPiano", "Note Expression Synth"] {
        let synth = class(&folder, name);
        let held = chord_after_release(&synth, &[]);
        let one_off = chord_after_release(&synth, &[60]);
        let all_off = chord_after_release(&synth, &[60, 64, 67]);
        println!("{name}: chord held {held:.4}, one note let go {one_off:.4}, all let go {all_off:.4}");
        // Two notes of three still sounding: well above the chord's own
        // release, whatever the patch's release time.
        assert!(one_off - all_off > 0.3 * (held - all_off), "{name}: one note let go took the chord with it");
    }
}

/// A render tells plugins it runs offline: the SDK's prefetch test plays at
/// full level live and at an eighth offline (its own way of showing which
/// mode it was told).
#[test]
#[ignore = "needs a built VST3 SDK: PHOSPHOR_VST3_SDK_PLUGINS"]
fn sdk_a_render_runs_plugins_offline() {
    let Some(folder) = sdk_folder() else { return };
    let prefetch = class(&folder, "Test Prefetchable Support");
    for (offline, gain) in [(false, 1.0), (true, 0.125)] {
        live::set_audio_config(AudioConfig { sample_rate: RATE, max_block: BLOCK, offline });
        let mut hosted = load(&prefetch, Saved::default()).expect("loads");
        let run = render(&mut hosted.engine, false, 120.0);
        let ratio = rms(&run.out) / rms(&run.input);
        println!("Prefetchable, offline {offline}: level {ratio:.3}");
        assert!((ratio - gain).abs() < 1e-3, "offline {offline}: {ratio}");
        put_away(hosted);
    }
    home();
}

/// ADelay reports the delay it adds, and Phosphor carries it to the engine.
#[test]
#[ignore = "needs a built VST3 SDK: PHOSPHOR_VST3_SDK_PLUGINS"]
fn sdk_adelay_reports_its_latency() {
    let Some(folder) = sdk_folder() else { return };
    home();
    let adelay = class(&folder, "ADelay");
    let hosted = load(&adelay, Saved::default()).expect("loads");
    let Engine::Effect(fx) = &hosted.engine else { panic!("ADelay is an effect") };
    println!("ADelay latency: {} (engine sees {})", hosted.latency, fx.latency());
    assert_eq!(fx.latency(), hosted.latency as usize);
    assert_eq!(live::latency(hosted.key), Some(hosted.latency));
    put_away(hosted);
}

/// What Host Checker's processor found, as it tells its controller: each
/// problem's number and how often it happened.
#[derive(Default)]
struct Recorder {
    seen: RefCell<Vec<(i64, i64)>>,
}

impl Class for Recorder {
    type Interfaces = (IConnectionPoint,);
}

impl IConnectionPointTrait for Recorder {
    unsafe fn connect(&self, _other: *mut IConnectionPoint) -> tresult {
        kResultOk
    }

    unsafe fn disconnect(&self, _other: *mut IConnectionPoint) -> tresult {
        kResultOk
    }

    unsafe fn notify(&self, message: *mut IMessage) -> tresult {
        let Some(message) = (unsafe { ComRef::from_raw(message) }) else { return kResultOk };
        let id = unsafe { message.getMessageID() };
        if id.is_null() || unsafe { std::ffi::CStr::from_ptr(id) }.to_bytes() != b"LogEvent" {
            return kResultOk;
        }
        if let Some(list) = unsafe { ComRef::from_raw(message.getAttributes()) } {
            let (mut id, mut count) = (0i64, 0i64);
            unsafe {
                list.getInt(c"ID".as_ptr(), &mut id);
                list.getInt(c"Count".as_ptr(), &mut count);
            }
            self.seen.borrow_mut().push((id, count));
        }
        kResultOk
    }
}

/// Host Checker's list of what it checks, read from its own `logevents.h`
/// in the SDK the plugins were built from: each check's severity and
/// words, at the index the processor reports it by.
fn host_checks(folder: &std::path::Path) -> Vec<String> {
    let header = folder.join("../../../public.sdk/samples/vst/hostchecker/source/logevents.h");
    let text = std::fs::read_to_string(header).unwrap_or_default();
    text.lines()
        .map(str::trim_start)
        .filter(|l| l.starts_with("LOG_DEF"))
        .map(|l| {
            let severity = l.split(',').nth(2).unwrap_or("").trim().trim_start_matches("LOG_");
            let words = l.split('"').nth(1).unwrap_or("");
            format!("{severity}: {words}")
        })
        .collect()
}

/// Host Checker, hosted by Phosphor and played like a track: everything
/// its processor flags, read from the messages it sends its controller.
#[test]
#[ignore = "needs a built VST3 SDK: PHOSPHOR_VST3_SDK_PLUGINS"]
fn sdk_host_checker_finds_nothing_wrong() {
    let Some(folder) = sdk_folder() else { return };
    home();
    let checks = host_checks(&folder);
    assert!(!checks.is_empty(), "Host Checker's logevents.h is beside the build");
    let checker = class(&folder, "VST3 Host Checker");
    let hosted = load(&checker, Saved::default()).expect("loads");
    let mut engine = hosted.engine;
    // Notes on two channels, a control turned, the song rolling and then
    // stopped, and a short block: the shapes a track's blocks take.
    let mut left = vec![0.0f32; BLOCK];
    let mut right = vec![0.0f32; BLOCK];
    for n in 0..60 {
        let mut midi = Vec::new();
        if n % 10 == 0 {
            midi.push(MidiEvent { sample_offset: 5, status: 0x90, data1: 60, data2: 100 });
            midi.push(MidiEvent { sample_offset: 6, status: 0x91, data1: 64, data2: 100 });
        }
        if n % 10 == 5 {
            midi.push(MidiEvent { sample_offset: 0, status: 0x80, data1: 60, data2: 0 });
            midi.push(MidiEvent { sample_offset: 1, status: 0x81, data1: 64, data2: 0 });
        }
        if n == 20 {
            engine.set(0, 0.5);
        }
        let transport = if n < 40 { rolling(n, 120.0) } else { TransportInfo { playing: false, ..rolling(40, 120.0) } };
        let frames = if n == 50 { 100 } else { BLOCK };
        engine.block(&mut left[..frames], &mut right[..frames], &midi, &transport);
    }
    if let Engine::Instrument(synth) = &mut engine {
        synth.release();
    }
    // Deactivating makes the processor send what it found; a recorder
    // standing in for the controller hears it.
    let recorder = ComWrapper::new(Recorder::default());
    let recorder_ptr = recorder.as_com_ref::<IConnectionPoint>().expect("a connection point").as_ptr();
    live::with_main(hosted.key, |main| {
        let live::Main::Vst3(main) = main else { panic!("a VST3") };
        let (component, controller, connected) = main.halves_for_tests();
        // Its score of the host's features, which its controller keeps as a
        // read-only control (number 1005, `kScoreTag`).
        if let Some(controller) = controller {
            println!("host checker score: {:.0}%", unsafe { controller.getParamNormalized(1005) } * 100.0);
        }
        let (processor_side, controller_side) = connected.expect("Host Checker's halves are connected");
        unsafe {
            processor_side.disconnect(controller_side.as_ptr());
            processor_side.connect(recorder_ptr);
            component.setActive(0);
            processor_side.disconnect(recorder_ptr);
            processor_side.connect(controller_side.as_ptr());
            component.setActive(1);
        }
    });
    let seen = recorder.seen.borrow().clone();
    let mut problems = Vec::new();
    for (id, count) in &seen {
        let what = checks.get(*id as usize).map_or("unknown", String::as_str);
        println!("host checker: #{id} x{count}: {what}");
        if what.starts_with("ERR") || what.starts_with("WARN") {
            problems.push(format!("#{id} {what}"));
        }
    }
    drop(engine);
    live::service();
    assert!(problems.is_empty(), "Host Checker flagged: {problems:#?}");
}
