//! Where loaded plugins live, and the thread that owns them.
//!
//! A plugin is two halves. The half the audio thread runs — its processor —
//! is built here and handed over in a box (see [`crate::faces`]). The other
//! half stays on the thread that made it: the instance itself, which is the
//! only thing allowed to activate the plugin, save or load its state, answer
//! its requests for a callback, and at the end deactivate and destroy it.
//! Both standards insist on that split, and both insist those calls come
//! from one thread.
//!
//! That thread is called the plugin's *home*: whichever thread loaded it.
//! For the live song it is the screen's thread; for an export it is the
//! render's own. Each home keeps its plugins in a table of its own
//! (thread-local, so no other thread can reach them by mistake), keyed by a
//! number the processor carries.
//!
//! # Coming home
//!
//! A processor can be dropped anywhere — most often on the audio thread,
//! when a track is deleted or an instrument replaced. It never takes its
//! plugin down with it there: it stops processing (an audio-thread call, so
//! that is the right place for it) and posts itself home on a channel made
//! before it left, which takes no lock and allocates nothing. The home
//! deactivates and destroys the plugin the next time it is [`serviced`]. A
//! processor dropped on its own home thread is put away at once.
//!
//! [`serviced`]: service

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use crossbeam_channel::{Receiver, Sender};

use crate::clap;

/// How many processors can be on their way home at once before the next
/// one is leaked rather than blocked on. A home is serviced every frame, so
/// this is a burst of deletions, not a backlog.
const RETURNS: usize = 256;

/// The rate and largest block plugins are activated for on this thread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioConfig {
    pub sample_rate: f64,
    pub max_block: usize,
    /// Rendering faster than real time: plugins are told so, where they can
    /// be, so they may use their best quality.
    pub offline: bool,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self { sample_rate: 48_000.0, max_block: 4096, offline: false }
    }
}

/// One plugin control as the panel needs it: the plugin's own id, its name,
/// its range in its own units, how many positions it has when it is
/// stepped (0 when it is continuous), and whether it takes a modulation on
/// top of its value — CLAP's parameter mod, which an LFO uses so the
/// plugin's own setting, and its saved state, stay where the player put it.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamDesc {
    pub id: u32,
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub steps: u32,
    pub modulatable: bool,
}

impl ParamDesc {
    /// A 0–1 knob position in the plugin's units.
    #[must_use]
    pub fn plain(&self, knob: f32) -> f64 {
        self.min + f64::from(knob.clamp(0.0, 1.0)) * (self.max - self.min)
    }

    /// A value in the plugin's units as a 0–1 knob position.
    #[must_use]
    pub fn normalise(&self, plain: f64) -> f32 {
        let span = self.max - self.min;
        if span <= 0.0 { 0.0 } else { ((plain - self.min) / span).clamp(0.0, 1.0) as f32 }
    }

    /// One step of the control, in its own units: a position of a stepped
    /// one, else `1 / fine` of a continuous one's travel.
    #[must_use]
    pub fn stride(&self, fine: f64) -> f64 {
        let span = self.max - self.min;
        if self.steps > 1 { span / f64::from(self.steps - 1) } else { span / fine }
    }

    /// A value in the plugin's units as Phosphor reads it when the plugin
    /// has no words of its own: a stepped control as its whole number, a
    /// 0–1 control as a percentage (the way the built-ins' levels read, and
    /// short enough for the narrow strip), anything else to the precision
    /// its range deserves.
    #[must_use]
    pub fn text(&self, plain: f64) -> String {
        let span = (self.max - self.min).abs();
        if self.steps <= 1 && self.min >= 0.0 && self.max <= 1.0 {
            format!("{:.0}%", plain * 100.0)
        } else if self.steps > 1 || span >= 100.0 {
            format!("{plain:.0}")
        } else if span >= 10.0 {
            format!("{plain:.1}")
        } else {
            format!("{plain:.2}")
        }
    }
}

/// A processor sent home to be put away.
pub(crate) enum Returning {
    Clap(clap::Stopped),
    Vst3(crate::vst::Stopped),
}

/// A processor on its way home, with the key of its other half.
type Homecoming = (u64, Returning);

struct Home {
    /// This thread's number, nonzero once it is a home.
    id: u64,
    next_key: u64,
    plugins: HashMap<u64, Main>,
    back: (Sender<Homecoming>, Receiver<Homecoming>),
    config: AudioConfig,
}

/// The half of a plugin that stays at home.
pub(crate) enum Main {
    Clap(clap::Main),
    Vst3(crate::vst::Main),
}

static NEXT_HOME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

thread_local! {
    static HOME: RefCell<Option<Home>> = const { RefCell::new(None) };
    /// This thread's home number, or 0. Read when a processor is dropped,
    /// which may be on the audio thread: a `Cell` read, no allocation.
    static HOME_ID: Cell<u64> = const { Cell::new(0) };
}

fn with_home<R>(f: impl FnOnce(&mut Home) -> R) -> R {
    HOME.with(|cell| {
        let mut home = cell.borrow_mut();
        let home = home.get_or_insert_with(|| {
            let id = NEXT_HOME.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            HOME_ID.with(|c| c.set(id));
            Home {
                id,
                next_key: 1,
                plugins: HashMap::new(),
                back: crossbeam_channel::bounded(RETURNS),
                config: AudioConfig::default(),
            }
        });
        f(home)
    })
}

/// Set the rate and largest block this thread's plugins are activated for.
/// A plugin already loaded keeps the configuration it was activated with.
pub fn set_audio_config(config: AudioConfig) {
    with_home(|home| home.config = config);
}

/// This thread's configuration.
#[must_use]
pub fn audio_config() -> AudioConfig {
    with_home(|home| home.config)
}

