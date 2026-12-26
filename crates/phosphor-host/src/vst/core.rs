//! The half of a VST3 plugin the audio thread runs.
//!
//! Like the CLAP core, everything it touches was made before it left home:
//! a parameter-change list with a fixed number of queues, an event list
//! with room for a block's notes, buffers and bus descriptions for every
//! bus at the largest block, and the table that turns MIDI controllers into
//! the parameters the plugin assigns them (VST3 has no raw MIDI input — a
//! controller only reaches a plugin as a parameter, through the plugin's
//! own `IMidiMapping`, read once at home).

use std::cell::{Cell, UnsafeCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use phosphor_plugin::{MidiEvent, TransportInfo};
use vst3::Steinberg::Vst::{
    AudioBusBuffers, AudioBusBuffers__type0, Event, Event_, IAudioProcessor, IAudioProcessorTrait, IEventList,
    IEventListTrait, IParamValueQueue, IParamValueQueueTrait, IParameterChanges, IParameterChangesTrait,
    NoteOffEvent, NoteOnEvent, ParamID, ParamValue, PolyPressureEvent, ProcessContext, ProcessContext_, ProcessData,
    ProcessModes_, SymbolicSampleSizes_,
};
use vst3::Steinberg::{kInvalidArgument, kResultFalse, kResultOk, tresult};
use vst3::{Class, ComPtr, ComWrapper};

use super::Stopped;
use crate::core::EVENTS;
use crate::live::{self, Address, AudioConfig, ParamDesc, Returning};

/// Controllers per channel in a MIDI mapping: the 128 CCs, aftertouch and
/// pitch bend.
pub(crate) const CONTROLLERS: usize = 130;
/// A controller the plugin did not map.
pub(crate) const NO_PARAM: u32 = u32::MAX;

/// The buses a plugin was set up with: each audio bus's channel count,
/// inputs and outputs, and how many MIDI channels its note input takes.
pub(crate) struct Buses {
    pub ins: Vec<usize>,
    pub outs: Vec<usize>,
    pub event_channels: usize,
}

/// One control's change for the block: one point, at the start.
#[derive(Default)]
struct Queue {
    id: Cell<ParamID>,
    value: Cell<ParamValue>,
}

impl Class for Queue {
    type Interfaces = (IParamValueQueue,);
}

impl IParamValueQueueTrait for Queue {
    unsafe fn getParameterId(&self) -> ParamID {
        self.id.get()
    }

    unsafe fn getPointCount(&self) -> i32 {
        1
    }

    unsafe fn getPoint(&self, index: i32, offset: *mut i32, value: *mut ParamValue) -> tresult {
        if index != 0 || offset.is_null() || value.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            *offset = 0;
            *value = self.value.get();
        }
        kResultOk
    }

    unsafe fn addPoint(&self, _offset: i32, _value: ParamValue, _index: *mut i32) -> tresult {
        kResultFalse
    }
}

/// The block's control changes, one queue a control.
struct Changes {
    queues: Vec<ComWrapper<Queue>>,
    used: Cell<usize>,
}

impl Class for Changes {
    type Interfaces = (IParameterChanges,);
}

impl IParameterChangesTrait for Changes {
    unsafe fn getParameterCount(&self) -> i32 {
        self.used.get() as i32
    }

    unsafe fn getParameterData(&self, index: i32) -> *mut IParamValueQueue {
        self.queues
            .get(index as usize)
            .filter(|_| (index as usize) < self.used.get())
            .and_then(|q| q.as_com_ref::<IParamValueQueue>())
            .map_or(std::ptr::null_mut(), |r| r.as_ptr())
    }

    unsafe fn addParameterData(&self, _id: *const ParamID, _index: *mut i32) -> *mut IParamValueQueue {
        std::ptr::null_mut()
    }
}

impl Changes {
    /// Set control `id` to `value` for this block. A control already set
    /// this block takes the newer value — a walk of what is set so far,
    /// bounded by the queues there are, and only long on a block where
    /// hundreds of controls moved at once.
    fn set(&self, id: ParamID, value: ParamValue) {
        let used = self.used.get();
        if let Some(queue) = self.queues[..used].iter().find(|q| q.id.get() == id) {
            queue.value.set(value);
        } else if let Some(queue) = self.queues.get(used) {
            queue.id.set(id);
            queue.value.set(value);
            self.used.set(used + 1);
        }
    }
}

