//! The test plugins as VST3 plugins, written the way most real ones are: a
//! component that makes the sound and a separate controller that knows the
//! controls, introduced by the host through connection points. Each keeps a
//! state of its own, so a host that loses either is caught. The controller
//! maps MIDI CC 7 to the first control, so a host's MIDI mapping is tested
//! too.

#![allow(non_snake_case)]

use std::cell::{Cell, UnsafeCell};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use vst3::Steinberg::Vst::{
    BusDirection, BusDirections, BusDirections_, BusInfo, BusInfo_, BusTypes_, CtrlNumber, Event_, IAudioProcessor,
    IAudioProcessorTrait, IComponent, IComponentHandler, IComponentTrait, IConnectionPoint, IConnectionPointTrait,
    IEditController, IEditControllerTrait, IEventList, IEventListTrait, IMessage, IMidiMapping, IMidiMappingTrait,
    IParamValueQueue, IParamValueQueueTrait, IParameterChanges, IParameterChangesTrait, IoMode, MediaType,
    MediaTypes, MediaTypes_, ParamID, ParameterInfo, ParameterInfo_, ProcessData, ProcessSetup, RoutingInfo,
    IProcessContextRequirements, IProcessContextRequirementsTrait, SpeakerArrangement, SpeakerArr, String128,
    SymbolicSampleSizes, SymbolicSampleSizes_, TChar,
};
use vst3::Steinberg::{
    kInvalidArgument, kNotImplemented, kResultFalse, kResultOk, kResultTrue, FIDString, FUnknown, IBStream,
    IBStreamTrait, IPlugView, IPluginBaseTrait, IPluginFactory, IPluginFactory2, IPluginFactory2Trait,
    IPluginFactoryTrait, PClassInfo, PClassInfo2, PClassInfo_, PFactoryInfo, TBool, TUID,
};
use vst3::{uid, Class, ComRef, ComWrapper};

use crate::{Dsp, Kind, DELAY_LATENCY};

/// The CC the controller maps to its first control.
pub const MAPPED_CC: i16 = 7;

/// A kind's component and controller class ids.
fn cids(kind: Kind) -> (TUID, TUID) {
    let n = Kind::ALL.iter().position(|&k| k == kind).unwrap_or(0) as u32;
    (uid(0x5048_4F53, 0x5445_5354, n, 1), uid(0x5048_4F53, 0x5445_5354, n, 2))
}

/// The id a host finds the kind's component by: its class id as 32 hex
/// digits.
#[must_use]
pub fn id(kind_name: &str) -> String {
    let n = match kind_name {
        "sine" => 0,
        "gain" => 1,
        _ => 2,
    };
    format!("50484F5354455354{n:08X}00000001")
}

fn copy_c(text: &str, field: &mut [c_char]) {
    let n = text.len().min(field.len() - 1);
    for (slot, &b) in field.iter_mut().zip(&text.as_bytes()[..n]) {
        *slot = b as c_char;
    }
    field[n] = 0;
}

fn copy_wide(text: &str, field: &mut [TChar]) {
    let (mut n, room) = (0, field.len() - 1);
    for (slot, unit) in field.iter_mut().zip(text.encode_utf16()).take(room) {
        *slot = unit as TChar;
        n += 1;
    }
    field[n] = 0;
}

fn read_stream(stream: *mut IBStream) -> Vec<u8> {
    let Some(stream) = (unsafe { ComRef::from_raw(stream) }) else { return Vec::new() };
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64];
    loop {
        let mut read = 0;
        let ok = unsafe { stream.read(chunk.as_mut_ptr().cast(), chunk.len() as i32, &mut read) };
        if ok != kResultOk || read <= 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read as usize]);
    }
    bytes
}

fn write_stream(stream: *mut IBStream, bytes: &[u8]) -> i32 {
    let Some(stream) = (unsafe { ComRef::from_raw(stream) }) else { return kInvalidArgument };
    let mut written = 0;
    unsafe { stream.write(bytes.as_ptr().cast_mut().cast(), bytes.len() as i32, &mut written) };
    if written as usize == bytes.len() { kResultOk } else { kResultFalse }
}

