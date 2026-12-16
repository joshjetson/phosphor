//! A tiny CLAP for Phosphor's own tests: three plugins in one file, every
//! one of them exactly predictable, so a test can say what a block of
//! output must be and a render can be held sample for sample to playback.
//!
//! * **Test Sine** — an instrument: a plain sine per held note, eight voices,
//!   with a `level` control and a stepped `octave`.
//! * **Test Gain** — an effect: a gain in decibels.
//! * **Test Delay** — an effect that delays its input by exactly
//!   [`DELAY_LATENCY`] samples and says so through the latency extension.
//!
//! Written against the raw C interface (`clap-sys`) rather than a plugin
//! framework, so that what the host is tested against is the standard
//! itself. Its state is its controls, saved as a tag and little-endian
//! numbers, which is enough to tell a restored plugin from a fresh one.

#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr};
use std::ptr::{null, null_mut};

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::{
    clap_event_header, clap_event_midi, clap_event_note, clap_event_param_value, clap_input_events,
    clap_output_events, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_MIDI, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON,
    CLAP_EVENT_PARAM_VALUE,
};
use clap_sys::ext::audio_ports::{
    clap_audio_port_info, clap_plugin_audio_ports, CLAP_AUDIO_PORT_IS_MAIN, CLAP_EXT_AUDIO_PORTS, CLAP_PORT_STEREO,
};
use clap_sys::ext::latency::{clap_plugin_latency, CLAP_EXT_LATENCY};
use clap_sys::ext::note_ports::{
    clap_note_port_info, clap_plugin_note_ports, CLAP_EXT_NOTE_PORTS, CLAP_NOTE_DIALECT_CLAP, CLAP_NOTE_DIALECT_MIDI,
};
use clap_sys::ext::params::{
    clap_param_info, clap_plugin_params, CLAP_EXT_PARAMS, CLAP_PARAM_IS_AUTOMATABLE, CLAP_PARAM_IS_STEPPED,
};
use clap_sys::ext::state::{clap_plugin_state, CLAP_EXT_STATE};
use clap_sys::factory::plugin_factory::{clap_plugin_factory, CLAP_PLUGIN_FACTORY_ID};
use clap_sys::host::clap_host;
use clap_sys::id::CLAP_INVALID_ID;
use clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use clap_sys::process::{clap_process, clap_process_status, CLAP_PROCESS_CONTINUE};
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;

/// The instrument's id.
pub const SINE_ID: &str = "audio.phosphor.test.sine";
/// The gain's id.
pub const GAIN_ID: &str = "audio.phosphor.test.gain";
/// The delay's id.
pub const DELAY_ID: &str = "audio.phosphor.test.delay";
/// How far the delay delays, and the latency it reports.
pub const DELAY_LATENCY: u32 = 64;

/// The built library, for a test that hosts it: found beside the running
/// test binary, where Cargo puts a dependency's build.
#[must_use]
pub fn library() -> Option<std::path::PathBuf> {
    let name = format!("{}phosphor_test_plugin{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).take(3).map(|dir| dir.join(&name)).find(|p| p.is_file())
}

/// The library copied into `dir` as a `.clap` file, the way a plugin is
/// installed — what a scan of `dir` finds.
///
/// # Panics
///
/// When the library has not been built or cannot be copied: a test that
/// asked for it cannot go on without it.
#[must_use]
pub fn install_into(dir: &std::path::Path) -> std::path::PathBuf {
    let library = library().expect("the test plugin is built before the tests that host it");
    std::fs::create_dir_all(dir).expect("a folder for the test plugin");
    let path = dir.join("Phosphor Test.clap");
    std::fs::copy(&library, &path).expect("the test plugin copies");
    path
}

/// What starts a saved state, so a blob from anything else is refused.
const STATE_TAG: &[u8; 8] = b"PHOSTEST";
const VOICES: usize = 8;

// ── What the plugins are ──

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Sine,
    Gain,
    Delay,
}

