//! VST3 plugins, through the `vst3` crate's bindings.
//!
//! The same shape as [`crate::clap`]: [`load`] does every main-thread step
//! and returns the processor for the audio thread, with the home half kept
//! at home ([`crate::live`]). A VST3 comes in two halves of its own — the
//! component that makes the sound and the controller that knows its
//! controls — which may be one object or two; when two, they are introduced
//! to each other, and each keeps its own saved state.

mod com;
mod core;
pub(crate) mod module;

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use vst3::Steinberg::Vst::{
    BusDirections, BusDirections_, BusInfo, IAudioProcessor, IAudioProcessorTrait, IComponent, IComponentHandler, IComponentTrait,
    IConnectionPoint, IConnectionPointTrait, IEditController, IEditControllerTrait, IHostApplication, IMidiMapping,
    IMidiMappingTrait, MediaTypes_, ParameterInfo, ParameterInfo_, ProcessModes_, ProcessSetup, SpeakerArr,
    SpeakerArrangement, String128, SymbolicSampleSizes_,
};
use vst3::Steinberg::{kResultOk, kResultTrue, FUnknown, IBStream, IPluginBaseTrait, IPluginFactoryTrait, TUID};
use vst3::{ComPtr, ComWrapper, Interface};

pub(crate) use self::core::{Buses, Core};
use self::com::{ComponentHandler, HostApplication, Stream};
use crate::live::{self, ParamDesc};
use crate::scan::{Found, Reason};
use crate::Format;

/// A processor that has stopped, on its way home: only its reference,
/// released when it is put away.
pub(crate) struct Stopped {
    pub(crate) _processor: ComPtr<IAudioProcessor>,
}

/// What [`load`] gives back.
pub(crate) struct Loaded {
    pub core: Core,
    pub params: Vec<ParamDesc>,
    pub latency: u32,
    pub key: u64,
}

/// The half of a VST3 that stays at home.
pub(crate) struct Main {
    component: ComPtr<IComponent>,
    controller: Option<ComPtr<IEditController>>,
    /// The controller is an object of its own, made and initialised here,
    /// so it is terminated here too.
    separate: bool,
    connected: Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
    params: Vec<ParamDesc>,
    /// Samples of delay it reported when it was activated.
    pub latency: u32,
    /// The saved state it was loaded from, empty for its defaults, and
    /// whether its processor has played a block since. A plugin may hand
    /// the state it is given to its audio thread and only take it up at
    /// the next block — Steinberg's own examples do — and until then it
    /// reports its defaults when asked; what it was given is the truth.
    given: Vec<u8>,
    played: Arc<AtomicBool>,
    _host: ComWrapper<HostApplication>,
    _handler: ComWrapper<ComponentHandler>,
    _module: Arc<module::Module>,
}

impl Main {
    /// Let the processor go, then put the plugin away.
    pub fn put_away(self, stopped: Stopped) {
        drop(stopped);
        self.teardown();
    }

    /// Deactivate the plugin, introduce its halves as strangers again, and
    /// terminate them. Deactivating one that never activated is allowed.
    fn teardown(self) {
        unsafe {
            self.component.setActive(0);
            if let Some((a, b)) = &self.connected {
                a.disconnect(b.as_ptr());
                b.disconnect(a.as_ptr());
            }
            if let (Some(controller), true) = (&self.controller, self.separate) {
                controller.terminate();
            }
            self.component.terminate();
        }
    }

    /// Both halves' state as they save it now: the component's, then the
    /// controller's (empty when the two are one object).
    pub fn save_state(&mut self) -> Option<(Vec<u8>, Vec<u8>)> {
        let component = self.sync()?;
        let controller = match (&self.controller, self.separate) {
            (Some(controller), true) => save(|stream| unsafe { controller.getState(stream) }).unwrap_or_default(),
            _ => Vec::new(),
        };
        Some((component, controller))
    }

    /// Every control's value now, normalised, in panel order.
    pub fn values(&mut self) -> Vec<f64> {
        self.sync();
        self.params
            .iter()
            .map(|p| self.controller.as_ref().map_or(p.default, |c| unsafe { c.getParamNormalized(p.id) }))
            .collect()
    }

