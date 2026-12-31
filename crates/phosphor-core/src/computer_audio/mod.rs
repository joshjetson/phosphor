//! The computer's own sound, as an input: what a browser, a music app or
//! anything else on this machine plays, recorded onto an audio track as a
//! microphone would be.
//!
//! Each system has its own way to it, and each lives behind
//! [`ComputerAudio`] so that everything that decides from it — whether it
//! is offered, which app, what to say when it is refused — is tried with a
//! made-up source and no capture at all:
//!
//! * **macOS 13 and later**: ScreenCaptureKit, the system's screen-capture
//!   service, which can give the sound of one chosen application or of
//!   everything but Phosphor. It needs the Screen Recording permission,
//!   which the system asks for the first time.
//! * **Windows**: the output device's loopback — everything playing,
//!   Phosphor's own sound included.
//! * **Linux**: the sound server's "Monitor of …" source, where the device
//!   list shows one — everything playing, Phosphor included.
//! * Anywhere else, over SSH, or with no audio at all: not available, and
//!   said so in words.
//!
//! However it is captured, the sound goes the same way: the capture's own
//! thread converts it to the engine's rate (see [`feed`]) and pushes it
//! into a ring like the interface's (see [`crate::audio_input`]), which the
//! output callback reads a block at a time. Nothing on the audio thread
//! ever waits for the capture.

mod feed;
#[cfg(any(windows, target_os = "linux"))]
mod loopback;
#[cfg(target_os = "macos")]
mod mac;

use std::sync::{Arc, Mutex};

use crate::audio_input::{InputReceiver, InputSender, InputStatus};

pub use feed::{computer_ring, Convert, MakeConvert};
pub(crate) use feed::Feed;

/// One application that can be recorded, as the system names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct AppInfo {
    /// How the system knows it from every other — a bundle identifier on
    /// macOS (`com.google.Chrome`). What a song keeps.
    pub id: String,
    /// What the player calls it: Chrome, Safari, Spotify.
    pub name: String,
}

/// What of the computer's sound a track records.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Target {
    /// Everything the computer plays — but Phosphor, where the system can
    /// leave it out.
    #[default]
    Everything,
    /// One application's sound alone.
    App(AppInfo),
}

impl Target {
    /// The target in words: "all computer audio", or the app's name.
    #[must_use]
    pub fn words(&self) -> &str {
        match self {
            Self::Everything => "all computer audio",
            Self::App(app) => &app.name,
        }
    }
}

/// Whether this computer's sound can be recorded here, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Ready {
        /// One app at a time can be chosen, rather than only everything.
        picks_apps: bool,
        /// What is captured includes Phosphor's own sound: monitoring it
        /// would feed back, and a song playing while it records is in the
        /// take.
        hears_itself: bool,
    },
    /// Not here, and why, in words.
    Unavailable(String),
}

impl Availability {
    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }
}

/// Why a capture did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// The system has not been given permission to record (macOS: Screen
    /// Recording). It has been asked for, where it can be.
    NotAllowed,
    /// The chosen app is not running.
    NotOpen(String),
    /// Anything else, in words.
    Failed(String),
}

/// A capture running, held where it was started. Dropping it stops the
/// capture.
pub struct Capture {
    _running: Box<dyn std::any::Any>,
    /// What it records.
    pub target: Target,
    /// Why the system stopped it, once it has.
    stopped: Arc<Mutex<Option<String>>>,
    /// What to tell the player about what it records, when it is not quite
    /// what was asked for.
    note: Option<String>,
}

impl Capture {
    /// A capture that keeps `running` alive while it lasts.
    pub(crate) fn new(running: impl std::any::Any, target: Target) -> Self {
        Self { _running: Box::new(running), target, stopped: Arc::default(), note: None }
    }

    /// One that records something other than what was asked, and says so.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(crate) fn noted(mut self, note: Option<String>) -> Self {
        self.note = note;
        self
    }

    /// What it records, when that needs saying.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// One the system may stop by itself, saying why into `stopped`.
    #[cfg(target_os = "macos")]
    pub(crate) fn stopped_by(mut self, stopped: Arc<Mutex<Option<String>>>) -> Self {
        self.stopped = stopped;
        self
    }

    /// Why the system stopped the capture, said once: the permission
    /// taken back, the display asleep.
    pub fn take_stopped(&self) -> Option<String> {
        self.stopped.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
    }
}