/// The block's notes.
struct Events {
    list: UnsafeCell<Vec<Event>>,
}

impl Class for Events {
    type Interfaces = (IEventList,);
}

impl IEventListTrait for Events {
    unsafe fn getEventCount(&self) -> i32 {
        // SAFETY: read only while the plugin processes, on the one thread
        // that also fills it, never at the same time.
        unsafe { (*self.list.get()).len() as i32 }
    }

    unsafe fn getEvent(&self, index: i32, event: *mut Event) -> tresult {
        let list = unsafe { &*self.list.get() };
        match list.get(index as usize) {
            Some(e) if !event.is_null() => {
                unsafe { *event = *e };
                kResultOk
            }
            _ => kInvalidArgument,
        }
    }

    unsafe fn addEvent(&self, _event: *mut Event) -> tresult {
        kResultFalse
    }
}

pub(crate) struct Core {
    processor: Option<ComPtr<IAudioProcessor>>,
    address: Address,
    /// Raised after the first block: from then the plugin's own account of
    /// its state is the truth (see `Main`).
    played: Arc<AtomicBool>,
    changes: ComWrapper<Changes>,
    events: ComWrapper<Events>,
    /// Channel storage, per bus, each channel `max` long.
    ins: Vec<Vec<f32>>,
    outs: Vec<Vec<f32>>,
    /// Each bus's channel pointers into that storage — never read here, but
    /// what the bus descriptions below point at, so kept alive with them.
    _in_pointers: Vec<Vec<*mut f32>>,
    _out_pointers: Vec<Vec<*mut f32>>,
    in_buses: Vec<AudioBusBuffers>,
    out_buses: Vec<AudioBusBuffers>,
    in_channels: Vec<usize>,
    out_channels: Vec<usize>,
    /// The MIDI channels its note input takes; a note on any other is
    /// played on the first, which a one-channel input means.
    event_channels: usize,
    /// Each panel control's id, by panel index.
    ids: Vec<ParamID>,
    /// Controller → parameter, `channel * CONTROLLERS + controller`.
    midi_map: Vec<u32>,
    instrument: bool,
    max: usize,
    offline: bool,
    processing: bool,
    position: i64,
    context: ProcessContext,
}

// SAFETY: the raw pointers are into buffers this core owns and never moves;
// the COM objects it holds are its own, touched by whichever one thread is
// running it. A VST3 processor is made to be called from the audio thread.
unsafe impl Send for Core {}