struct ParamSpec {
    name: &'static CStr,
    min: f64,
    max: f64,
    default: f64,
    stepped: bool,
}

const SINE_PARAMS: [ParamSpec; 2] = [
    ParamSpec { name: c"level", min: 0.0, max: 1.0, default: 0.5, stepped: false },
    ParamSpec { name: c"octave", min: -2.0, max: 2.0, default: 0.0, stepped: true },
];
const GAIN_PARAMS: [ParamSpec; 1] = [ParamSpec { name: c"gain", min: -24.0, max: 12.0, default: 0.0, stepped: false }];
const DELAY_PARAMS: [ParamSpec; 1] = [ParamSpec { name: c"mix", min: 0.0, max: 1.0, default: 1.0, stepped: false }];

impl Kind {
    fn params(self) -> &'static [ParamSpec] {
        match self {
            Self::Sine => &SINE_PARAMS,
            Self::Gain => &GAIN_PARAMS,
            Self::Delay => &DELAY_PARAMS,
        }
    }

    fn descriptor(self) -> &'static clap_plugin_descriptor {
        &DESCRIPTORS.0[self as usize]
    }

    fn from_id(id: &CStr) -> Option<Self> {
        [Self::Sine, Self::Gain, Self::Delay].into_iter().find(|k| {
            // SAFETY: the descriptors' ids are static C strings.
            let own = unsafe { CStr::from_ptr(k.descriptor().id) };
            own == id
        })
    }
}

/// Raw pointers in a static: safe because they only ever point at other
/// statics, which nothing writes.
struct Shared<T>(T);
// SAFETY: see above — immutable data behind the pointers.
unsafe impl<T> Sync for Shared<T> {}

static SINE_FEATURES: Shared<[*const c_char; 3]> = Shared([c"instrument".as_ptr(), c"synthesizer".as_ptr(), null()]);
static FX_FEATURES: Shared<[*const c_char; 2]> = Shared([c"audio-effect".as_ptr(), null()]);

const fn descriptor(id: &'static CStr, name: &'static CStr, features: *const *const c_char) -> clap_plugin_descriptor {
    clap_plugin_descriptor {
        clap_version: CLAP_VERSION,
        id: id.as_ptr(),
        name: name.as_ptr(),
        vendor: c"Phosphor".as_ptr(),
        url: c"".as_ptr(),
        manual_url: c"".as_ptr(),
        support_url: c"".as_ptr(),
        version: c"1.0.0".as_ptr(),
        description: c"A test fixture".as_ptr(),
        features,
    }
}

static DESCRIPTORS: Shared<[clap_plugin_descriptor; 3]> = Shared([
    descriptor(c"audio.phosphor.test.sine", c"Test Sine", SINE_FEATURES.0.as_ptr()),
    descriptor(c"audio.phosphor.test.gain", c"Test Gain", FX_FEATURES.0.as_ptr()),
    descriptor(c"audio.phosphor.test.delay", c"Test Delay", FX_FEATURES.0.as_ptr()),
]);

// ── One instance ──

#[derive(Clone, Copy, Default)]
struct Voice {
    key: i16,
    on: bool,
    velocity: f64,
    phase: f64,
}

#[repr(C)]
struct Instance {
    /// First, so a `*const clap_plugin` is a pointer to the instance too.
    plugin: clap_plugin,
    kind: Kind,
    values: [f64; 2],
    rate: f64,
    voices: [Voice; VOICES],
    /// The delay line, built when the plugin is activated.
    line: Vec<[f32; 2]>,
    at: usize,
}

unsafe fn instance<'a>(plugin: *const clap_plugin) -> &'a mut Instance {
    // SAFETY: every plugin this file hands out is the first field of a boxed
    // `Instance`, and the host calls one instance from one thread at a time.
    unsafe { &mut *(plugin as *mut Instance) }
}