/// What a processor needs to find its way home: the home's number, the key
/// of its other half, and the channel back.
#[derive(Clone)]
pub(crate) struct Address {
    pub home: u64,
    pub key: u64,
    pub back: Sender<Homecoming>,
}

/// Keep `main` at home, and give back the address its processor carries.
pub(crate) fn adopt(main: Main) -> Address {
    with_home(|home| {
        let key = home.next_key;
        home.next_key += 1;
        home.plugins.insert(key, main);
        Address { home: home.id, key, back: home.back.0.clone() }
    })
}

/// A processor is done with its plugin. Called from its `Drop`, on whatever
/// thread that is: put away at once at home, posted home from anywhere else.
pub(crate) fn come_home(address: &Address, returning: Returning) {
    let here = HOME_ID.with(Cell::get);
    if here == address.home {
        // At home, the table is free unless this drop happened inside a
        // call that holds it — then the channel takes it, as from abroad.
        let put_away = HOME.with(|cell| match cell.try_borrow_mut() {
            Ok(mut home) => {
                if let Some(home) = home.as_mut() {
                    put_away(home, address.key, returning);
                }
                None
            }
            Err(_) => Some(returning),
        });
        if let Some(returning) = put_away {
            post(address, returning);
        }
    } else {
        post(address, returning);
    }
}

fn post(address: &Address, returning: Returning) {
    if let Err(full) = address.back.try_send((address.key, returning)) {
        // A full channel, or a home that has gone: leaked rather than freed
        // here, which may be the audio thread. One plugin's memory is a
        // smaller harm than a glitch, and this is not expected to happen.
        std::mem::forget(full.into_inner());
    }
}

/// Whether this thread is a plugin home — the "main thread" a plugin asks
/// about.
#[must_use]
pub fn is_home() -> bool {
    HOME_ID.with(Cell::get) != 0
}

fn put_away(home: &mut Home, key: u64, returning: Returning) {
    let Some(main) = home.plugins.remove(&key) else {
        // Its home half is already gone; this was the last of it, and this
        // is home, so letting it go here is putting it away.
        drop(returning);
        return;
    };
    match (main, returning) {
        (Main::Clap(main), Returning::Clap(stopped)) => main.put_away(stopped),
        (Main::Vst3(main), Returning::Vst3(stopped)) => main.put_away(stopped),
        // A key is only ever shared by the two halves of one plugin.
        (main, returning) => {
            drop(returning);
            drop(main);
        }
    }
    #[cfg(test)]
    PUT_AWAY_ON.with(|log| log.borrow_mut().push(home.id));
}

#[cfg(test)]
thread_local! {
    /// Which home each plugin was put away on, for the tests that prove it
    /// is never the audio thread.
    pub(crate) static PUT_AWAY_ON: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// The home's regular duty, every frame: put away whatever came home, and
/// give each plugin that asked for one its main-thread callback.
pub fn service() {
    HOME.with(|cell| {
        let Ok(mut home) = cell.try_borrow_mut() else { return };
        let Some(home) = home.as_mut() else { return };
        while let Ok((key, returning)) = home.back.1.try_recv() {
            put_away(home, key, returning);
        }
        for main in home.plugins.values_mut() {
            match main {
                Main::Clap(main) => main.service(),
                // A VST3 asks for nothing between calls that needs a tick.
                Main::Vst3(_) => {}
            }
        }
    });
}

/// Whether any plugin lives on this thread: while one does, [`service`]
/// is owed its regular pass.
#[must_use]
pub fn has_plugins() -> bool {
    HOME.with(|cell| match cell.try_borrow() {
        Ok(home) => home.as_ref().is_some_and(|h| !h.plugins.is_empty()),
        // Borrowed: the home is at work, so there is a plugin to serve.
        Err(_) => true,
    })
}

/// Run `f` on the home half of plugin `key`, if it lives on this thread.
pub(crate) fn with_main<R>(key: u64, f: impl FnOnce(&mut Main) -> R) -> Option<R> {
    HOME.with(|cell| {
        let mut home = cell.try_borrow_mut().ok()?;
        home.as_mut()?.plugins.get_mut(&key).map(f)
    })
}

/// The plugin's state as it saves it now, or `None` when it is not loaded
/// here or would not save. The second blob is a VST3 controller's, empty
/// for CLAP.
#[must_use]
pub fn save_state(key: u64) -> Option<(Vec<u8>, Vec<u8>)> {
    with_main(key, |main| match main {
        Main::Clap(main) => main.save_state().map(|s| (s, Vec::new())),
        Main::Vst3(main) => main.save_state(),
    })
    .flatten()
}

/// Every control's value now, in the plugin's own units and panel order.
#[must_use]
pub fn values(key: u64) -> Option<Vec<f64>> {
    with_main(key, |main| match main {
        Main::Clap(main) => main.values(),
        Main::Vst3(main) => main.values(),
    })
}

/// Samples of delay the plugin reported when it was activated: a lookup,
/// cheap enough to draw from.
#[must_use]
pub fn latency(key: u64) -> Option<u32> {
    with_main(key, |main| match main {
        Main::Clap(main) => main.latency,
        Main::Vst3(main) => main.latency,
    })
}

/// What the plugin calls `value` of control `index`: `-6.0 dB`, `Saw`.
#[must_use]
pub fn value_text(key: u64, index: usize, value: f64) -> Option<String> {
    with_main(key, |main| match main {
        Main::Clap(main) => main.value_text(index, value),
        Main::Vst3(main) => main.value_text(index, value),
    })
    .flatten()
}

/// How many plugins live on this thread.
#[must_use]
pub fn count() -> usize {
    HOME.with(|cell| cell.borrow().as_ref().map_or(0, |home| home.plugins.len()))
}