/// A capture started: the running capture, the ring's far end for the
/// engine, and what both ends report into.
pub type Opened = (Capture, InputReceiver, Arc<InputStatus>);

/// Where the computer's sound comes from: the system's, or a made-up one.
pub trait ComputerAudio {
    /// Whether it can be recorded here. Asks nothing of the player and
    /// starts nothing.
    fn availability(&self) -> Availability;

    /// The applications that could be recorded one at a time, A to Z —
    /// none where only everything can be. Asks nothing of the player.
    fn apps(&self) -> Vec<AppInfo>;

    /// Start capturing `target`, converted to `rate`. On macOS the first
    /// start is what makes the system ask for permission.
    fn open(&self, rate: u32, target: &Target) -> Result<Opened, OpenError>;
}

/// The system's own way to its sound, on this platform, converting what it
/// captures to the engine's rate with the converter it is given.
#[derive(Clone)]
pub struct SystemComputerAudio {
    convert: MakeConvert,
}

impl SystemComputerAudio {
    /// The system's capture, converting with what `convert` makes.
    #[must_use]
    pub fn new(convert: MakeConvert) -> Self {
        Self { convert }
    }
}

impl ComputerAudio for SystemComputerAudio {
    fn availability(&self) -> Availability {
        if over_ssh() {
            return Availability::Unavailable("over SSH the computer's sound is not yours".into());
        }
        platform::availability()
    }

    fn apps(&self) -> Vec<AppInfo> {
        let mut apps = platform::apps();
        sort_apps(&mut apps);
        apps
    }

    fn open(&self, rate: u32, target: &Target) -> Result<Opened, OpenError> {
        match self.availability() {
            Availability::Unavailable(why) => Err(OpenError::Failed(why)),
            Availability::Ready { .. } => platform::open(rate, target, &self.convert),
        }
    }
}

/// The input a Linux capture opens, from the input devices' names: one
/// whose name says monitor — the sound server's "Monitor of …" — or else
/// the default input, which the player may have set to a monitor in
/// pavucontrol, said in the answer's words.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn monitor_or_default(names: &[String]) -> (Option<usize>, Option<&'static str>) {
    match names.iter().position(|n| n.to_lowercase().contains("monitor")) {
        Some(at) => (Some(at), None),
        None => (None, Some("sys: the default input \u{b7} make it a Monitor in pavucontrol")),
    }
}

/// Whether Phosphor is being run from another machine.
fn over_ssh() -> bool {
    std::env::var_os("SSH_CONNECTION").is_some() || std::env::var_os("SSH_TTY").is_some()
}

/// A to Z the way a person reads a list, each app once.
fn sort_apps(apps: &mut Vec<AppInfo>) {
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.id == b.id);
}

#[cfg(target_os = "macos")]
use mac as platform;

#[cfg(any(windows, target_os = "linux"))]
use loopback as platform;

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
mod platform {
    use super::{AppInfo, Availability, MakeConvert, OpenError, Opened, Target};

    pub(super) fn availability() -> Availability {
        Availability::Unavailable("this system can't record its own sound".into())
    }

    pub(super) fn apps() -> Vec<AppInfo> {
        Vec::new()
    }

    pub(super) fn open(_rate: u32, _target: &Target, _convert: &MakeConvert) -> Result<Opened, OpenError> {
        Err(OpenError::Failed("this system can't record its own sound".into()))
    }
}

/// A source with no sound to give: a run with no audio, and why.
#[derive(Debug, Clone)]
pub struct NoComputerAudio(pub String);

impl ComputerAudio for NoComputerAudio {
    fn availability(&self) -> Availability {
        Availability::Unavailable(self.0.clone())
    }

    fn apps(&self) -> Vec<AppInfo> {
        Vec::new()
    }

