//! What Phosphor answers when a CLAP plugin asks its host something.
//!
//! Small on purpose. A plugin may ask for a main-thread callback (it gets
//! one on the home's next service), say its state or latency changed (noted),
//! log (to the debug log), and ask which thread it is on (the home thread is
//! the main thread; any other is audio). What Phosphor does not do yet —
//! restarting a plugin with a new configuration, rescanning its parameters
//! while it runs — is answered politely and ignored.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use clack_extensions::audio_ports::{AudioPortRescanFlags, HostAudioPorts, HostAudioPortsImpl};
use clack_extensions::latency::{HostLatency, HostLatencyImpl};
use clack_extensions::log::{HostLog, HostLogImpl, LogSeverity};
use clack_extensions::note_ports::{HostNotePorts, HostNotePortsImpl, NoteDialects, NotePortRescanFlags};
use clack_extensions::params::{HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags};
use clack_extensions::state::{HostState, HostStateImpl};
use clack_extensions::thread_check::{HostThreadCheck, HostThreadCheckImpl};
use clack_host::prelude::*;

/// The host, as clack needs it described.
pub(crate) struct PhosphorHost;

impl HostHandlers for PhosphorHost {
    type Shared<'a> = Shared;
    type MainThread<'a> = MainThread;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Self::Shared<'_>) {
        builder
            .register::<HostLog>()
            .register::<HostThreadCheck>()
            .register::<HostParams>()
            .register::<HostState>()
            .register::<HostLatency>()
            .register::<HostAudioPorts>()
            .register::<HostNotePorts>();
    }
}

/// What any of the plugin's threads may touch.
#[derive(Default)]
pub(crate) struct Shared {
    /// The plugin asked for `on_main_thread`.
    pub callback: AtomicBool,
}

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {
        tracing::debug!("a CLAP plugin asked to be restarted; Phosphor does not restart plugins yet");
    }

    fn request_process(&self) {}

    fn request_callback(&self) {
        self.callback.store(true, Ordering::Release);
    }
}

impl HostLogImpl for Shared {
    fn log(&self, severity: LogSeverity, message: &str) {
        if severity > LogSeverity::Debug {
            tracing::debug!("plugin [{severity}] {message}");
        }
    }
}

impl HostThreadCheckImpl for Shared {
    fn is_main_thread(&self) -> bool {
        crate::live::is_home()
    }

    fn is_audio_thread(&self) -> bool {
        !crate::live::is_home()
    }
}

impl HostParamsImplShared for Shared {
    fn request_flush(&self) {}
}

/// What only the home thread touches.
#[derive(Default)]
pub(crate) struct MainThread {
    /// The plugin's state changed since it was last saved.
    pub dirty: Cell<bool>,
    /// The plugin's latency changed.
    pub latency_changed: Cell<bool>,
}

impl MainThreadHandler<'_> for MainThread {}

impl HostStateImpl for MainThread {
    fn mark_dirty(&self) {
        self.dirty.set(true);
    }
}

impl HostLatencyImpl for MainThread {
    fn changed(&self) {
        self.latency_changed.set(true);
    }
}

impl HostParamsImplMainThread for MainThread {
    fn rescan(&self, _flags: ParamRescanFlags) {}

    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

impl HostAudioPortsImpl for MainThread {
    fn is_rescan_flag_supported(&self, _flag: AudioPortRescanFlags) -> bool {
        false
    }

    fn rescan(&self, _flags: AudioPortRescanFlags) {}
}

impl HostNotePortsImpl for MainThread {
    fn supported_dialects(&self) -> NoteDialects {
        NoteDialects::CLAP | NoteDialects::MIDI
    }

    fn rescan(&self, _flags: NotePortRescanFlags) {}
}