// ── The component ──

struct Component {
    /// The controls, in their own units, as bits: written by the host's
    /// main thread (state) and the audio thread (changes) alike.
    values: [AtomicU64; 2],
    /// A saved state handed over by the host, taken up at the start of the
    /// next block — the way Steinberg's own examples pass state to their
    /// audio thread, so a host that asks for the state before then hears
    /// the old one, as it would from them.
    pending: [AtomicU64; 2],
    has_pending: AtomicBool,
    /// Only the audio thread and activation touch the sound.
    dsp: UnsafeCell<Dsp>,
    rate: Cell<f64>,
}

// SAFETY: the host calls `process` from one thread at a time and never
// while activating; the values it shares are atomics.
unsafe impl Sync for Component {}
unsafe impl Send for Component {}

impl Class for Component {
    type Interfaces = (IComponent, IAudioProcessor, IProcessContextRequirements, IConnectionPoint);
}

impl Component {
    fn new(kind: Kind) -> Self {
        let dsp = Dsp::new(kind);
        let values = [AtomicU64::new(dsp.values[0].to_bits()), AtomicU64::new(dsp.values[1].to_bits())];
        let pending = [AtomicU64::new(0), AtomicU64::new(0)];
        Self { values, pending, has_pending: AtomicBool::new(false), dsp: UnsafeCell::new(dsp), rate: Cell::new(48_000.0) }
    }

    fn kind(&self) -> Kind {
        unsafe { &*self.dsp.get() }.kind
    }

    fn snapshot(&self) -> Dsp {
        let mut dsp = Dsp::new(self.kind());
        for (value, bits) in dsp.values.iter_mut().zip(&self.values) {
            *value = f64::from_bits(bits.load(Ordering::Relaxed));
        }
        dsp
    }
}

impl IPluginBaseTrait for Component {
    unsafe fn initialize(&self, _context: *mut FUnknown) -> i32 {
        kResultOk
    }

    unsafe fn terminate(&self) -> i32 {
        kResultOk
    }
}

impl IConnectionPointTrait for Component {
    unsafe fn connect(&self, _other: *mut IConnectionPoint) -> i32 {
        kResultOk
    }

    unsafe fn disconnect(&self, _other: *mut IConnectionPoint) -> i32 {
        kResultOk
    }

    unsafe fn notify(&self, _message: *mut IMessage) -> i32 {
        kResultOk
    }
}

impl IComponentTrait for Component {
    unsafe fn getControllerClassId(&self, class_id: *mut TUID) -> i32 {
        unsafe { *class_id = cids(self.kind()).1 };
        kResultOk
    }

    unsafe fn setIoMode(&self, _mode: IoMode) -> i32 {
        kResultOk
    }

    unsafe fn getBusCount(&self, media: MediaType, dir: BusDirection) -> i32 {
        let instrument = self.kind().is_instrument();
        // The bindings' enums are unsigned here and signed on Windows: cast
        // to their own aliases, which are right on both.
        match (media as MediaTypes, dir as BusDirections) {
            (MediaTypes_::kAudio, BusDirections_::kOutput) => 1,
            (MediaTypes_::kAudio, BusDirections_::kInput) => i32::from(!instrument),
            (MediaTypes_::kEvent, BusDirections_::kInput) => i32::from(instrument),
            _ => 0,
        }
    }

    unsafe fn getBusInfo(&self, media: MediaType, dir: BusDirection, index: i32, bus: *mut BusInfo) -> i32 {
        if index != 0 || index >= unsafe { self.getBusCount(media, dir) } {
            return kInvalidArgument;
        }
        let bus = unsafe { &mut *bus };
        bus.mediaType = media;
        bus.direction = dir;
        bus.channelCount = if media as MediaTypes == MediaTypes_::kAudio { 2 } else { 16 };
        copy_wide(if dir as BusDirections == BusDirections_::kInput { "in" } else { "out" }, &mut bus.name);
        bus.busType = BusTypes_::kMain as _;
        bus.flags = BusInfo_::BusFlags_::kDefaultActive as _;
        kResultOk
    }

