//! The half of a CLAP plugin the audio thread runs.
//!
//! Everything it touches while processing was made before it left home:
//! the event list has room for [`EVENTS`] events, every port has buffers
//! for the largest block, and the controls turned since the last block wait
//! in a list of fixed size. Processing allocates nothing, locks nothing and
//! makes no system call of its own.

use clack_host::events::event_types::{
    MidiEvent as ClapMidi, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamModEvent,
    ParamValueEvent, TransportEvent, TransportFlags,
};
use clack_host::events::{EventFlags, EventHeader, Pckn};
use clack_host::prelude::*;
use clack_host::utils::{BeatTime, SecondsTime};
use phosphor_plugin::{MidiEvent, TransportInfo};

use super::handlers::PhosphorHost;
use super::{Ports, Stopped};
use crate::core::EVENTS;
use crate::live::{self, Address, AudioConfig, ParamDesc, Returning};

pub(crate) struct Core {
    processor: Option<PluginAudioProcessor<PhosphorHost>>,
    address: Address,
    in_ports: AudioPorts,
    out_ports: AudioPorts,
    /// One buffer per port, its channels end to end, each `max` long.
    ins: Vec<Vec<f32>>,
    outs: Vec<Vec<f32>>,
    in_channels: Vec<usize>,
    out_channels: Vec<usize>,
    main_in: Option<usize>,
    main_out: Option<usize>,
    events: EventBuffer,
    note_port: Option<(u16, bool)>,
    /// Each panel control's plugin id, by panel index.
    ids: Vec<u32>,
    /// Whether each panel control takes a modulation, by panel index.
    modulatable: Vec<bool>,
    /// Controls turned since the last block, as (plugin id, plain value).
    pending: Vec<(u32, f64)>,
    /// Modulations set since the last block, as (plugin id, amount): what
    /// an LFO adds to a control on top of its value.
    pending_mods: Vec<(u32, f64)>,
    steady: u64,
    max: usize,
    /// The last block failed to start processing; the plugin stays silent
    /// rather than being asked again every block.
    broken: bool,
    /// The plugin said after its last block that it needs no more until
    /// something reaches it: CLAP's sleep, or its "unless quiet" with every
    /// output sample of that block zero. Its own word is what lets it rest.
    asleep: bool,
}

impl Core {
    pub fn new(
        stopped: StoppedPluginAudioProcessor<PhosphorHost>,
        address: Address,
        ports: &Ports,
        note_port: Option<(u16, bool)>,
        params: &[ParamDesc],
        config: AudioConfig,
    ) -> Self {
        let max = config.max_block.max(1);
        let bufs = |channels: &[usize]| channels.iter().map(|&c| vec![0.0; c * max]).collect::<Vec<_>>();
        Self {
            processor: Some(stopped.into()),
            address,
            in_ports: AudioPorts::with_capacity(ports.inputs.iter().sum(), ports.inputs.len()),
            out_ports: AudioPorts::with_capacity(ports.outputs.iter().sum(), ports.outputs.len()),
            ins: bufs(&ports.inputs),
            outs: bufs(&ports.outputs),
            in_channels: ports.inputs.clone(),
            out_channels: ports.outputs.clone(),
            main_in: ports.main_in,
            main_out: ports.main_out,
            events: EventBuffer::with_capacity(EVENTS),
            note_port,
            ids: params.iter().map(|p| p.id).collect(),
            modulatable: params.iter().map(|p| p.modulatable).collect(),
            pending: Vec::with_capacity(EVENTS / 2),
            // One per LFO a track can carry, at most, per block.
            pending_mods: Vec::with_capacity(phosphor_core::modulation::MAX_LFOS),
            steady: 0,
            max,
            broken: false,
            asleep: false,
        }
    }

    /// Whether the plugin may rest this block: it asked to sleep, and no
    /// control turned since would reach it.
    pub fn asleep(&self) -> bool {
        self.asleep && self.pending.is_empty() && self.pending_mods.is_empty()
    }

    /// `frames` frames it is not asked to process: only its steady clock
    /// moves on, so the time it is told when it wakes is still the time.
    pub fn sleep(&mut self, frames: usize) {
        self.steady += frames as u64;
    }