impl Core {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        processor: ComPtr<IAudioProcessor>,
        address: Address,
        played: Arc<AtomicBool>,
        buses: Buses,
        params: &[ParamDesc],
        midi_map: Vec<u32>,
        instrument: bool,
        config: AudioConfig,
    ) -> Self {
        let max = config.max_block.max(1);
        let Buses { ins: in_channels, outs: out_channels, event_channels } = buses;
        let mut ins: Vec<Vec<f32>> = in_channels.iter().map(|&c| vec![0.0; c * max]).collect();
        let mut outs: Vec<Vec<f32>> = out_channels.iter().map(|&c| vec![0.0; c * max]).collect();
        let pointers = |storage: &mut Vec<Vec<f32>>, channels: &[usize]| -> Vec<Vec<*mut f32>> {
            storage
                .iter_mut()
                .zip(channels)
                .map(|(buffer, &count)| (0..count).map(|c| buffer[c * max..].as_mut_ptr()).collect())
                .collect()
        };
        let mut in_pointers = pointers(&mut ins, &in_channels);
        let mut out_pointers = pointers(&mut outs, &out_channels);
        let describe = |pointers: &mut Vec<Vec<*mut f32>>| -> Vec<AudioBusBuffers> {
            pointers
                .iter_mut()
                .map(|channels| AudioBusBuffers {
                    numChannels: channels.len() as i32,
                    silenceFlags: 0,
                    __field0: AudioBusBuffers__type0 { channelBuffers32: channels.as_mut_ptr() },
                })
                .collect()
        };
        let in_buses = describe(&mut in_pointers);
        let out_buses = describe(&mut out_pointers);
        Self {
            processor: Some(processor),
            address,
            played,
            changes: ComWrapper::new(Changes {
                queues: (0..EVENTS / 2).map(|_| ComWrapper::new(Queue::default())).collect(),
                used: Cell::new(0),
            }),
            events: ComWrapper::new(Events { list: UnsafeCell::new(Vec::with_capacity(EVENTS)) }),
            ins,
            outs,
            _in_pointers: in_pointers,
            _out_pointers: out_pointers,
            in_buses,
            out_buses,
            in_channels,
            out_channels,
            event_channels,
            ids: params.iter().map(|p| p.id).collect(),
            midi_map,
            instrument,
            max,
            offline: config.offline,
            processing: false,
            position: 0,
            context: ProcessContext {
                sampleRate: config.sample_rate,
                // SAFETY: a plain C struct of numbers, for which zero is valid.
                ..unsafe { std::mem::zeroed() }
            },
        }
    }

    /// Turn control `index` to the normalised `value` at the next block.
    pub fn queue(&mut self, index: usize, value: f64) {
        if let Some(&id) = self.ids.get(index) {
            self.changes.set(id, value);
        }
    }

    pub fn reset(&mut self) {
        // A VST3 is reset by stopping and starting processing, which the
        // next block does.
        if let (Some(processor), true) = (&self.processor, self.processing) {
            unsafe { processor.setProcessing(0) };
            self.processing = false;
        }
    }

    /// Stop processing on the audio thread before being sent away — the
    /// same stop a reset makes.
    pub fn release(&mut self) {
        self.reset();
    }

    /// One block into `io`; an effect reads it first. See the CLAP core.
    pub fn run(&mut self, effect: bool, io: (&mut [f32], &mut [f32]), midi: &[MidiEvent], transport: &TransportInfo) {
        let frames = io.0.len().min(io.1.len()).min(self.max);
        self.gather(midi);
        for buffer in self.ins.iter_mut().chain(self.outs.iter_mut()) {
            buffer.fill(0.0);
        }
        if effect {
            if let Some(&channels) = self.in_channels.first() {
                let max = self.max;
                let buffer = &mut self.ins[0];
                if channels == 1 {
                    for (i, slot) in buffer[..frames].iter_mut().enumerate() {
                        *slot = 0.5 * (io.0[i] + io.1[i]);
                    }
                } else if channels >= 2 {
                    buffer[..frames].copy_from_slice(&io.0[..frames]);
                    buffer[max..max + frames].copy_from_slice(&io.1[..frames]);
                }
            }
        }
        self.context_for(transport);
        if let Some(processor) = &self.processor {
            if !self.processing {
                unsafe { processor.setProcessing(1) };
                self.processing = true;
            }
            let mut data = ProcessData {
                processMode: if self.offline { ProcessModes_::kOffline } else { ProcessModes_::kRealtime } as i32,
                symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
                numSamples: frames as i32,
                numInputs: self.in_buses.len() as i32,
                numOutputs: self.out_buses.len() as i32,
                inputs: self.in_buses.as_mut_ptr(),
                outputs: self.out_buses.as_mut_ptr(),
                inputParameterChanges: self.changes.as_com_ref::<IParameterChanges>().map_or(std::ptr::null_mut(), |r| r.as_ptr()),
                outputParameterChanges: std::ptr::null_mut(),
                inputEvents: if self.instrument {
                    self.events.as_com_ref::<IEventList>().map_or(std::ptr::null_mut(), |r| r.as_ptr())
                } else {
                    std::ptr::null_mut()
                },
                outputEvents: std::ptr::null_mut(),
                processContext: &mut self.context,
            };
            unsafe { processor.process(&mut data) };
            if self.position == 0 {
                self.played.store(true, Ordering::Release);
            }
        }
        self.changes.used.set(0);
        self.position += frames as i64;

        let (left, right) = io;
        match self.out_channels.first() {
            Some(&channels) if channels > 0 => {
                let buffer = &self.outs[0];
                left[..frames].copy_from_slice(&buffer[..frames]);
                let from = if channels > 1 { self.max } else { 0 };
                right[..frames].copy_from_slice(&buffer[from..from + frames]);
            }
            _ => {
                left[..frames].fill(0.0);
                right[..frames].fill(0.0);
            }
        }
    }

    /// Notes into the event list, controllers into parameter changes.
    fn gather(&mut self, midi: &[MidiEvent]) {
        // SAFETY: filled here, read by the plugin during `process` on this
        // same thread, never both at once.
        let list = unsafe { &mut *self.events.list.get() };
        list.clear();
        for event in midi {
            let channel = usize::from(event.status & 0x0F);
            // Folded only where the plugin said how many channels it takes:
            // an effect's controllers keep theirs.
            let channel = if self.event_channels == 0 || channel < self.event_channels { channel } else { 0 };
            let mapped = |controller: usize| self.midi_map.get(channel * CONTROLLERS + controller).copied().filter(|&p| p != NO_PARAM);
            // Each note its own id, the same at its end and in its pressure:
            // a plugin that matches a note's end by id (Steinberg's own mda
            // synths do, even when told there is none) otherwise ends every
            // note at the first note off.
            let id = (channel * 128 + usize::from(event.data1 & 0x7F)) as i32;
            match event.status & 0xF0 {
                0x90 | 0x80 if self.instrument && list.len() < list.capacity() => {
                    let on = event.status & 0xF0 == 0x90 && event.data2 > 0;
                    // SAFETY: zero is a valid value for every field of the
                    // event and of both its note shapes.
                    let mut e: Event = unsafe { std::mem::zeroed() };
                    e.sampleOffset = event.sample_offset as i32;
                    if on {
                        e.r#type = Event_::EventTypes_::kNoteOnEvent as _;
                        e.__field0.noteOn = NoteOnEvent {
                            channel: channel as i16,
                            pitch: i16::from(event.data1),
                            tuning: 0.0,
                            velocity: f32::from(event.data2) / 127.0,
                            length: 0,
                            noteId: id,
                        };
                    } else {
                        e.r#type = Event_::EventTypes_::kNoteOffEvent as _;
                        e.__field0.noteOff = NoteOffEvent {
                            channel: channel as i16,
                            pitch: i16::from(event.data1),
                            velocity: f32::from(event.data2) / 127.0,
                            noteId: id,
                            tuning: 0.0,
                        };
                    }
                    list.push(e);
                }
                // A key's own pressure, as VST3's own per-note event, for
                // the note with that id.
                0xA0 if self.instrument && list.len() < list.capacity() => {
                    // SAFETY: zero is a valid value for every field of the
                    // event and of its pressure shape.
                    let mut e: Event = unsafe { std::mem::zeroed() };
                    e.sampleOffset = event.sample_offset as i32;
                    e.r#type = Event_::EventTypes_::kPolyPressureEvent as _;
                    e.__field0.polyPressure = PolyPressureEvent {
                        channel: channel as i16,
                        pitch: i16::from(event.data1 & 0x7F),
                        pressure: f32::from(event.data2) / 127.0,
                        noteId: id,
                    };
                    list.push(e);
                }
                0xB0 => {
                    if let Some(id) = mapped(usize::from(event.data1)) {
                        self.changes.set(id, f64::from(event.data2) / 127.0);
                    }
                }
                0xD0 => {
                    if let Some(id) = mapped(128) {
                        self.changes.set(id, f64::from(event.data1) / 127.0);
                    }
                }
                0xE0 => {
                    if let Some(id) = mapped(129) {
                        let bend = u16::from(event.data2) << 7 | u16::from(event.data1);
                        self.changes.set(id, f64::from(bend) / 16383.0);
                    }
                }
                _ => {}
            }
        }
    }

    fn context_for(&mut self, transport: &TransportInfo) {
        use ProcessContext_::StatesAndFlags_ as flags;
        let mut state = flags::kTempoValid
            | flags::kTimeSigValid
            | flags::kProjectTimeMusicValid
            | flags::kBarPositionValid
            | flags::kContTimeValid;
        if transport.playing {
            state |= flags::kPlaying;
        }
        let context = &mut self.context;
        // Unsigned here, signed on Windows: the field's own type, inferred.
        context.state = state as _;
        // Where the song is, in samples, through its tempo changes; the
        // samples this plugin has run is the clock that only ever moves on.
        context.projectTimeSamples = (transport.seconds * context.sampleRate).round() as i64;
        context.continousTimeSamples = self.position;
        context.projectTimeMusic = transport.beats;
        context.barPositionMusic = transport.bar_beats;
        context.tempo = transport.tempo_bpm;
        context.timeSigNumerator = i32::from(transport.beats_per_bar);
        context.timeSigDenominator = i32::from(transport.beat_unit);
    }
}

impl Drop for Core {
    /// Stop processing here, on the audio thread when this is dropped
    /// there, and send the plugin home. See [`crate::live`].
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            if self.processing {
                unsafe { processor.setProcessing(0) };
            }
            live::come_home(&self.address, Returning::Vst3(Stopped { _processor: processor }));
        }
    }
}