    unsafe fn getRoutingInfo(&self, _in: *mut RoutingInfo, _out: *mut RoutingInfo) -> i32 {
        kNotImplemented
    }

    unsafe fn activateBus(&self, _media: MediaType, _dir: BusDirection, _index: i32, _state: TBool) -> i32 {
        kResultOk
    }

    unsafe fn setActive(&self, state: TBool) -> i32 {
        if state != 0 {
            let dsp = unsafe { &mut *self.dsp.get() };
            dsp.activate(self.rate.get());
        }
        kResultOk
    }

    unsafe fn setState(&self, state: *mut IBStream) -> i32 {
        let mut dsp = Dsp::new(self.kind());
        if !dsp.load(&read_stream(state)) {
            return kResultFalse;
        }
        for (bits, value) in self.pending.iter().zip(dsp.values) {
            bits.store(value.to_bits(), Ordering::Relaxed);
        }
        self.has_pending.store(true, Ordering::Release);
        kResultOk
    }

    unsafe fn getState(&self, state: *mut IBStream) -> i32 {
        write_stream(state, &self.snapshot().save())
    }
}

/// The sounds read nothing from the host's transport, and say so: the
/// standard makes every processor answer.
impl IProcessContextRequirementsTrait for Component {
    unsafe fn getProcessContextRequirements(&self) -> u32 {
        0
    }
}

impl IAudioProcessorTrait for Component {
    /// Stereo or nothing: the sounds are written two channels wide, so a
    /// layout of any other width is refused, as the standard asks, rather
    /// than accepted and then overrun.
    unsafe fn setBusArrangements(&self, ins: *mut SpeakerArrangement, n_in: i32, outs: *mut SpeakerArrangement, n_out: i32) -> i32 {
        let audio = MediaTypes_::kAudio as MediaType;
        let fits = |list: *mut SpeakerArrangement, n: i32, dir: BusDirections| {
            n == unsafe { self.getBusCount(audio, dir as BusDirection) }
                && (0..n as usize).all(|i| unsafe { *list.add(i) } == SpeakerArr::kStereo)
        };
        if fits(ins, n_in, BusDirections_::kInput) && fits(outs, n_out, BusDirections_::kOutput) {
            kResultTrue
        } else {
            kResultFalse
        }
    }

    unsafe fn getBusArrangement(&self, dir: BusDirection, index: i32, arr: *mut SpeakerArrangement) -> i32 {
        if arr.is_null() || index != 0 || index >= unsafe { self.getBusCount(MediaTypes_::kAudio as MediaType, dir) } {
            return kInvalidArgument;
        }
        unsafe { *arr = SpeakerArr::kStereo };
        kResultTrue
    }

    unsafe fn canProcessSampleSize(&self, size: i32) -> i32 {
        if size as SymbolicSampleSizes == SymbolicSampleSizes_::kSample32 { kResultOk } else { kNotImplemented }
    }

    unsafe fn getLatencySamples(&self) -> u32 {
        if self.kind() == Kind::Delay { DELAY_LATENCY } else { 0 }
    }

    unsafe fn setupProcessing(&self, setup: *mut ProcessSetup) -> i32 {
        self.rate.set(unsafe { (*setup).sampleRate });
        kResultOk
    }

    unsafe fn setProcessing(&self, _state: TBool) -> i32 {
        kResultOk
    }