unsafe extern "C" fn init(_plugin: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn destroy(plugin: *const clap_plugin) {
    // SAFETY: made by `Box::into_raw` in `create_plugin`, destroyed once.
    drop(unsafe { Box::from_raw(plugin as *mut Instance) });
}

unsafe extern "C" fn activate(plugin: *const clap_plugin, rate: f64, _min: u32, _max: u32) -> bool {
    let me = unsafe { instance(plugin) };
    me.rate = rate;
    me.line = vec![[0.0; 2]; DELAY_LATENCY as usize];
    me.at = 0;
    true
}

unsafe extern "C" fn deactivate(_plugin: *const clap_plugin) {}

unsafe extern "C" fn start_processing(_plugin: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn stop_processing(_plugin: *const clap_plugin) {}

unsafe extern "C" fn reset(plugin: *const clap_plugin) {
    let me = unsafe { instance(plugin) };
    me.voices = [Voice::default(); VOICES];
    me.line.iter_mut().for_each(|s| *s = [0.0; 2]);
}

impl Instance {
    fn note_on(&mut self, key: i16, velocity: f64) {
        let slot = self.voices.iter().position(|v| !v.on).unwrap_or(0);
        self.voices[slot] = Voice { key, on: true, velocity, phase: 0.0 };
    }

    fn note_off(&mut self, key: i16) {
        for voice in self.voices.iter_mut().filter(|v| v.on && v.key == key) {
            voice.on = false;
        }
    }

    unsafe fn event(&mut self, header: *const clap_event_header) {
        let header_ref = unsafe { &*header };
        if header_ref.space_id != CLAP_CORE_EVENT_SPACE_ID {
            return;
        }
        match header_ref.type_ {
            CLAP_EVENT_NOTE_ON | CLAP_EVENT_NOTE_OFF => {
                let note = unsafe { &*(header as *const clap_event_note) };
                if header_ref.type_ == CLAP_EVENT_NOTE_ON {
                    self.note_on(note.key, note.velocity);
                } else {
                    self.note_off(note.key);
                }
            }
            CLAP_EVENT_MIDI => {
                let midi = unsafe { &*(header as *const clap_event_midi) };
                let [status, key, velocity] = midi.data;
                match status & 0xF0 {
                    0x90 if velocity > 0 => self.note_on(i16::from(key), f64::from(velocity) / 127.0),
                    0x80 | 0x90 => self.note_off(i16::from(key)),
                    _ => {}
                }
            }
            CLAP_EVENT_PARAM_VALUE => {
                let change = unsafe { &*(header as *const clap_event_param_value) };
                if let Some(slot) = self.values.get_mut(change.param_id as usize) {
                    *slot = change.value;
                }
            }
            _ => {}
        }
    }

    /// One frame of the plugin's output from one frame of input.
    fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        match self.kind {
            Kind::Sine => {
                let level = self.values[0];
                let octave = self.values[1].round();
                let mut sum = 0.0;
                for voice in self.voices.iter_mut().filter(|v| v.on) {
                    let hz = 440.0 * 2f64.powf((f64::from(voice.key) - 69.0 + 12.0 * octave) / 12.0);
                    sum += (voice.phase * std::f64::consts::TAU).sin() * voice.velocity * level * 0.25;
                    voice.phase = (voice.phase + hz / self.rate).fract();
                }
                [sum as f32; 2]
            }
            Kind::Gain => {
                let gain = 10f64.powf(self.values[0] / 20.0) as f32;
                [input[0] * gain, input[1] * gain]
            }
            Kind::Delay => {
                let mix = self.values[0] as f32;
                let out = self.line[self.at];
                self.line[self.at] = input;
                self.at = (self.at + 1) % self.line.len();
                [out[0] * mix + input[0] * (1.0 - mix), out[1] * mix + input[1] * (1.0 - mix)]
            }
        }
    }
}

unsafe extern "C" fn process(plugin: *const clap_plugin, process: *const clap_process) -> clap_process_status {
    let me = unsafe { instance(plugin) };
    let process = unsafe { &*process };
    let frames = process.frames_count as usize;
    let events = unsafe { &*process.in_events };
    let count = unsafe { events.size.map_or(0, |size| size(events)) };
    let mut next = 0;

    let channel = |buffers: *const clap_audio_buffer, count: u32, ch: usize| -> Option<*mut f32> {
        if count == 0 || buffers.is_null() {
            return None;
        }
        let buffer = unsafe { &*buffers };
        if buffer.data32.is_null() || buffer.channel_count == 0 {
            return None;
        }
        let ch = ch.min(buffer.channel_count as usize - 1);
        Some(unsafe { *buffer.data32.add(ch) })
    };
    let ins = [channel(process.audio_inputs, process.audio_inputs_count, 0), channel(process.audio_inputs, process.audio_inputs_count, 1)];
    let outs = [channel(process.audio_outputs, process.audio_outputs_count, 0), channel(process.audio_outputs, process.audio_outputs_count, 1)];

    for i in 0..frames {
        while next < count {
            let header = unsafe { events.get.map_or(null(), |get| get(events, next)) };
            if header.is_null() || unsafe { (*header).time } as usize > i {
                break;
            }
            unsafe { me.event(header) };
            next += 1;
        }
        let input = [
            ins[0].map_or(0.0, |p| unsafe { *p.add(i) }),
            ins[1].map_or(0.0, |p| unsafe { *p.add(i) }),
        ];
        let out = me.frame(input);
        for (ch, p) in outs.iter().enumerate() {
            if let Some(p) = p {
                unsafe { *p.add(i) = out[ch] };
            }
        }
    }
    while next < count {
        let header = unsafe { events.get.map_or(null(), |get| get(events, next)) };
        if !header.is_null() {
            unsafe { me.event(header) };
        }
        next += 1;
    }
    CLAP_PROCESS_CONTINUE
}

unsafe extern "C" fn on_main_thread(_plugin: *const clap_plugin) {}

// ── Extensions ──

unsafe extern "C" fn get_extension(plugin: *const clap_plugin, id: *const c_char) -> *const c_void {
    let me = unsafe { instance(plugin) };
    let id = unsafe { CStr::from_ptr(id) };
    if id == CLAP_EXT_PARAMS {
        return (&PARAMS as *const clap_plugin_params).cast();
    }
    if id == CLAP_EXT_STATE {
        return (&STATE as *const clap_plugin_state).cast();
    }
    if id == CLAP_EXT_AUDIO_PORTS {
        return (&AUDIO_PORTS as *const clap_plugin_audio_ports).cast();
    }
    if id == CLAP_EXT_NOTE_PORTS && me.kind == Kind::Sine {
        return (&NOTE_PORTS as *const clap_plugin_note_ports).cast();
    }
    if id == CLAP_EXT_LATENCY && me.kind == Kind::Delay {
        return (&LATENCY as *const clap_plugin_latency).cast();
    }
    null()
}

static PARAMS: clap_plugin_params = clap_plugin_params {
    count: Some(params_count),
    get_info: Some(params_info),
    get_value: Some(params_value),
    value_to_text: Some(params_to_text),
    text_to_value: Some(params_from_text),
    flush: Some(params_flush),
};

unsafe extern "C" fn params_count(plugin: *const clap_plugin) -> u32 {
    unsafe { instance(plugin) }.kind.params().len() as u32
}

unsafe extern "C" fn params_info(plugin: *const clap_plugin, index: u32, info: *mut clap_param_info) -> bool {
    let Some(spec) = unsafe { instance(plugin) }.kind.params().get(index as usize) else { return false };
    let info = unsafe { &mut *info };
    info.id = index;
    info.flags = CLAP_PARAM_IS_AUTOMATABLE | if spec.stepped { CLAP_PARAM_IS_STEPPED } else { 0 };
    info.cookie = null_mut();
    write_name(&mut info.name, spec.name);
    info.module[0] = 0;
    info.min_value = spec.min;
    info.max_value = spec.max;
    info.default_value = spec.default;
    true
}

unsafe extern "C" fn params_value(plugin: *const clap_plugin, id: u32, out: *mut f64) -> bool {
    let me = unsafe { instance(plugin) };
    if (id as usize) >= me.kind.params().len() {
        return false;
    }
    unsafe { *out = me.values[id as usize] };
    true
}

unsafe extern "C" fn params_to_text(plugin: *const clap_plugin, id: u32, value: f64, out: *mut c_char, capacity: u32) -> bool {
    let me = unsafe { instance(plugin) };
    let text = match (me.kind, id) {
        (Kind::Gain, 0) => format!("{value:.1} dB"),
        (Kind::Sine, 1) => format!("{:+}", value.round() as i32),
        _ => format!("{:.0}%", value * 100.0),
    };
    let bytes = text.as_bytes();
    if capacity == 0 {
        return false;
    }
    let n = bytes.len().min(capacity as usize - 1);
    for (i, &b) in bytes[..n].iter().enumerate() {
        unsafe { *out.add(i) = b as c_char };
    }
    unsafe { *out.add(n) = 0 };
    true
}

unsafe extern "C" fn params_from_text(_plugin: *const clap_plugin, _id: u32, _text: *const c_char, _out: *mut f64) -> bool {
    false
}

unsafe extern "C" fn params_flush(plugin: *const clap_plugin, events: *const clap_input_events, _out: *const clap_output_events) {
    let me = unsafe { instance(plugin) };
    let events = unsafe { &*events };
    let count = unsafe { events.size.map_or(0, |size| size(events)) };
    for index in 0..count {
        let header = unsafe { events.get.map_or(null(), |get| get(events, index)) };
        if !header.is_null() {
            unsafe { me.event(header) };
        }
    }
}

fn write_name<const N: usize>(into: &mut [c_char; N], name: &CStr) {
    let bytes = name.to_bytes();
    let n = bytes.len().min(N - 1);
    for (slot, &b) in into.iter_mut().zip(&bytes[..n]) {
        *slot = b as c_char;
    }
    into[n] = 0;
}

static STATE: clap_plugin_state = clap_plugin_state { save: Some(state_save), load: Some(state_load) };

unsafe extern "C" fn state_save(plugin: *const clap_plugin, stream: *const clap_ostream) -> bool {
    let me = unsafe { instance(plugin) };
    let mut bytes = STATE_TAG.to_vec();
    for value in me.values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let stream = unsafe { &*stream };
    let Some(write) = stream.write else { return false };
    let mut sent = 0;
    while sent < bytes.len() {
        let n = unsafe { write(stream, bytes[sent..].as_ptr().cast(), (bytes.len() - sent) as u64) };
        if n <= 0 {
            return false;
        }
        sent += n as usize;
    }
    true
}

unsafe extern "C" fn state_load(plugin: *const clap_plugin, stream: *const clap_istream) -> bool {
    let me = unsafe { instance(plugin) };
    let stream = unsafe { &*stream };
    let Some(read) = stream.read else { return false };
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64];
    loop {
        let n = unsafe { read(stream, chunk.as_mut_ptr().cast(), chunk.len() as u64) };
        if n <= 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n as usize]);
    }
    if bytes.len() != 8 + 16 || &bytes[..8] != STATE_TAG {
        return false;
    }
    for (i, value) in me.values.iter_mut().enumerate() {
        let at = 8 + i * 8;
        *value = f64::from_le_bytes(bytes[at..at + 8].try_into().unwrap_or_default());
    }
    true
}