    /// Bring the controller up to the component, and return the
    /// component's state. Phosphor turns controls by sending changes to the
    /// processor, which is the truth; the controller only hears of them this
    /// way, the way a host tells it of a loaded preset. Main thread only, and
    /// only when something asks — never per block.
    fn sync(&mut self) -> Option<Vec<u8>> {
        if self.played.load(Ordering::Acquire) {
            self.given = Vec::new();
        }
        let state = if self.given.is_empty() {
            save(|stream| unsafe { self.component.getState(stream) })?
        } else {
            self.given.clone()
        };
        if let Some(controller) = &self.controller {
            restore(&state, |s| unsafe { controller.setComponentState(s) });
        }
        Some(state)
    }

    /// The component, the controller and the connection between them, for
    /// the tests that listen in on what a plugin's two halves say.
    #[cfg(test)]
    #[allow(clippy::type_complexity)]
    pub(crate) fn halves_for_tests(
        &self,
    ) -> (&ComPtr<IComponent>, Option<&ComPtr<IEditController>>, Option<(&ComPtr<IConnectionPoint>, &ComPtr<IConnectionPoint>)>) {
        (&self.component, self.controller.as_ref(), self.connected.as_ref().map(|(a, b)| (a, b)))
    }

    /// What the plugin calls `value` of control `index`.
    pub fn value_text(&mut self, index: usize, value: f64) -> Option<String> {
        let id = self.params.get(index)?.id;
        let controller = self.controller.as_ref()?;
        let mut text: String128 = [0; 128];
        (unsafe { controller.getParamStringByValue(id, value, &mut text) } == kResultOk).then(|| com::read_wide(&text))
    }
}

/// Run `call` with a fresh stream and take what it wrote.
fn save(call: impl FnOnce(*mut IBStream) -> i32) -> Option<Vec<u8>> {
    let stream = ComWrapper::new(Stream::default());
    let ptr = stream.as_com_ref::<IBStream>()?.as_ptr();
    (call(ptr) == kResultOk).then(|| stream.bytes.borrow().clone())
}

/// Run `call` with a stream that reads `bytes`.
fn restore(bytes: &[u8], call: impl FnOnce(*mut IBStream) -> i32) -> bool {
    let stream = ComWrapper::new(Stream::reading(bytes));
    stream.as_com_ref::<IBStream>().is_some_and(|r| call(r.as_ptr()) == kResultOk)
}

/// An object of class `cid` from the module's factory, as interface `I`.
fn create<I: Interface>(module: &module::Module, cid: &TUID) -> Option<ComPtr<I>> {
    let mut obj: *mut c_void = std::ptr::null_mut();
    let made = unsafe { module.factory.createInstance(cid.as_ptr(), I::IID.as_ptr().cast(), &mut obj) };
    if made != kResultOk {
        return None;
    }
    unsafe { ComPtr::from_raw(obj.cast::<I>()) }
}

/// Load class `id` (32 hex digits) from the bundle at `path`, give it its
/// saved state — `state` for its component, `controller_state` for its
/// controller — and activate it for this thread's audio configuration.
///
/// # Errors
///
/// A sentence for the player.
pub(crate) fn load(path: &Path, id: &str, state: &[u8], controller_state: &[u8], effect: bool) -> Result<Loaded, String> {
    let config = live::audio_config();
    let module = module::open(path)?;
    let cid = module::tuid_of(id).ok_or("has an id Phosphor cannot read")?;
    let component = create::<IComponent>(&module, &cid).ok_or("would not start (no such plugin in this file)")?;
    let host = ComWrapper::new(HostApplication);
    let host_ptr = host.as_com_ref::<IHostApplication>().map_or(std::ptr::null_mut(), |r| r.as_ptr().cast::<FUnknown>());
    if unsafe { component.initialize(host_ptr) } != kResultOk {
        return Err("would not start (it refused to initialise)".into());
    }

    // The controller: the component itself, or an object of its own.
    let (controller, separate) = match component.cast::<IEditController>() {
        Some(controller) => (Some(controller), false),
        None => {
            let mut controller_cid: TUID = [0; 16];
            let controller = (unsafe { component.getControllerClassId(&mut controller_cid) } == kResultOk)
                .then(|| create::<IEditController>(&module, &controller_cid))
                .flatten()
                .filter(|c| unsafe { c.initialize(host_ptr) } == kResultOk);
            let separate = controller.is_some();
            (controller, separate)
        }
    };
    let connected = match (&controller, separate) {
        (Some(controller), true) => component.cast::<IConnectionPoint>().zip(controller.cast::<IConnectionPoint>()).map(|(a, b)| {
            unsafe {
                a.connect(b.as_ptr());
                b.connect(a.as_ptr());
            }
            (a, b)
        }),
        _ => None,
    };
    let handler = ComWrapper::new(ComponentHandler);
    if let Some(controller) = &controller {
        let handler_ptr = handler.as_com_ref::<IComponentHandler>().map_or(std::ptr::null_mut(), |r| r.as_ptr());
        unsafe { controller.setComponentHandler(handler_ptr) };
    }
    let mut main = Main {
        component,
        controller,
        separate,
        connected,
        params: Vec::new(),
        latency: 0,
        given: state.to_vec(),
        played: Arc::new(AtomicBool::new(false)),
        _host: host,
        _handler: handler,
        _module: module,
    };
    // From here a refusal must undo what was done, so the plugin is not left
    // initialised and connected with no one to put it away.
    let (processor, buses) = match prepare(&main, state, controller_state, effect, config) {
        Ok(prepared) => prepared,
        Err(why) => {
            main.teardown();
            return Err(why);
        }
    };

    main.params = main.controller.as_ref().map(read_params).unwrap_or_default();
    let params = main.params.clone();
    let midi_map = midi_map(main.controller.as_ref());
    let latency = unsafe { processor.getLatencySamples() };
    main.latency = latency;
    let played = Arc::clone(&main.played);
    let address = live::adopt(live::Main::Vst3(main));
    let key = address.key;
    let core = Core::new(processor, address, played, buses, &params, midi_map, !effect, config);
    Ok(Loaded { core, params, latency, key })
}