    /// Turn control `index` to `plain` at the start of the next block.
    ///
    /// The list is fixed in size; when it is full, a control already in it
    /// takes the newer value (a bounded walk of the list — only ever on a
    /// block where hundreds of controls moved at once), and a new one is
    /// dropped.
    pub fn queue(&mut self, index: usize, plain: f64) {
        let Some(&id) = self.ids.get(index) else { return };
        if self.pending.len() < self.pending.capacity() {
            self.pending.push((id, plain));
        } else if let Some(slot) = self.pending.iter_mut().find(|(at, _)| *at == id) {
            slot.1 = plain;
        }
    }

    /// Control `index` heard at `plain` while its value is `base`: a
    /// modulation of the difference when the control takes one, else the
    /// value itself. The list of modulations is as long as a track's LFOs;
    /// past that, one already in it takes the newer amount.
    pub fn modulate(&mut self, index: usize, plain: f64, base: f64) {
        if !self.modulatable.get(index).copied().unwrap_or(false) {
            return self.queue(index, plain);
        }
        let Some(&id) = self.ids.get(index) else { return };
        if let Some(slot) = self.pending_mods.iter_mut().find(|(at, _)| *at == id) {
            slot.1 = plain - base;
        } else if self.pending_mods.len() < self.pending_mods.capacity() {
            self.pending_mods.push((id, plain - base));
        }
    }

    pub fn reset(&mut self) {
        if let Some(processor) = self.processor.as_mut() {
            processor.reset();
        }
    }

    /// Stop processing, here on the audio thread where the standard wants
    /// it, before the core is sent away to be dropped.
    pub fn release(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.processor = Some(processor.into_stopped().into());
        }
    }

    /// One block into `io`, with `midi` played at its offsets and the
    /// transport as it stands. An effect (`effect`) reads `io` as its input
    /// first and writes over it; an instrument only writes.
    pub fn run(&mut self, effect: bool, io: (&mut [f32], &mut [f32]), midi: &[MidiEvent], transport: &TransportInfo) {
        let frames = io.0.len().min(io.1.len()).min(self.max);
        self.gather_events(midi);
        self.fill_inputs(effect.then_some((&*io.0, &*io.1)), frames);
        let out = io;
        for buffer in &mut self.outs {
            buffer.fill(0.0);
        }

        let transport = clap_transport(transport);
        let Self { processor, in_ports, out_ports, ins, outs, in_channels, out_channels, events, max, broken, steady, .. } = self;
        let mut status = None;
        // A plugin that refused to start is not asked again every block.
        let started = match processor.as_mut().filter(|_| !*broken).map(PluginAudioProcessor::ensure_processing_started) {
            Some(Ok(started)) => Some(started),
            Some(Err(_)) => {
                *broken = true;
                None
            }
            None => None,
        };
        if let Some(started) = started {
            let max = *max;
            let inputs = in_ports.with_input_buffers(ins.iter_mut().zip(in_channels.iter()).map(|(buffer, &channels)| {
                AudioPortBuffer {
                    latency: 0,
                    channels: AudioPortBufferType::f32_input_only(
                        buffer[..channels * max].chunks_exact_mut(max).map(|c| InputChannel::variable(&mut c[..frames])),
                    ),
                }
            }));
            let mut outputs = out_ports.with_output_buffers(outs.iter_mut().zip(out_channels.iter()).map(|(buffer, &channels)| {
                AudioPortBuffer {
                    latency: 0,
                    channels: AudioPortBufferType::f32_output_only(
                        buffer[..channels * max].chunks_exact_mut(max).map(|c| &mut c[..frames]),
                    ),
                }
            }));
            status = started.process(&inputs, &mut outputs, &events.as_input(), &mut OutputEvents::void(), Some(*steady), Some(&transport)).ok();
        }
        *steady += frames as u64;
        let (left, right) = out;
        self.write_outputs((&mut *left, &mut *right), frames);
        self.asleep = match status {
            Some(ProcessStatus::Sleep) => true,
            Some(ProcessStatus::ContinueIfNotQuiet) => phosphor_core::rest::silent(&left[..frames], &right[..frames]),
            _ => false,
        };
    }

    fn gather_events(&mut self, midi: &[MidiEvent]) {
        self.events.clear();
        let mut room = EVENTS;
        for &(id, value) in &self.pending {
            if room == 0 {
                break;
            }
            self.events.push(&ParamValueEvent::new(0, ClapId::new(id), Pckn::match_all(), value));
            room -= 1;
        }
        self.pending.clear();
        // After the values, so a value and its modulation set in one block
        // land in that order.
        for &(id, amount) in &self.pending_mods {
            if room == 0 {
                break;
            }
            self.events.push(&ParamModEvent::new(0, ClapId::new(id), Pckn::match_all(), amount));
            room -= 1;
        }
        self.pending_mods.clear();
        let Some((port, clap_notes)) = self.note_port else { return };
        for event in midi {
            if room == 0 {
                break;
            }
            room -= 1;
            let channel = i16::from(event.status & 0x0F);
            let pckn = Pckn::from_raw(port as i16, channel, i16::from(event.data1), -1);
            let velocity = f64::from(event.data2) / 127.0;
            match event.status & 0xF0 {
                0x90 if clap_notes && event.data2 > 0 => {
                    self.events.push(&NoteOnEvent::new(event.sample_offset, pckn, velocity));
                }
                0x80 | 0x90 if clap_notes => {
                    self.events.push(&NoteOffEvent::new(event.sample_offset, pckn, velocity));
                }
                // A key's own pressure, as CLAP's per-note expression to a
                // port that takes CLAP's notes; a MIDI port has it raw.
                0xA0 if clap_notes => {
                    let pressure = f64::from(event.data2) / 127.0;
                    self.events.push(&NoteExpressionEvent::new(event.sample_offset, pckn, NoteExpressionType::Pressure, pressure));
                }
                _ => self.events.push(&ClapMidi::new(event.sample_offset, port, [event.status, event.data1, event.data2])),
            }
        }
    }

    /// The effect's input into the main input port; every other input
    /// port hears silence.
    fn fill_inputs(&mut self, input: Option<(&[f32], &[f32])>, frames: usize) {
        for buffer in &mut self.ins {
            buffer.fill(0.0);
        }
        let (Some((left, right)), Some(main)) = (input, self.main_in) else { return };
        let channels = self.in_channels[main];
        let buffer = &mut self.ins[main];
        let max = self.max;
        match channels {
            0 => {}
            1 => {
                for (i, slot) in buffer[..frames].iter_mut().enumerate() {
                    *slot = 0.5 * (left[i] + right[i]);
                }
            }
            _ => {
                buffer[..frames].copy_from_slice(&left[..frames]);
                buffer[max..max + frames].copy_from_slice(&right[..frames]);
            }
        }
    }

    /// The main output port into `out`; a mono port into both sides, and
    /// silence from a plugin that has no output at all.
    fn write_outputs(&self, out: (&mut [f32], &mut [f32]), frames: usize) {
        let (left, right) = out;
        // A main port with no channels in it is no output either.
        let Some(main) = self.main_out.filter(|&main| self.out_channels[main] > 0) else {
            left[..frames].fill(0.0);
            right[..frames].fill(0.0);
            return;
        };
        let buffer = &self.outs[main];
        left[..frames].copy_from_slice(&buffer[..frames]);
        let from = if self.out_channels[main] > 1 { self.max } else { 0 };
        right[..frames].copy_from_slice(&buffer[from..from + frames]);
    }
}