static AUDIO_PORTS: clap_plugin_audio_ports = clap_plugin_audio_ports { count: Some(audio_ports_count), get: Some(audio_ports_get) };

unsafe extern "C" fn audio_ports_count(plugin: *const clap_plugin, is_input: bool) -> u32 {
    u32::from(!(is_input && unsafe { instance(plugin) }.kind == Kind::Sine))
}

unsafe extern "C" fn audio_ports_get(plugin: *const clap_plugin, index: u32, is_input: bool, info: *mut clap_audio_port_info) -> bool {
    if index != 0 || unsafe { audio_ports_count(plugin, is_input) } == 0 {
        return false;
    }
    let info = unsafe { &mut *info };
    info.id = 0;
    write_name(&mut info.name, if is_input { c"in" } else { c"out" });
    info.flags = CLAP_AUDIO_PORT_IS_MAIN;
    info.channel_count = 2;
    info.port_type = CLAP_PORT_STEREO.as_ptr();
    info.in_place_pair = CLAP_INVALID_ID;
    true
}

static NOTE_PORTS: clap_plugin_note_ports = clap_plugin_note_ports { count: Some(note_ports_count), get: Some(note_ports_get) };

unsafe extern "C" fn note_ports_count(_plugin: *const clap_plugin, is_input: bool) -> u32 {
    u32::from(is_input)
}

