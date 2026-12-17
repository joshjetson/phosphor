//! CLAP plugins, through clack.
//!
//! [`load`] does every main-thread step — load the file, make the instance,
//! hand it its saved state, read its controls and ports, activate it — and
//! returns the processor for the audio thread with the home half kept at
//! home ([`crate::live`]). [`Main`] is that home half.

mod core;
pub(crate) mod handlers;

use std::ffi::CString;
use std::path::Path;
use std::sync::atomic::Ordering;

use clack_extensions::audio_ports::{AudioPortInfoBuffer, AudioPortFlags, PluginAudioPorts};
use clack_extensions::latency::PluginLatency;
use clack_extensions::note_ports::{NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_extensions::render::{PluginRender, RenderMode};
use clack_extensions::state::PluginState;
use clack_host::prelude::*;

pub(crate) use self::core::Core;
use self::handlers::{MainThread, PhosphorHost, Shared};
use crate::live::{self, ParamDesc};

/// A processor that has stopped, on its way home.
pub(crate) struct Stopped(StoppedPluginAudioProcessor<PhosphorHost>);

/// What [`load`] gives back.
pub(crate) struct Loaded {
    pub core: Core,
    pub params: Vec<ParamDesc>,
    pub latency: u32,
    pub key: u64,
}

/// The half of a CLAP plugin that stays at home.
pub(crate) struct Main {
    instance: PluginInstance<PhosphorHost>,
    params: Vec<ParamDesc>,
    /// Samples of delay it reported when it was activated.
    pub latency: u32,
}

impl Main {
    /// Deactivate the plugin and destroy it.
    pub fn put_away(mut self, stopped: Stopped) {
        if stopped.0.matches(&self.instance) {
            self.instance.deactivate(stopped.0);
        }
    }

    /// Give the plugin the main-thread callback it asked for.
    pub fn service(&mut self) {
        let asked = self.instance.access_shared_handler(|shared| shared.callback.swap(false, Ordering::AcqRel));
        if asked {
            self.instance.call_on_main_thread_callback();
        }
    }

    /// The plugin's state as it saves it now.
    pub fn save_state(&mut self) -> Option<Vec<u8>> {
        let handle = self.instance.plugin_handle();
        let state = handle.get_extension::<PluginState>()?;
        let mut bytes = Vec::new();
        state.save(&handle, &mut bytes).ok()?;
        Some(bytes)
    }

    /// Every control's value now, in panel order.
    pub fn values(&mut self) -> Vec<f64> {
        let handle = self.instance.plugin_handle();
        let ext = handle.get_extension::<PluginParams>();
        self.params
            .iter()
            .map(|p| {
                ext.as_ref()
                    .and_then(|ext| ext.get_value(&handle, ClapId::new(p.id)))
                    .unwrap_or(p.default)
            })
            .collect()
    }

    /// What the plugin calls `value` of control `index`.
    pub fn value_text(&mut self, index: usize, value: f64) -> Option<String> {
        let id = self.params.get(index)?.id;
        let handle = self.instance.plugin_handle();
        let ext = handle.get_extension::<PluginParams>()?;
        let mut buffer = [0u8; 64];
        let text = ext.value_to_text(&handle, ClapId::new(id), value, &mut buffer).ok()?;
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        Some(String::from_utf8_lossy(&text[..end]).into_owned())
    }
}

fn host_info() -> HostInfo {
    // Only fails on an interior NUL, which none of these have.
    HostInfo::new("Phosphor", "Phosphor", "https://github.com/joshjetson/phosphor", env!("CARGO_PKG_VERSION"))
        .unwrap_or_else(|_| unreachable!("the host's own strings have no NUL in them"))
}

/// Load plugin `id` from the file at `path`, hand it `state` (when there is
/// any), and activate it for this thread's audio configuration.
///
/// # Errors
///
/// A sentence for the player: the file would not load, has no such plugin,
/// refused to start, or refused its saved state.
pub(crate) fn load(path: &Path, id: &str, state: &[u8], effect: bool) -> Result<Loaded, String> {
    let config = live::audio_config();
    // SAFETY: loading a plugin runs its code. That is what hosting one is;
    // the crash marker and the skip list are the guard against the plugins
    // that do not survive it.
    let entry = unsafe { PluginEntry::load(path) }.map_err(|e| format!("would not load ({e})"))?;
    let plugin_id = CString::new(id).map_err(|_| "has an id Phosphor cannot read".to_string())?;
    let mut instance = PluginInstance::<PhosphorHost>::new(
        |_| Shared::default(),
        |_| MainThread,
        &entry,
        &plugin_id,
        &host_info(),
    )
    .map_err(|e| format!("would not start ({e})"))?;

    let handle = instance.plugin_handle();
    if !state.is_empty() {
        let ext = handle.get_extension::<PluginState>().ok_or("cannot take back its saved state")?;
        ext.load(&handle, &mut &state[..]).map_err(|_| "refused its saved state".to_string())?;
    }
    let params = read_params(&handle);
    let ports = Ports::read(&handle);
    let note_port = if effect { None } else { note_port(&handle) };
    if config.offline {
        if let Some(render) = handle.get_extension::<PluginRender>() {
            let _ = render.set(&handle, RenderMode::Offline);
        }
    }

    let audio = PluginAudioConfiguration {
        sample_rate: config.sample_rate,
        min_frames_count: 1,
        max_frames_count: config.max_block as u32,
    };
    let stopped = instance.activate(|_, _| (), audio).map_err(|e| format!("would not activate ({e})"))?;
    // Asked once it is active, which is when the standard says the answer
    // holds.
    let handle = instance.plugin_handle();
    let latency = handle.get_extension::<PluginLatency>().map_or(0, |ext| ext.get(&handle));
    let address = live::adopt(live::Main::Clap(Main { instance, params: params.clone(), latency }));
    let key = address.key;
    let core = Core::new(stopped, address, &ports, note_port, &params, config);
    Ok(Loaded { core, params, latency, key })
}

/// The controls a player can turn: everything but the hidden and the
/// read-only, in the plugin's own order.
fn read_params(handle: &PluginMainThreadHandle) -> Vec<ParamDesc> {
    let Some(ext) = handle.get_extension::<PluginParams>() else { return Vec::new() };
    let mut buffer = ParamInfoBuffer::new();
    (0..ext.count(handle))
        .filter_map(|index| {
            let info = ext.get_info(handle, index, &mut buffer)?;
            if info.flags.intersects(ParamInfoFlags::IS_HIDDEN | ParamInfoFlags::IS_READONLY) {
                return None;
            }
            let steps = if info.flags.contains(ParamInfoFlags::IS_STEPPED) {
                ((info.max_value - info.min_value).round().max(0.0) as u32).saturating_add(1)
            } else {
                0
            };
            let name = String::from_utf8_lossy(info.name).into_owned();
            Some(ParamDesc {
                id: info.id.get(),
                name: if name.is_empty() { format!("control {}", index + 1) } else { name },
                min: info.min_value,
                max: info.max_value,
                default: info.default_value,
                steps,
                modulatable: info.flags.contains(ParamInfoFlags::IS_MODULATABLE),
            })
        })
        .collect()
}

/// The plugin's audio ports: how many channels each has, and which one is
/// the main one each way.
pub(crate) struct Ports {
    pub inputs: Vec<usize>,
    pub outputs: Vec<usize>,
    pub main_in: Option<usize>,
    pub main_out: Option<usize>,
}

impl Ports {
    fn read(handle: &PluginMainThreadHandle) -> Self {
        let ext = handle.get_extension::<PluginAudioPorts>();
        let side = |is_input: bool| -> (Vec<usize>, Option<usize>) {
            let Some(ext) = ext.as_ref() else {
                // A plugin with no audio-ports extension has none; the
                // standard says a stereo pair is not to be assumed.
                return (Vec::new(), None);
            };
            let mut buffer = AudioPortInfoBuffer::new();
            let mut channels = Vec::new();
            let mut main = None;
            for index in 0..ext.count(handle, is_input) {
                let Some(info) = ext.get(handle, index, is_input, &mut buffer) else { continue };
                if main.is_none() && info.flags.contains(AudioPortFlags::IS_MAIN) {
                    main = Some(channels.len());
                }
                channels.push(info.channel_count as usize);
            }
            let main = main.or((!channels.is_empty()).then_some(0));
            (channels, main)
        };
        let (inputs, main_in) = side(true);
        let (outputs, main_out) = side(false);
        Self { inputs, outputs, main_in, main_out }
    }
}

/// The note port notes go to, and whether it takes CLAP's own note events
/// (rather than raw MIDI).
fn note_port(handle: &PluginMainThreadHandle) -> Option<(u16, bool)> {
    let ext = handle.get_extension::<PluginNotePorts>()?;
    let mut buffer = NotePortInfoBuffer::new();
    let count = ext.count(handle, true).min(u32::from(u16::MAX));
    (0..count).find_map(|index| {
        let info = ext.get(handle, index, true, &mut buffer)?;
        let dialects = info.supported_dialects;
        dialects
            .intersects(NoteDialects::CLAP | NoteDialects::MIDI)
            .then(|| (index as u16, dialects.contains(NoteDialects::CLAP)))
    })
}