impl Drop for Core {
    /// Stop processing here — on the audio thread when this is dropped
    /// there, which is where the standard wants it — and send the plugin
    /// home to be deactivated and destroyed. See [`crate::live`].
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            live::come_home(&self.address, Returning::Clap(Stopped(processor.into_stopped())));
        }
    }
}

fn clap_transport(info: &TransportInfo) -> TransportEvent {
    let mut flags = TransportFlags::HAS_TEMPO
        | TransportFlags::HAS_BEATS_TIMELINE
        | TransportFlags::HAS_SECONDS_TIMELINE
        | TransportFlags::HAS_TIME_SIGNATURE;
    if info.playing {
        flags |= TransportFlags::IS_PLAYING;
    }
    TransportEvent {
        header: EventHeader::new_core(0, EventFlags::empty()),
        flags,
        song_pos_beats: BeatTime::from_float(info.beats),
        song_pos_seconds: SecondsTime::from_float(info.seconds),
        tempo: info.tempo_bpm,
        tempo_inc: 0.0,
        loop_start_beats: BeatTime::from_float(0.0),
        loop_end_beats: BeatTime::from_float(0.0),
        loop_start_seconds: SecondsTime::from_float(0.0),
        loop_end_seconds: SecondsTime::from_float(0.0),
        bar_start: BeatTime::from_float(info.bar_beats),
        bar_number: info.bar as i32,
        time_signature_numerator: u16::from(info.beats_per_bar),
        time_signature_denominator: u16::from(info.beat_unit),
    }
}