unsafe extern "C" fn note_ports_get(_plugin: *const clap_plugin, index: u32, is_input: bool, info: *mut clap_note_port_info) -> bool {
    if index != 0 || !is_input {
        return false;
    }
    let info = unsafe { &mut *info };
    info.id = 0;
    info.supported_dialects = CLAP_NOTE_DIALECT_CLAP | CLAP_NOTE_DIALECT_MIDI;
    info.preferred_dialect = CLAP_NOTE_DIALECT_CLAP;
    write_name(&mut info.name, c"notes");
    true
}

static LATENCY: clap_plugin_latency = clap_plugin_latency { get: Some(latency_get) };

unsafe extern "C" fn latency_get(_plugin: *const clap_plugin) -> u32 {
    DELAY_LATENCY
}

// ── The factory and the entry ──

unsafe extern "C" fn factory_count(_factory: *const clap_plugin_factory) -> u32 {
    DESCRIPTORS.0.len() as u32
}

unsafe extern "C" fn factory_descriptor(_factory: *const clap_plugin_factory, index: u32) -> *const clap_plugin_descriptor {
    DESCRIPTORS.0.get(index as usize).map_or(null(), |d| d as *const _)
}

unsafe extern "C" fn factory_create(_factory: *const clap_plugin_factory, _host: *const clap_host, id: *const c_char) -> *const clap_plugin {
    let Some(kind) = Kind::from_id(unsafe { CStr::from_ptr(id) }) else { return null() };
    let mut values = [0.0; 2];
    for (value, spec) in values.iter_mut().zip(kind.params()) {
        *value = spec.default;
    }
    let boxed = Box::new(Instance {
        plugin: clap_plugin {
            desc: kind.descriptor(),
            plugin_data: null_mut(),
            init: Some(init),
            destroy: Some(destroy),
            activate: Some(activate),
            deactivate: Some(deactivate),
            start_processing: Some(start_processing),
            stop_processing: Some(stop_processing),
            reset: Some(reset),
            process: Some(process),
            get_extension: Some(get_extension),
            on_main_thread: Some(on_main_thread),
        },
        kind,
        values,
        rate: 48_000.0,
        voices: [Voice::default(); VOICES],
        line: Vec::new(),
        at: 0,
    });
    Box::into_raw(boxed) as *const clap_plugin
}

static FACTORY: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: Some(factory_count),
    get_plugin_descriptor: Some(factory_descriptor),
    create_plugin: Some(factory_create),
};

unsafe extern "C" fn entry_init(_path: *const c_char) -> bool {
    true
}

unsafe extern "C" fn entry_deinit() {}

unsafe extern "C" fn entry_factory(id: *const c_char) -> *const c_void {
    if unsafe { CStr::from_ptr(id) } == CLAP_PLUGIN_FACTORY_ID {
        (&FACTORY as *const clap_plugin_factory).cast()
    } else {
        null()
    }
}

/// The one symbol a CLAP exports.
#[allow(non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
    clap_version: CLAP_VERSION,
    init: Some(entry_init),
    deinit: Some(entry_deinit),
    get_factory: Some(entry_factory),
};