    unsafe fn process(&self, data: *mut ProcessData) -> i32 {
        let data = unsafe { &*data };
        let dsp = unsafe { &mut *self.dsp.get() };
        let params = dsp.kind.params();

        if self.has_pending.swap(false, Ordering::Acquire) {
            for (bits, pending) in self.values.iter().zip(&self.pending) {
                bits.store(pending.load(Ordering::Relaxed), Ordering::Relaxed);
            }
        }

        // Control changes, at the start of the block, in normalised units.
        if let Some(changes) = unsafe { ComRef::<IParameterChanges>::from_raw(data.inputParameterChanges) } {
            for index in 0..unsafe { changes.getParameterCount() } {
                let Some(queue) = (unsafe { ComRef::<IParamValueQueue>::from_raw(changes.getParameterData(index)) }) else { continue };
                let id = unsafe { queue.getParameterId() } as usize;
                let points = unsafe { queue.getPointCount() };
                let (mut offset, mut value) = (0, 0.0);
                if points > 0 && unsafe { queue.getPoint(points - 1, &mut offset, &mut value) } == kResultOk {
                    if let Some(spec) = params.get(id) {
                        self.values[id].store(spec.plain(value).to_bits(), Ordering::Relaxed);
                    }
                }
            }
        }
        for (value, bits) in dsp.values.iter_mut().zip(&self.values) {
            *value = f64::from_bits(bits.load(Ordering::Relaxed));
        }

        let events = unsafe { ComRef::<IEventList>::from_raw(data.inputEvents) };
        let count = events.map_or(0, |e| unsafe { e.getEventCount() });
        let mut next = 0;
        let frames = data.numSamples.max(0) as usize;
        let channel = |buses: *mut vst3::Steinberg::Vst::AudioBusBuffers, n: i32, ch: usize| -> Option<*mut f32> {
            if n == 0 || buses.is_null() {
                return None;
            }
            let bus = unsafe { &*buses };
            let buffers = unsafe { bus.__field0.channelBuffers32 };
            if buffers.is_null() || bus.numChannels == 0 {
                return None;
            }
            Some(unsafe { *buffers.add(ch.min(bus.numChannels as usize - 1)) })
        };
        let ins = [channel(data.inputs, data.numInputs, 0), channel(data.inputs, data.numInputs, 1)];
        let outs = [channel(data.outputs, data.numOutputs, 0), channel(data.outputs, data.numOutputs, 1)];
        for i in 0..frames {
            while let Some(events) = events.filter(|_| next < count) {
                let mut event: vst3::Steinberg::Vst::Event = unsafe { std::mem::zeroed() };
                if unsafe { events.getEvent(next, &mut event) } != kResultOk || event.sampleOffset as usize > i {
                    break;
                }
                match event.r#type as Event_::EventTypes {
                    Event_::EventTypes_::kNoteOnEvent => {
                        let on = unsafe { event.__field0.noteOn };
                        dsp.note_on(on.pitch, f64::from(on.velocity));
                    }
                    Event_::EventTypes_::kNoteOffEvent => dsp.note_off(unsafe { event.__field0.noteOff }.pitch),
                    Event_::EventTypes_::kPolyPressureEvent => {
                        let pressed = unsafe { event.__field0.polyPressure };
                        dsp.press(pressed.pitch, f64::from(pressed.pressure));
                    }
                    _ => {}
                }
                next += 1;
            }
            let input = [ins[0].map_or(0.0, |p| unsafe { *p.add(i) }), ins[1].map_or(0.0, |p| unsafe { *p.add(i) })];
            let out = dsp.frame(input);
            for (ch, p) in outs.iter().enumerate() {
                if let Some(p) = p {
                    unsafe { *p.add(i) = out[ch] };
                }
            }
        }
        kResultOk
    }

    unsafe fn getTailSamples(&self) -> u32 {
        0
    }
}

// ── The controller ──

/// What starts the controller's own saved state.
const CONTROLLER_TAG: &[u8; 8] = b"PHOSCTRL";

struct Controller {
    kind: Kind,
    /// Normalised, as a VST3 controller keeps them.
    values: [Cell<f64>; 2],
    /// Set when the controller's own state is loaded: what a test reads to
    /// see the host gave it back.
    restored: Cell<bool>,
}

impl Class for Controller {
    type Interfaces = (IEditController, IConnectionPoint, IMidiMapping);
}

impl Controller {
    fn new(kind: Kind) -> Self {
        let values = [0, 1].map(|i| Cell::new(kind.params().get(i).map_or(0.0, |p| p.normalise(p.default))));
        Self { kind, values, restored: Cell::new(false) }
    }
}