/// The processor, and the buses it was set up with.
type Prepared = (ComPtr<IAudioProcessor>, Buses);

/// Give the plugin its saved state, set up its buses for Phosphor's stereo
/// and activate it.
fn prepare(main: &Main, state: &[u8], controller_state: &[u8], effect: bool, config: live::AudioConfig) -> Result<Prepared, String> {
    let component = &main.component;
    // The saved state: the component's, which the controller is also told,
    // then the controller's own.
    if !state.is_empty() {
        if !restore(state, |s| unsafe { component.setState(s) }) {
            return Err("refused its saved state".into());
        }
        if let Some(controller) = &main.controller {
            restore(state, |s| unsafe { controller.setComponentState(s) });
            if !controller_state.is_empty() {
                restore(controller_state, |s| unsafe { controller.setState(s) });
            }
        }
    }

    let processor = component.cast::<IAudioProcessor>().ok_or("is not an audio plugin")?;
    let mut buses = Buses {
        ins: bus_channels(component, BusDirections_::kInput),
        outs: bus_channels(component, BusDirections_::kOutput),
        event_channels: 0,
    };
    let arrangement = |channels: &[usize]| -> Vec<SpeakerArrangement> {
        channels.iter().map(|&c| if c == 1 { SpeakerArr::kMono } else { SpeakerArr::kStereo }).collect()
    };
    let (mut ins, mut outs) = (arrangement(&buses.ins), arrangement(&buses.outs));
    unsafe {
        // A plugin that will not take the layout its own buses described
        // keeps its own: read back, the buffers are sized to it — mono or
        // stereo, which is all a track has — and anything wider is refused.
        let taken = processor.setBusArrangements(ins.as_mut_ptr(), ins.len() as i32, outs.as_mut_ptr(), outs.len() as i32);
        if taken != kResultTrue && taken != kResultOk {
            for (direction, channels) in [(BusDirections_::kInput, &mut buses.ins), (BusDirections_::kOutput, &mut buses.outs)] {
                for (index, count) in channels.iter_mut().enumerate() {
                    let mut actual: SpeakerArrangement = 0;
                    if processor.getBusArrangement(direction as i32, index as i32, &mut actual) == kResultOk {
                        match actual.count_ones() {
                            n @ 0..=2 => *count = n as usize,
                            n => return Err(format!("wants {n} channels on a bus, and a track has two")),
                        }
                    }
                }
            }
        }
        for (direction, count) in [(BusDirections_::kInput, buses.ins.len()), (BusDirections_::kOutput, buses.outs.len())] {
            if count > 0 {
                component.activateBus(MediaTypes_::kAudio as i32, direction as i32, 0, 1);
            }
        }
        if !effect && component.getBusCount(MediaTypes_::kEvent as i32, BusDirections_::kInput as i32) > 0 {
            component.activateBus(MediaTypes_::kEvent as i32, BusDirections_::kInput as i32, 0, 1);
            let mut info: BusInfo = std::mem::zeroed();
            if component.getBusInfo(MediaTypes_::kEvent as i32, BusDirections_::kInput as i32, 0, &mut info) == kResultOk {
                buses.event_channels = info.channelCount.max(0) as usize;
            }
        }
        if processor.canProcessSampleSize(SymbolicSampleSizes_::kSample32 as i32) != kResultOk {
            return Err("cannot process 32-bit audio".into());
        }
        let mut setup = ProcessSetup {
            processMode: if config.offline { ProcessModes_::kOffline } else { ProcessModes_::kRealtime } as i32,
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
            maxSamplesPerBlock: config.max_block as i32,
            sampleRate: config.sample_rate,
        };
        if processor.setupProcessing(&mut setup) != kResultOk {
            return Err(format!("will not run at {} Hz", config.sample_rate));
        }
        if component.setActive(1) != kResultOk {
            return Err("would not activate".into());
        }
    }
    Ok((processor, buses))
}

