//! The computer's own sound as an audio track's input, as the application
//! sees it: whether it can be had here, the capture running and how late
//! its sound arrives, what went wrong in words, which track's choice the
//! capture follows, and the list a Mac player picks one app from.
//!
//! A track records the computer when its input is `sys` — the step after
//! the interface's last input. What of the computer it records is the
//! track's own, kept in the song: all computer audio, or on a Mac one app.
//! One capture runs at a time, so the armed tracks on `sys` record one
//! thing between them — the first of them in the song decides it, and a
//! key that would set two armed tracks on two apps says so instead (see
//! [`conflict`]).
//!
//! Monitoring is off on a `sys` track: the computer already plays the
//! sound, and hearing it again through Phosphor would double it. Where the
//! capture includes Phosphor's own sound (Windows, Linux) it may not be
//! turned on at all — it would feed back on itself.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use phosphor_core::audio_input::InputStatus;
use phosphor_core::computer_audio::{AppInfo, Availability, OpenError, Target};

use crate::state::add_browser::filter::find;
use crate::state::narrowing::Narrowing;
use crate::state::{elide_right, TrackState};

/// The three letters a track's input cell says for the computer.
pub const LABEL: &str = "sys";

/// The system's capture of its own sound, converting to the engine's rate
/// with the import's band-limited converter run a block at a time — handed
/// to the engine from here, which knows nothing of DSP.
#[must_use]
pub fn system_capture() -> phosphor_core::computer_audio::SystemComputerAudio {
    phosphor_core::computer_audio::SystemComputerAudio::new(std::sync::Arc::new(|from, to| {
        let mut streaming = phosphor_dsp::resample::Streaming::new(from, to);
        Box::new(move |input: &[f32], out: &mut Vec<f32>| streaming.push(input, out))
    }))
}

/// The config key that remembers the player said yes to recording the
/// computer's sound on this machine — asked once, before the first
/// capture on a Mac, so the system's own permission dialog never comes
/// out of nowhere.
pub const AGREED_KEY: &str = "computer_audio_agreed";

/// The question asked before that first capture.
pub const QUESTION: &str = "sys records the computer's sound \u{b7} macOS will ask for Screen Recording \u{b7} y/n";

/// The columns a message has beside a mode tag in a 60-column terminal:
/// what is said about the computer's sound keeps its point inside them.
pub const BAR_WIDTH: usize = 43;

/// What is said when the armed track `other` records another app than the
/// one asked for: one capture can only take one of them.
#[must_use]
pub fn conflict_words(other: &str) -> String {
    super::devices::fit_to(other, " records another app \u{b7} disarm it", BAR_WIDTH)
}

/// A capture running.
#[derive(Debug, Clone)]
pub struct OpenComputer {
    pub target: Target,
    pub status: Arc<InputStatus>,
}

/// What went wrong with the capture the song wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The system has not been allowed to record (macOS: Screen
    /// Recording).
    NotAllowed,
    /// The app chosen is not running; tried again while a track wants it.
    NotOpen(String),
    /// It would not start, and why.
    Failed(String),
    /// It ran, and the system stopped it, and why.
    Stopped(String),
}

impl From<OpenError> for Trouble {
    fn from(error: OpenError) -> Self {
        match error {
            OpenError::NotAllowed => Self::NotAllowed,
            OpenError::NotOpen(name) => Self::NotOpen(name),
            OpenError::Failed(why) => Self::Failed(why),
        }
    }
}

/// The computer's sound, as the application knows it.
#[derive(Debug, Clone)]
pub struct ComputerSetup {
    /// Whether it can be had here — asked of the system at launch, and
    /// again when the setup card opens.
    pub availability: Availability,
    /// The capture, while one runs.
    pub open: Option<OpenComputer>,
    /// Why the capture the song wants is not running.
    pub trouble: Option<Trouble>,
    /// The list of apps, while it is up.
    pub picker: Option<SourcePicker>,
    /// What the terminal Phosphor runs in is called — the app the
    /// permission is given to.
    pub terminal: String,
}

impl Default for ComputerSetup {
    fn default() -> Self {
        Self {
            availability: Availability::Unavailable("no audio this run".into()),
            open: None,
            trouble: None,
            picker: None,
            terminal: terminal_name(None),
        }
    }
}

