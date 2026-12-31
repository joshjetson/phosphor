//! App methods: recording the computer's own sound — the capture started
//! when an armed track first needs it and stopped when none does, the
//! list a Mac player picks one app from (`o` on a `sys` input), and what
//! is said along the way.
//!
//! What can be had, what went wrong and which track's choice wins are
//! [`phosphor_app::audio_track::computer`]'s; this starts and stops the
//! capture and hands its ring to the engine, the way `audio_devices` does
//! for the interface. A capture starts only on something the player does
//! — `sys` chosen on an armed track, a `sys` track armed, R — never because
//! a song opened: on a Mac a capture lights the screen-recording light in
//! the menu bar, and the first one asks for permission.

use std::time::{Duration, Instant};

use super::*;

use phosphor_app::audio_track::computer::{self, OpenComputer, SourcePicker, Trouble, BAR_WIDTH};
use phosphor_app::audio_track::devices::fit_to;
use phosphor_app::state::narrowing::Narrowing;
use phosphor_core::computer_audio::Target;

/// How often an app that was not open is looked for again, while a track
/// wants it.
const RETRY: Duration = Duration::from_secs(1);

/// How long an armed track's input rests on `sys` before its capture
/// starts: long enough that Enter stepping through to in1 never starts one.
const REST: Duration = Duration::from_secs(1);

/// How long a take of the computer may hear nothing before the player is
/// told — an app paused, or one that will not let itself be recorded.
const QUIET: Duration = Duration::from_secs(3);

/// The level under which the computer counts as silent.
const SILENT: f32 = 0.000_5;

/// The capture running, and what it was asked for — which on a system
/// that records only everything is not what it says it records.
pub(crate) struct ComputerCapture {
    pub(crate) asked: Target,
    pub(crate) capture: phosphor_core::computer_audio::Capture,
}

impl App {
    /// What the song wants captured, as this system can capture it: one
    /// app where apps can be picked, everything where they cannot.
    fn computer_wanted(&self) -> Option<Target> {
        let (_, target) = computer::wanted(&self.nav.tracks)?;
        Some(self.nav.audio_setup.computer.effective(&target).clone())
    }

    /// Start the capture an armed `sys` track wants, if it is not running.
    /// Answers whether one runs. Called on the player's own actions only.
    pub(crate) fn ensure_computer(&mut self) -> bool {
        let Some(target) = self.computer_wanted() else { return false };
        if self.computer_capture.as_ref().is_some_and(|c| c.asked == target) {
            return true;
        }
        self.start_computer(target)
    }

    /// Start capturing `target`, in place of whatever was: said in words
    /// when it cannot. An app that is not open is looked for again once a
    /// second while a track wants it.
    fn start_computer(&mut self, target: Target) -> bool {
        self.computer_retry = None;
        // The first capture on a Mac asks in words before the system asks
        // with its own dialog.
        if self.ask_computer_question() {
            return false;
        }
        let Some(handoff) = self.computer_handoff.as_ref() else {
            let words = "no sound device this run";
            self.nav.audio_setup.computer.trouble = Some(Trouble::Failed(words.into()));
            self.flash(words);
            return false;
        };
        // One handover at a time, as for the interface.
        if handoff.is_full() {
            self.flash("computer audio is still starting \u{b7} try again");
            return false;
        }
        // The old capture stops first: one runs at a time.
        self.computer_capture = None;
        self.nav.audio_setup.computer.open = None;
        let rate = self.nav.audio_setup.sample_rate;
        match self.computer_audio.open(rate, &target) {
            Ok((capture, receiver, status)) => {
                if handoff.try_send(receiver).is_err() {
                    self.flash("computer audio is still starting \u{b7} try again");
                    return false;
                }
                crate::debug_log::log("AUDIO", &format!("computer audio: {}", target.words()));
                let setup = &mut self.nav.audio_setup.computer;
                setup.open = Some(OpenComputer { target: target.clone(), status });
                setup.trouble = None;
                if setup.hears_itself() {
                    self.flash("Phosphor records too \u{b7} mute the click");
                }
                // What the system could give, when not quite what was
                // asked — Linux recording its default input.
                if let Some(note) = capture.note() {
                    self.flash(note.to_string());
                }
                self.computer_capture = Some(ComputerCapture { asked: target, capture });
                true
            }
            Err(error) => {
                let trouble = Trouble::from(error);
                crate::debug_log::log("AUDIO", &format!("computer audio refused: {trouble:?}"));
                let words = match &trouble {
                    Trouble::NotAllowed => self.nav.audio_setup.computer.not_allowed_words(),
                    Trouble::NotOpen(name) => {
                        self.computer_retry = Some(Instant::now() + RETRY);
                        fit_to(name, " isn't open \u{b7} open it to record", BAR_WIDTH)
                    }
                    Trouble::Failed(why) | Trouble::Stopped(why) => why.clone(),
                };
                self.nav.audio_setup.computer.trouble = Some(trouble);
                self.flash(words);
                false
            }
        }
    }