impl IPluginBaseTrait for Controller {
    unsafe fn initialize(&self, _context: *mut FUnknown) -> i32 {
        kResultOk
    }

    unsafe fn terminate(&self) -> i32 {
        kResultOk
    }
}

impl IConnectionPointTrait for Controller {
    unsafe fn connect(&self, _other: *mut IConnectionPoint) -> i32 {
        kResultOk
    }

    unsafe fn disconnect(&self, _other: *mut IConnectionPoint) -> i32 {
        kResultOk
    }

    unsafe fn notify(&self, _message: *mut IMessage) -> i32 {
        kResultOk
    }
}

impl IMidiMappingTrait for Controller {
    unsafe fn getMidiControllerAssignment(&self, bus: i32, _channel: i16, cc: CtrlNumber, id: *mut ParamID) -> i32 {
        if bus != 0 || cc != MAPPED_CC {
            return kResultFalse;
        }
        unsafe { *id = 0 };
        kResultTrue
    }
}

impl IEditControllerTrait for Controller {
    unsafe fn setComponentState(&self, state: *mut IBStream) -> i32 {
        let mut dsp = Dsp::new(self.kind);
        if !dsp.load(&read_stream(state)) {
            return kResultFalse;
        }
        for ((cell, value), spec) in self.values.iter().zip(dsp.values).zip(self.kind.params()) {
            cell.set(spec.normalise(value));
        }
        kResultOk
    }

    unsafe fn setState(&self, state: *mut IBStream) -> i32 {
        let bytes = read_stream(state);
        let ok = bytes.len() == CONTROLLER_TAG.len() + 1 && bytes.starts_with(CONTROLLER_TAG);
        self.restored.set(ok);
        if ok { kResultOk } else { kResultFalse }
    }

    unsafe fn getState(&self, state: *mut IBStream) -> i32 {
        // The tag, then whether this controller was given its state back —
        // so a test can see the second blob make the round trip.
        let mut bytes = CONTROLLER_TAG.to_vec();
        bytes.push(u8::from(self.restored.get()));
        write_stream(state, &bytes)
    }

    unsafe fn getParameterCount(&self) -> i32 {
        self.kind.params().len() as i32
    }

    unsafe fn getParameterInfo(&self, index: i32, info: *mut ParameterInfo) -> i32 {
        let Some(spec) = self.kind.params().get(index as usize) else { return kInvalidArgument };
        let info = unsafe { &mut *info };
        info.id = index as u32;
        let name = spec.name.to_string_lossy();
        copy_wide(&name, &mut info.title);
        copy_wide(&name, &mut info.shortTitle);
        copy_wide("", &mut info.units);
        info.stepCount = spec.step_count();
        info.defaultNormalizedValue = spec.normalise(spec.default);
        info.unitId = 0;
        info.flags = ParameterInfo_::ParameterFlags_::kCanAutomate;
        kResultOk
    }

    unsafe fn getParamStringByValue(&self, id: u32, value: f64, string: *mut String128) -> i32 {
        let Some(spec) = self.kind.params().get(id as usize) else { return kInvalidArgument };
        copy_wide(&self.kind.text(id as usize, spec.plain(value)), unsafe { &mut *string });
        kResultOk
    }

    unsafe fn getParamValueByString(&self, _id: u32, _string: *mut TChar, _value: *mut f64) -> i32 {
        kNotImplemented
    }

    unsafe fn normalizedParamToPlain(&self, id: u32, value: f64) -> f64 {
        self.kind.params().get(id as usize).map_or(0.0, |s| s.plain(value))
    }

    unsafe fn plainParamToNormalized(&self, id: u32, value: f64) -> f64 {
        self.kind.params().get(id as usize).map_or(0.0, |s| s.normalise(value))
    }

    unsafe fn getParamNormalized(&self, id: u32) -> f64 {
        self.values.get(id as usize).map_or(0.0, Cell::get)
    }