impl ComputerSetup {
    /// Whether a track's input can step to `sys` here.
    #[must_use]
    pub fn offered(&self) -> bool {
        self.availability.is_ready()
    }

    /// Whether one app at a time can be picked, rather than everything.
    #[must_use]
    pub fn picks_apps(&self) -> bool {
        matches!(self.availability, Availability::Ready { picks_apps: true, .. })
    }

    /// Whether the capture includes Phosphor's own sound.
    #[must_use]
    pub fn hears_itself(&self) -> bool {
        matches!(self.availability, Availability::Ready { hears_itself: true, .. })
    }

    /// What a track choosing `target` records here: its app where one app
    /// can be picked, everything where it cannot — a song from a Mac keeps
    /// its app for when it is opened on one again.
    #[must_use]
    pub fn effective<'a>(&self, target: &'a Target) -> &'a Target {
        const EVERYTHING: &Target = &Target::Everything;
        if self.picks_apps() {
            target
        } else {
            EVERYTHING
        }
    }

    /// The running capture's status, if one runs.
    #[must_use]
    pub fn status(&self) -> Option<&InputStatus> {
        self.open.as_ref().map(|open| &*open.status)
    }

    /// How late the capture's sound arrives, measured, in milliseconds at
    /// `rate` — `None` until it has been.
    #[must_use]
    pub fn measured_ms(&self, rate: u32) -> Option<f32> {
        let frames = self.status()?.round_trip.load(Ordering::Relaxed);
        (frames > 0).then(|| frames as f32 * 1000.0 / rate.max(1) as f32)
    }

    /// What is wrong for a track recording `target`, as a line for its
    /// clip view: not available here, not allowed, the app not open, or
    /// another app the capture is following. `None` when it is fine, or
    /// nothing has been tried yet.
    #[must_use]
    pub fn trouble_for(&self, target: &Target) -> Option<String> {
        if let Availability::Unavailable(why) = &self.availability {
            return Some(format!("computer audio isn't available here \u{b7} {why}"));
        }
        let target = self.effective(target);
        if let Some(open) = self.open.as_ref().filter(|open| &open.target != target) {
            return Some(format!("one app at a time \u{b7} recording {} now", open.target.words()));
        }
        Some(match self.trouble.as_ref()? {
            Trouble::NotAllowed => {
                "not allowed \u{b7} System Settings \u{203a} Privacy & Security \u{203a} Screen Recording".to_string()
            }
            Trouble::NotOpen(name) => format!("records {name} \u{b7} not open \u{b7} open it, or o picks another"),
            Trouble::Failed(why) | Trouble::Stopped(why) => why.clone(),
        })
    }

    /// The setup card's row, under the label `sys`: what recording the
    /// computer's sound is doing here.
    #[must_use]
    pub fn card_words(&self) -> String {
        match (&self.availability, &self.open, &self.trouble) {
            (Availability::Unavailable(why), _, _) => format!("not here \u{b7} {why}"),
            (_, Some(open), _) => format!("recording {}", open.target.words()),
            (_, None, Some(Trouble::NotAllowed)) => "not allowed \u{b7} enter opens the setting".into(),
            (_, None, Some(Trouble::NotOpen(name))) => format!("{name} isn't open"),
            (_, None, Some(Trouble::Failed(why) | Trouble::Stopped(why))) => why.clone(),
            (_, None, None) => "computer audio \u{b7} an audio track's input".into(),
        }
    }

    /// What is said the moment a capture is refused for want of
    /// permission: which setting, for which app, and that it must be
    /// reopened — macOS only lets it record after that. Short enough to
    /// stand whole beside a mode tag in a 60-column terminal; the path to
    /// the setting is on the clip view's line and the setup card.
    #[must_use]
    pub fn not_allowed_words(&self) -> String {
        let (lead, rest) = ("Screen Recording: allow ", ", reopen it");
        let room = BAR_WIDTH.saturating_sub(lead.len() + rest.len()).max(4);
        format!("{lead}{}{rest}", elide_right(&self.terminal, room))
    }
}