    /// Stop the capture: nothing wants it.
    fn stop_computer(&mut self) {
        if self.computer_capture.take().is_some() {
            crate::debug_log::log("AUDIO", "computer audio stopped");
        }
        let setup = &mut self.nav.audio_setup.computer;
        setup.open = None;
        // An app not open matters only while a track wants it.
        if matches!(setup.trouble, Some(Trouble::NotOpen(_))) {
            setup.trouble = None;
        }
        self.computer_retry = None;
    }

    /// Once a frame: the system stopping the capture, said; the capture
    /// stopped when no armed track wants it, or moved when the app they
    /// want changed (an undo); an app that was not open looked for again;
    /// and a take hearing nothing, said.
    pub(crate) fn follow_computer(&mut self) {
        if let Some(why) = self.computer_capture.as_ref().and_then(|c| c.capture.take_stopped()) {
            self.computer_capture = None;
            self.nav.audio_setup.computer.open = None;
            self.flash(format!("computer audio stopped \u{b7} {why}"));
            self.nav.audio_setup.computer.trouble = Some(Trouble::Stopped(why));
        }
        let wanted = self.computer_wanted();
        let running = self.computer_capture.as_ref().map(|c| c.asked.clone());
        match (wanted, running) {
            (None, Some(_)) => self.stop_computer(),
            (None, None) => {
                if matches!(self.nav.audio_setup.computer.trouble, Some(Trouble::NotOpen(_))) {
                    self.stop_computer();
                }
            }
            (Some(wanted), Some(running)) if wanted != running => {
                self.start_computer(wanted);
            }
            (Some(wanted), None) if self.computer_retry.is_some_and(|at| Instant::now() >= at) => {
                // Looked for in the cheap list of running apps first: the
                // capture service is asked only once the app is there,
                // never once a second from this thread.
                let running = match &wanted {
                    Target::App(app) => self.computer_audio.apps().iter().any(|a| a.id == app.id),
                    Target::Everything => true,
                };
                if !running {
                    self.computer_retry = Some(Instant::now() + RETRY);
                } else {
                    // Quietly: the clip view already says it is not open,
                    // and a flash a second would bury everything.
                    let words = self.status_message.clone();
                    if !self.start_computer(wanted) {
                        self.status_message = words;
                    }
                }
            }
            (Some(_), None) => self.start_after_rest(),
            _ => {}
        }
        self.watch_quiet_take();
    }

    /// An armed track's input left on `sys` for a moment: its capture
    /// starts. Moved on — another input, another cell, disarmed — it is
    /// forgotten.
    fn start_after_rest(&mut self) {
        let Some((track_idx, since)) = self.computer_rest else { return };
        let resting = self.nav.track_cursor == track_idx
            && self.nav.track_element == crate::state::TrackElement::Input
            && self.nav.tracks.get(track_idx).is_some_and(|t| t.armed && t.is_audio() && t.input.is_computer());
        if !resting {
            self.computer_rest = None;
        } else if since.elapsed() >= REST {
            self.computer_rest = None;
            self.ensure_computer();
        }
    }