    unsafe fn setParamNormalized(&self, id: u32, value: f64) -> i32 {
        match self.values.get(id as usize) {
            Some(cell) => {
                cell.set(value);
                kResultOk
            }
            None => kInvalidArgument,
        }
    }

    unsafe fn setComponentHandler(&self, _handler: *mut IComponentHandler) -> i32 {
        kResultOk
    }

    unsafe fn createView(&self, _name: FIDString) -> *mut IPlugView {
        std::ptr::null_mut()
    }
}

// ── The factory ──

struct Factory;

impl Class for Factory {
    type Interfaces = (IPluginFactory2,);
}

/// Classes in factory order: each kind's component, then its controller.
fn class(index: i32) -> Option<(Kind, bool)> {
    let kind = *Kind::ALL.get(index as usize / 2)?;
    Some((kind, index % 2 == 1))
}

impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, info: *mut PFactoryInfo) -> i32 {
        let info = unsafe { &mut *info };
        copy_c("Phosphor", &mut info.vendor);
        copy_c("", &mut info.url);
        copy_c("", &mut info.email);
        info.flags = 0;
        kResultOk
    }

    unsafe fn countClasses(&self) -> i32 {
        Kind::ALL.len() as i32 * 2
    }

    unsafe fn getClassInfo(&self, index: i32, info: *mut PClassInfo) -> i32 {
        // The first fields of the richer description, which is the one kept.
        let mut full: PClassInfo2 = unsafe { std::mem::zeroed() };
        let result = unsafe { self.getClassInfo2(index, &mut full) };
        if result == kResultOk {
            let info = unsafe { &mut *info };
            info.cid = full.cid;
            info.cardinality = full.cardinality;
            info.category = full.category;
            info.name = full.name;
        }
        result
    }

    unsafe fn createInstance(&self, cid: FIDString, iid: FIDString, obj: *mut *mut c_void) -> i32 {
        let cid = unsafe { *(cid as *const TUID) };
        let made = Kind::ALL.into_iter().find_map(|kind| {
            let (component, controller) = cids(kind);
            if cid == component {
                ComWrapper::new(Component::new(kind)).to_com_ptr::<FUnknown>()
            } else if cid == controller {
                ComWrapper::new(Controller::new(kind)).to_com_ptr::<FUnknown>()
            } else {
                None
            }
        });
        let Some(instance) = made else { return kInvalidArgument };
        let ptr = instance.as_ptr();
        unsafe { ((*(*ptr).vtbl).queryInterface)(ptr, iid as *mut TUID, obj) }
    }
}

impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, index: i32, info: *mut PClassInfo2) -> i32 {
        let Some((kind, controller)) = class(index) else { return kInvalidArgument };
        let info = unsafe { &mut *info };
        let (component_cid, controller_cid) = cids(kind);
        info.cid = if controller { controller_cid } else { component_cid };
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as _;
        copy_c(if controller { "Component Controller Class" } else { "Audio Module Class" }, &mut info.category);
        copy_c(&kind.name().to_string_lossy(), &mut info.name);
        info.classFlags = 0;
        copy_c(if kind.is_instrument() { "Instrument|Synth" } else { "Fx" }, &mut info.subCategories);
        copy_c("Phosphor", &mut info.vendor);
        copy_c("1.0.0", &mut info.version);
        copy_c("VST 3.7", &mut info.sdkVersion);
        kResultOk
    }
}

// ── The entry points every platform's host calls ──

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
extern "system" fn bundleEntry(_bundle: *mut c_void) -> bool {
    true
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
extern "system" fn bundleExit() -> bool {
    true
}

#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
extern "system" fn ModuleEntry(_library: *mut c_void) -> bool {
    true
}

#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
extern "system" fn ModuleExit() -> bool {
    true
}

#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
extern "system" fn InitDll() -> bool {
    true
}

#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
extern "system" fn ExitDll() -> bool {
    true
}

#[unsafe(no_mangle)]
extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
    ComWrapper::new(Factory).to_com_ptr::<IPluginFactory>().map_or(std::ptr::null_mut(), vst3::ComPtr::into_raw)
}