/// The plugin's own MIDI mapping as a table the audio thread reads in one
/// step: `channel * CONTROLLERS + controller` to the parameter it turns, or
/// nothing. Asked once, here at home — the 2,080 questions are cheap off
/// the audio thread and would not be on it.
fn midi_map(controller: Option<&ComPtr<IEditController>>) -> Vec<u32> {
    let mut map = vec![core::NO_PARAM; 16 * core::CONTROLLERS];
    let Some(mapping) = controller.and_then(|c| c.cast::<IMidiMapping>()) else { return map };
    for channel in 0..16i16 {
        for controller in 0..core::CONTROLLERS as i16 {
            let mut id = 0;
            if unsafe { mapping.getMidiControllerAssignment(0, channel, controller, &mut id) } == kResultTrue {
                map[channel as usize * core::CONTROLLERS + controller as usize] = id;
            }
        }
    }
    map
}

/// How many channels each audio bus has, one way.
fn bus_channels(component: &ComPtr<IComponent>, direction: BusDirections) -> Vec<usize> {
    let count = unsafe { component.getBusCount(MediaTypes_::kAudio as i32, direction as i32) };
    (0..count)
        .map(|index| {
            let mut info: BusInfo = unsafe { std::mem::zeroed() };
            let ok = unsafe { component.getBusInfo(MediaTypes_::kAudio as i32, direction as i32, index, &mut info) } == kResultOk;
            if ok { info.channelCount.clamp(0, 2) as usize } else { 0 }
        })
        .collect()
}

/// The controls a player can turn: everything but the hidden and the
/// read-only, in the plugin's order. VST3 controls are already 0–1.
fn read_params(controller: &ComPtr<IEditController>) -> Vec<ParamDesc> {
    use ParameterInfo_::ParameterFlags_ as flags;
    let count = unsafe { controller.getParameterCount() };
    (0..count)
        .filter_map(|index| {
            let mut info: ParameterInfo = unsafe { std::mem::zeroed() };
            if unsafe { controller.getParameterInfo(index, &mut info) } != kResultOk {
                return None;
            }
            if info.flags & (flags::kIsHidden | flags::kIsReadOnly) != 0 {
                return None;
            }
            let name = com::read_wide(&info.title);
            Some(ParamDesc {
                id: info.id,
                name: if name.is_empty() { format!("control {}", index + 1) } else { name },
                min: 0.0,
                max: 1.0,
                default: info.defaultNormalizedValue,
                steps: if info.stepCount > 0 { info.stepCount as u32 + 1 } else { 0 },
                // A VST3 has no modulation beside its value: an LFO moves
                // the value, once a block.
                modulatable: false,
            })
        })
        .collect()
}

/// Everything in the bundle at `path`, by loading its binary. The scanning
/// child's job.
pub(crate) fn scan_binary(path: &Path) -> Result<Vec<Found>, Reason> {
    let module = module::open(path)?;
    Ok(module::classes(&module)
        .into_iter()
        .filter(|c| c.category == crate::scan::vst3::AUDIO_MODULE_CLASS)
        .map(|c| Found {
            format: Format::Vst3,
            id: module::hex_of(&c.cid),
            name: c.name,
            vendor: c.vendor,
            version: c.version,
            path: path.to_path_buf(),
            instrument: crate::scan::vst3::is_instrument(&[c.sub_categories]),
        })
        .collect())
}