    /// Before the first capture on a Mac: the question, unless it has been
    /// answered yes on this computer (or is up already). Answers whether
    /// it was asked, and so whether the capture must wait.
    fn ask_computer_question(&mut self) -> bool {
        if self.computer_agreed || !self.nav.audio_setup.computer.picks_apps() {
            return false;
        }
        if !(self.nav.confirm_modal.open && self.nav.confirm_modal.kind == ConfirmKind::ComputerAudio) {
            self.nav.confirm_modal.show(ConfirmKind::ComputerAudio, computer::QUESTION);
        }
        true
    }

    /// R with a track on sys about to record, before the first capture on
    /// a Mac: the question instead of the take. Answers whether it was
    /// asked.
    pub(crate) fn computer_question_first(&mut self) -> bool {
        let cursor_on_sys = self.nav.current_track().is_some_and(|t| t.is_audio() && t.input.is_computer());
        let armed_on_sys = computer::wanted(&self.nav.tracks).is_some();
        (cursor_on_sys || armed_on_sys) && self.ask_computer_question()
    }

    /// Yes to the question: kept for this computer, and the capture the
    /// song wants started — which is when macOS asks for itself.
    pub(crate) fn agree_to_computer_audio(&mut self) {
        self.computer_agreed = true;
        phosphor_app::config::write(computer::AGREED_KEY, serde_json::Value::Bool(true));
        if self.ensure_computer() || computer::wanted(&self.nav.tracks).is_none() {
            self.flash("sys is ready \u{b7} R records the computer");
        }
    }

    /// A take of the computer that has heard nothing for a few seconds is
    /// said, once: the app is paused, or will not be recorded.
    fn watch_quiet_take(&mut self) {
        let recording = self.engine.transport.is_recording() && self.engine.transport.is_playing();
        let level = self.nav.audio_setup.computer.status().map(|s| {
            let (l, r) = s.meters[0].get();
            l.max(r)
        });
        let Some(level) = level.filter(|_| recording) else {
            self.computer_quiet = None;
            return;
        };
        let (since, heard) = self.computer_quiet.get_or_insert((Instant::now(), false));
        *heard |= level > SILENT;
        if !*heard && since.elapsed() > QUIET {
            *heard = true;
            let words = self.nav.audio_setup.computer.open.as_ref().map_or("the computer", |o| o.target.words());
            let lead = "no sound from ";
            self.flash(format!("{lead}{}", fit_to(words, " yet \u{b7} press play there", BAR_WIDTH - lead.len())));
        }
    }

    /// `o` on an audio track's input: on `sys`, the list of what it can
    /// record — on a Mac; elsewhere, why there is nothing to pick.
    pub(crate) fn computer_source_key(&mut self) {
        let Some(track) = self.nav.current_track().filter(|t| t.is_audio()) else { return };
        if !track.input.is_computer() {
            return self.flash("o is for sys \u{b7} Enter steps the input there");
        }
        let setup = &self.nav.audio_setup.computer;
        if !setup.offered() {
            let why = setup.trouble_for(&track.computer).unwrap_or_default();
            return self.flash(why);
        }
        if !setup.picks_apps() {
            return self.flash("one app: Mac only \u{b7} sys records everything");
        }
        let current = track.computer.clone();
        let apps = self.computer_audio.apps();
        self.nav.audio_setup.computer.picker = Some(SourcePicker::new(self.nav.track_cursor, apps, current));
    }