/// What the terminal called `term_program` (its `TERM_PROGRAM`) is called
/// in System Settings.
#[must_use]
pub fn terminal_name(term_program: Option<&str>) -> String {
    match term_program {
        Some("Apple_Terminal") => "Terminal".into(),
        Some("iTerm.app") => "iTerm2".into(),
        Some("vscode") => "VS Code".into(),
        Some("WezTerm") => "WezTerm".into(),
        Some("ghostty") => "Ghostty".into(),
        Some(other) if !other.is_empty() => other.into(),
        _ => "your terminal".into(),
    }
}

/// Whether a track records the computer: an audio track on `sys`.
fn on_computer(track: &TrackState) -> bool {
    track.is_audio() && track.input.is_computer()
}

/// What the song wants captured now, and for which track: the first armed
/// audio track on `sys` decides.
#[must_use]
pub fn wanted(tracks: &[TrackState]) -> Option<(usize, Target)> {
    tracks.iter().enumerate().find(|(_, t)| t.armed && on_computer(t)).map(|(i, t)| (i, t.computer.clone()))
}

/// The name of an armed track on `sys`, other than the one at `idx`, that
/// records something other than `target` — the one capture can only take
/// one of them.
#[must_use]
pub fn conflict<'a>(tracks: &'a [TrackState], idx: usize, target: &Target) -> Option<&'a str> {
    tracks
        .iter()
        .enumerate()
        .find(|(i, t)| *i != idx && t.armed && on_computer(t) && &t.computer != target)
        .map(|(_, t)| t.name.as_str())
}

/// What is said when the track at `idx` would record `target` beside the
/// armed track named in the answer, which records something else: the one
/// capture can only take one of them. `None` when nothing is in the way,
/// or where only everything can be recorded anyway.
#[must_use]
pub fn refusal(setup: &ComputerSetup, tracks: &[TrackState], idx: usize, target: &Target) -> Option<String> {
    let other = conflict(tracks, idx, target).filter(|_| setup.picks_apps())?;
    Some(conflict_words(other))
}

/// The list a Mac player picks what a track records from: all computer
/// audio first, then the apps running, A to Z. Typing narrows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePicker {
    /// The track it chooses for.
    pub track_idx: usize,
    pub apps: Vec<AppInfo>,
    /// The choice in force.
    pub current: Target,
    pub filter: String,
    pub cursor: usize,
    /// The app chosen before that is not running now, listed all the same.
    gone: Option<String>,
}

impl SourcePicker {
    /// The list for the track at `track_idx`, choosing among `apps`, the
    /// cursor on what it records now. An app chosen before that is not
    /// running keeps a line, so the choice is not lost from sight.
    #[must_use]
    pub fn new(track_idx: usize, mut apps: Vec<AppInfo>, current: Target) -> Self {
        let mut gone = None;
        if let Target::App(app) = &current {
            if !apps.iter().any(|a| a.id == app.id) {
                apps.push(app.clone());
                gone = Some(app.id.clone());
            }
        }
        let mut picker = Self { track_idx, apps, current, filter: String::new(), cursor: 0, gone };
        picker.cursor = picker.rows().iter().position(|r| *r == picker.current).unwrap_or(0);
        picker
    }

    /// The lines as they stand: everything first, then the apps, those the
    /// typing finds.
    #[must_use]
    pub fn rows(&self) -> Vec<Target> {
        let wanted = self.filter.to_lowercase();
        let everything = Target::Everything;
        let keep = |words: &str| wanted.is_empty() || find(words, &wanted).is_some();
        let mut rows: Vec<Target> = keep(everything.words()).then_some(everything).into_iter().collect();
        rows.extend(self.apps.iter().filter(|a| keep(&a.name)).cloned().map(Target::App));
        rows
    }

    /// The line under the cursor.
    #[must_use]
    pub fn chosen(&self) -> Option<Target> {
        self.rows().into_iter().nth(self.cursor)
    }

    /// Whether `target` is the app chosen before that is not running now.
    #[must_use]
    pub fn closed(&self, target: &Target) -> bool {
        matches!(target, Target::App(app) if self.gone.as_deref() == Some(app.id.as_str()))
    }
}

impl Narrowing for SourcePicker {
    fn typed(&mut self) -> &mut String {
        &mut self.filter
    }

    fn cursor(&mut self) -> &mut usize {
        &mut self.cursor
    }