    fn open(&self, _rate: u32, _target: &Target) -> Result<Opened, OpenError> {
        Err(OpenError::Failed(self.0.clone()))
    }
}

/// A made-up source, for tests and pictures: the availability and the apps
/// it is given, and a capture with nothing behind it. What each start was
/// for is kept, and the ring's near end, so a test can play the part of
/// the system's capture and push sound in.
#[derive(Clone)]
pub struct FakeComputerAudio {
    pub availability: Availability,
    pub apps: Vec<AppInfo>,
    /// What the next start answers instead of starting, if anything.
    pub refuse: Option<OpenError>,
    /// Every target started, in order.
    pub opened: Arc<Mutex<Vec<Target>>>,
    /// Every start asked for, refused or not: each one a call into the
    /// system's capture service on a real source.
    pub attempts: Arc<std::sync::atomic::AtomicUsize>,
    /// The near end of the newest capture's ring.
    pub sender: Arc<Mutex<Option<InputSender>>>,
}

impl FakeComputerAudio {
    /// A source that picks apps, as a Mac's does, with these running.
    #[must_use]
    pub fn with_apps(names: &[&str]) -> Self {
        let apps = names
            .iter()
            .map(|name| AppInfo { id: format!("app.{}", name.to_lowercase().replace(' ', "-")), name: (*name).to_string() })
            .collect();
        Self {
            availability: Availability::Ready { picks_apps: true, hears_itself: false },
            apps,
            refuse: None,
            opened: Arc::default(),
            attempts: Arc::default(),
            sender: Arc::default(),
        }
    }
}

impl ComputerAudio for FakeComputerAudio {
    fn availability(&self) -> Availability {
        self.availability.clone()
    }

    fn apps(&self) -> Vec<AppInfo> {
        let mut apps = self.apps.clone();
        sort_apps(&mut apps);
        apps
    }

    fn open(&self, rate: u32, target: &Target) -> Result<Opened, OpenError> {
        self.attempts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Some(refusal) = self.refuse.clone() {
            return Err(refusal);
        }
        if let Target::App(app) = target {
            if !self.apps.iter().any(|a| a.id == app.id) {
                return Err(OpenError::NotOpen(app.name.clone()));
            }
        }
        let (sender, receiver, status) = computer_ring(rate);
        self.opened.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(target.clone());
        *self.sender.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sender);
        Ok((Capture::new((), target.clone()), receiver, status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Linux: a monitor input is taken where one is listed; where none is,
    /// the default input, and the player told what that means.
    #[test]
    fn linux_takes_a_monitor_or_says_it_records_the_default_input() {
        let names = |list: &[&str]| list.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(monitor_or_default(&names(&["default", "Monitor of Built-in Audio"])), (Some(1), None));
        let (at, said) = monitor_or_default(&names(&["default", "pulse", "sysdefault:CARD=PCH"]));
        assert_eq!(at, None, "a microphone passed for a monitor");
        assert!(said.is_some_and(|s| s.contains("default input") && s.chars().count() <= 60), "{said:?}");
    }

    #[test]
    fn a_made_up_source_starts_what_it_is_asked_for_and_refuses_an_app_that_is_closed() {
        let fake = FakeComputerAudio::with_apps(&["Spotify", "chrome", "Safari"]);
        let names: Vec<String> = fake.apps().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["chrome", "Safari", "Spotify"], "not A to Z as a person reads it");
        let safari = fake.apps().into_iter().find(|a| a.name == "Safari").unwrap();
        let (capture, _, _) = fake.open(48_000, &Target::App(safari.clone())).ok().unwrap();
        assert_eq!(capture.target.words(), "Safari");
        assert!(fake.sender.lock().unwrap().is_some());
        let gone = AppInfo { id: "app.music".into(), name: "Music".into() };
        assert_eq!(fake.open(48_000, &Target::App(gone)).err(), Some(OpenError::NotOpen("Music".into())));
        assert_eq!(*fake.opened.lock().unwrap(), [Target::App(safari)]);
        assert_eq!(Target::Everything.words(), "all computer audio");
        assert!(!NoComputerAudio("no audio".into()).availability().is_ready());
    }
}