    /// A key while the source list is up: it takes every key. j/k walk it
    /// until a letter is typed, then letters narrow it; Enter picks, Esc
    /// puts it away with nothing changed.
    pub(crate) fn source_picker_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let Some(picker) = self.nav.audio_setup.computer.picker.as_mut() else { return false };
        let rows = picker.rows().len();
        let walks = picker.list_owns_letters();
        match key.code {
            KeyCode::Esc => self.nav.audio_setup.computer.picker = None,
            KeyCode::Enter => self.choose_source_line(None),
            KeyCode::Down => picker.move_cursor(1, rows),
            KeyCode::Up => picker.move_cursor(-1, rows),
            KeyCode::Char('j') if walks => picker.move_cursor(1, rows),
            KeyCode::Char('k') if walks => picker.move_cursor(-1, rows),
            KeyCode::Backspace => {
                picker.backspace();
            }
            KeyCode::Char(ch) => picker.type_letter(ch),
            _ => {}
        }
        true
    }

    /// The pointer over line `line` of the source list: the cursor there.
    pub(crate) fn point_source_line(&mut self, line: usize) {
        if let Some(picker) = self.nav.audio_setup.computer.picker.as_mut() {
            picker.cursor = line.min(picker.rows().len().saturating_sub(1));
        }
    }

    /// The cursor's line of the source list — or line `line`, clicked —
    /// chosen: one undo step, and the capture moved to it if the track is
    /// armed.
    pub(crate) fn choose_source_line(&mut self, line: Option<usize>) {
        if let Some(line) = line {
            self.point_source_line(line);
        }
        let Some(picker) = self.nav.audio_setup.computer.picker.as_ref() else { return };
        let Some(target) = picker.chosen() else { return };
        let track_idx = picker.track_idx;
        self.nav.audio_setup.computer.picker = None;
        if let Err(why) = self.nav.choose_computer(track_idx, target.clone()) {
            return self.flash(why);
        }
        self.flash(format!("records {} \u{b7} u undoes", target.words()));
        if self.nav.tracks.get(track_idx).is_some_and(|t| t.armed) {
            self.ensure_computer();
        }
    }

    /// A take of the computer starting with the loop on is cut into a
    /// take a lap — not what a three-minute video wants — so it is said,
    /// with the way out. Answers whether it was.
    pub(crate) fn warn_computer_take(&mut self) -> bool {
        if self.nav.loop_editor.enabled {
            self.flash("loop on: a take a lap \u{b7} Space l, Enter: off");
        }
        self.nav.loop_editor.enabled
    }

    /// What is said when a take of the computer lands: how long it is,
    /// and the way to chop it.
    pub(crate) fn computer_take_words(&self, name: &str, frames: u64) -> String {
        let seconds = frames / u64::from(self.nav.audio_setup.sample_rate.max(1));
        format!("take on {name} \u{b7} {}:{:02} \u{b7} C chops it \u{b7} u undoes", seconds / 60, seconds % 60)
    }

    /// What Enter on an audio track's input says it records now.
    pub(crate) fn input_words(&self, track: &phosphor_app::state::TrackState) -> String {
        let word = phosphor_app::audio_track::setup::input_label(track.input);
        let setup = &self.nav.audio_setup;
        if track.input.is_computer() {
            let then = if setup.computer.picks_apps() { "o picks an app" } else { "Enter: next" };
            let lead = "records ";
            let target = setup.computer.effective(&track.computer);
            let what = fit_to(target.words(), &format!(" \u{b7} {then}"), BAR_WIDTH - lead.len());
            return format!("{lead}{what}");
        }
        match setup.missing_input(track.input) {
            Some(why) => format!("{word} records silence \u{b7} {why} \u{b7} Enter for the next input"),
            None => format!("records {word} \u{b7} Enter for the next input"),
        }
    }

    /// `i` on a `sys` track: monitoring it plays the computer's sound a
    /// second time, a little late — allowed, and said, where Phosphor is
    /// left out of the capture; refused where it is in it, since it would
    /// feed back on itself. Answers whether it was refused.
    pub(crate) fn refuse_computer_monitoring(&mut self) -> bool {
        let Some(track) = self.nav.current_track().filter(|t| t.is_audio() && t.input.is_computer()) else { return false };
        if !track.monitor && self.nav.audio_setup.computer.hears_itself() {
            self.flash("can't monitor sys here \u{b7} it would feed back");
            return true;
        }
        false
    }

    /// Enter on the setup card's computer row: on a Mac, the system's
    /// Screen Recording setting opened, where the permission is given.
    pub(crate) fn open_screen_recording_setting(&mut self) {
        if !self.nav.audio_setup.computer.picks_apps() {
            let words = self.nav.audio_setup.computer.card_words();
            return self.flash(words);
        }
        if !cfg!(test) {
            let _ = std::process::Command::new("open")
                .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
                .spawn();
        }
        let words = format!("allow {} there, then reopen it", self.nav.audio_setup.computer.terminal);
        self.flash(words);
    }
}