    fn typed_text(&self) -> &str {
        &self.filter
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::project::TrackKind;

    fn app(name: &str) -> AppInfo {
        AppInfo { id: format!("app.{}", name.to_lowercase()), name: name.into() }
    }

    fn audio(name: &str, armed: bool, computer: Option<Target>) -> TrackState {
        let mut track = TrackState::new(name, 0, armed, TrackKind::Audio, Vec::new());
        if let Some(target) = computer {
            track.input = phosphor_core::audio_input::InputChoice::Computer;
            track.computer = target;
        }
        track
    }

    /// The first armed track on `sys` decides what is captured; an armed
    /// track on another app is named as the conflict, an unarmed one or
    /// one on the interface never is.
    #[test]
    fn the_first_armed_track_on_the_computer_decides() {
        let chrome = Target::App(app("Chrome"));
        let tracks = vec![
            audio("mic", true, None),
            audio("idle", false, Some(Target::Everything)),
            audio("web", true, Some(chrome.clone())),
            audio("radio", true, Some(Target::Everything)),
        ];
        assert_eq!(wanted(&tracks), Some((2, chrome.clone())));
        assert_eq!(conflict(&tracks, 2, &chrome), Some("radio"));
        assert_eq!(conflict(&tracks, 3, &Target::Everything), Some("web"));
        assert_eq!(conflict(&tracks, 1, &chrome), Some("radio"), "an unarmed track's choice still meets the armed one");
        assert_eq!(wanted(&tracks[..2]), None, "an unarmed track or the interface asked for a capture");
    }

    /// The list: everything first, then the apps; the cursor on the choice
    /// in force; a chosen app that is not running still listed; typing
    /// narrows it, and a backspace widens it again.
    #[test]
    fn the_source_list_starts_on_the_choice_and_narrows_as_typed() {
        let running = vec![app("Chrome"), app("Spotify")];
        let picker = SourcePicker::new(0, running.clone(), Target::App(app("Spotify")));
        assert_eq!(picker.rows().len(), 3);
        assert_eq!(picker.chosen(), Some(Target::App(app("Spotify"))));
        let mut picker = SourcePicker::new(0, running.clone(), Target::App(app("Music")));
        assert_eq!(picker.rows().len(), 4, "a chosen app not running lost its line");
        assert!(picker.closed(&Target::App(app("Music"))));
        assert!(!picker.closed(&Target::App(app("Chrome"))));
        assert_eq!(picker.chosen(), Some(Target::App(app("Music"))));
        picker.type_letter('s');
        picker.type_letter('p');
        assert_eq!(picker.rows(), [Target::App(app("Spotify"))]);
        assert_eq!(picker.cursor, 0);
        assert!(picker.backspace() && picker.backspace() && !picker.backspace());
        assert_eq!(picker.rows()[0], Target::Everything);
    }

    /// Every word the screen shows about the computer fits a 60-column
    /// message, whatever the terminal is called.
    #[test]
    fn the_words_fit_and_say_what_to_do() {
        let mut setup = ComputerSetup {
            availability: Availability::Ready { picks_apps: true, hears_itself: false },
            terminal: terminal_name(Some("iTerm.app")),
            ..ComputerSetup::default()
        };
        assert_eq!(setup.not_allowed_words(), "Screen Recording: allow iTerm2, reopen it");
        setup.terminal = "A Terminal With A Very Long Name Indeed".into();
        assert!(setup.not_allowed_words().chars().count() <= BAR_WIDTH);
        assert!(setup.not_allowed_words().ends_with("reopen it"));
        assert!(conflict_words("a long track name here").ends_with("disarm it"));
        assert_eq!(terminal_name(Some("Apple_Terminal")), "Terminal");
        assert_eq!(terminal_name(None), "your terminal");
        setup.trouble = Some(Trouble::NotOpen("Spotify".into()));
        let words = setup.trouble_for(&Target::Everything).unwrap();
        assert!(words.contains("Spotify") && words.contains("o picks another"), "{words}");
        assert!(setup.card_words().contains("Spotify"));
        setup.availability = Availability::Unavailable("over SSH the computer's sound is not yours".into());
        assert!(setup.trouble_for(&Target::Everything).unwrap().starts_with("computer audio isn't available here"));
        assert!(!setup.offered());
    }
}
