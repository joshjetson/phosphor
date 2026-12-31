//! Space+I, `I` on the tracks, and a file dropped on the window: a file
//! brought into the song. A MIDI file goes to the MIDI import, as it always
//! has (`midi_files`); a WAV or an MP3 becomes an audio clip.
//!
//! The reading — decode, conversion to the song's rate, the tempo guess,
//! the song's own copy — is `phosphor_app::audio_track::import`'s, on its
//! own thread, a progress line up and Esc stopping it. Where the clip goes
//! and what it becomes is `phosphor_app::state::audio_import`'s. This is
//! the glue: it asks, watches, and lays what came back into the song as
//! one undo step — on the cursor's audio track by the road a paste takes,
//! or on a new audio track named after the file, the road adding a track
//! takes.

use super::*;

use std::path::PathBuf;

use phosphor_app::audio_track::import::{self, ImportJob, Imported, Request};
use phosphor_app::state::audio_import::{import_words, imported_clip, ImportTarget};
use phosphor_app::state::clip_place::Landing as ClipLanding;
use phosphor_app::state::{Clip, PickerPurpose};

use crate::state::undo::StateSlice;

/// The columns the bottom bar's mode tag takes with the space before it
/// and the gap after (` -- SELECT --   `), and the last column, where the
/// bar marks a message it had to cut: what the words beside it cannot have.
pub(super) const MODE_TAG: u16 = 17;

impl App {
    /// How wide the import's words are made: the bar's room beside its
    /// mode tag, 43 columns in the smallest terminal and never past the
    /// 60 every message keeps to.
    fn words_width(&self) -> usize {
        usize::from(self.screen_w.saturating_sub(MODE_TAG).clamp(40, 60))
    }
}

/// An import under way, and where it was asked for: the tick its clips
/// start on and the track the cursor was on — kept by the track's id, so
/// a track moved or deleted meanwhile is not landed on by its old row.
#[derive(Debug, Default)]
pub(crate) struct AudioImport {
    job: Option<ImportJob>,
    at: i64,
    track: Option<usize>,
}

impl App {
    /// Space+I and `I`: the files that can come in — MIDI files, WAVs and
    /// MP3s — in the folder the last import was in, else the projects
    /// folder.
    pub(crate) fn open_import_picker(&mut self) {
        let dir = self.browse_imports.clone().unwrap_or_else(|| self.projects_dir());
        crate::debug_log::user(&format!("file picker: import from {}", dir.display()));
        self.nav.file_picker.show(PickerPurpose::Import, dir, None);
    }

    /// The picker's answer, or a typed path: a MIDI file's tracks, or an
    /// audio file as a clip.
    pub(crate) fn do_import(&mut self, path: &str) {
        let path = PathBuf::from(path.trim());
        if phosphor_app::midi_file::is_midi_path(&path) {
            return self.do_import_midi(&path.display().to_string());
        }
        self.import_audio_files(vec![path]);
    }

    /// Bring `paths` in as audio clips — one onto the cursor's audio track,
    /// several each onto a new track — read on the import's own thread.
    pub(crate) fn import_audio_files(&mut self, paths: Vec<PathBuf>) {
        // A take lands on the armed track when recording stops; an import
        // arriving under it would leave it guessing which.
        if self.engine.transport.is_recording() {
            return self.flash("stop recording first (spc+r) \u{00b7} then import");
        }
        if self.audio_importing() {
            return self.flash("an import is running \u{00b7} esc stops it");
        }
        if let [one] = paths.as_slice() {
            if let Some(why) = import::refusal(one) {
                let name = one.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                return self.flash(format!("{}: {why}", phosphor_app::state::elide_right(&name, 20)));
            }
        }
        let folder = self.recordings_folder();
        let (rate, song) = (self.nav.sample_rate, self.guess_context());
        let requests: Vec<Request> =
            paths.into_iter().map(|source| Request { source, rate, folder: folder.clone(), song }).collect();
        crate::debug_log::user(&format!("import audio \u{2192} {} file(s) into {}", requests.len(), folder.display()));
        match ImportJob::start(requests) {
            Ok(job) => {
                self.flash(job.line(self.words_width()));
                let at = self.grid_place(self.engine.transport.position_ticks());
                let track = self.nav.current_track().and_then(|t| t.mixer_id);
                self.audio_import = AudioImport { job: Some(job), at, track };
            }
            Err(why) => self.flash(why),
        }
    }

    /// Whether a file is being imported now.
    pub(crate) fn audio_importing(&self) -> bool {
        self.audio_import.job.is_some()
    }

    /// Esc while a file imports: it stops at its next chunk, and nothing
    /// of it is kept.
    pub(crate) fn cancel_audio_import(&mut self) {
        if let Some(job) = &self.audio_import.job {
            job.cancel();
            let line = job.line(self.words_width());
            self.flash(line);
        }
    }

    /// Quitting, or the song closing: stop an import and wait for it.
    pub(crate) fn abandon_audio_import(&mut self) {
        if let Some(job) = self.audio_import.job.take() {
            job.cancel();
            let _ = job.outcome();
        }
    }

    /// Once a frame: the progress line, or what the import brought, laid in.
    pub(crate) fn poll_audio_import(&mut self) {
        let Some(job) = &self.audio_import.job else { return };
        if !job.finished() {
            let line = job.line(self.words_width());
            return self.flash(line);
        }
        let Some(job) = self.audio_import.job.take() else { return };
        match job.outcome() {
            Ok(answers) => {
                let (read, failed): (Vec<_>, Vec<_>) = answers.into_iter().partition(Result::is_ok);
                let read: Vec<Imported> = read.into_iter().flatten().collect();
                let failed: Vec<String> = failed.into_iter().filter_map(Result::err).collect();
                self.land_imports(read, &failed);
            }
            Err(why) if why == import::CANCELLED => self.flash("import stopped \u{00b7} nothing was added"),
            Err(why) => self.flash(why),
        }
    }

    /// What the import brought, into the song as one undo step, and said.
    fn land_imports(&mut self, read: Vec<Imported>, failed: &[String]) {
        if read.is_empty() {
            let why = failed.first().cloned().unwrap_or_else(|| "nothing to import".into());
            return self.flash(why);
        }
        // A held ruler point is put down first, its carry a step of its own.
        self.drop_held_edit();
        let at = self.audio_import.at;
        let asked = self.audio_import.track.and_then(|id| self.nav.tracks.iter().position(|t| t.mixer_id == Some(id)));
        let mut words = if let [one] = read.as_slice() {
            let (clip, bars) = imported_clip(one, at, &self.nav.tempo);
            let target = self.nav.import_target(asked, clip.start_tick, clip.end_tick());
            let words = import_words(one, &clip, bars, target, self.words_width());
            match target {
                ImportTarget::Track(track) => match self.land_clips(&[], vec![ClipLanding { track, clip }], None, "import audio") {
                    Ok(landed) => self.select_landed(&landed.at),
                    Err(why) => return self.flash(why.unwrap_or_else(|| "nothing was imported".into())),
                },
                ImportTarget::NewTrack => self.import_on_new_tracks(vec![(one, clip)], asked),
            }
            words
        } else {
            let clips: Vec<(&Imported, Clip)> = read.iter().map(|one| (one, imported_clip(one, at, &self.nav.tempo).0)).collect();
            let count = clips.len();
            self.import_on_new_tracks(clips, asked);
            format!("imported {count} files on {count} new tracks")
        };
        if let Some(first) = failed.first() {
            words = if failed.len() == 1 { format!("{words} \u{00b7} {first}") } else { format!("{words} \u{00b7} {} could not be read", failed.len()) };
            words = phosphor_app::state::elide_right(&words, self.words_width());
        }
        self.flash(words);
    }

    /// Each clip on a new audio track of its own, named after its file, in
    /// order after the track the import was asked from — where adding a
    /// track puts one — as one undo step that takes them all back.
    fn import_on_new_tracks(&mut self, clips: Vec<(&Imported, Clip)>, asked: Option<usize>) {
        if let Some(row) = asked {
            self.nav.track_cursor = row;
        }
        let mut made = Vec::with_capacity(clips.len());
        for (one, mut clip) in clips {
            let landing = self.nav.new_track_landing();
            self.create_audio_track();
            let idx = self.land(landing);
            let Some(track) = self.nav.tracks.get_mut(idx) else { continue };
            // A track for a file, not a microphone: nothing arms it, and the
            // input stays shut — an import never asks for the mic.
            track.name = one.name.chars().take(crate::state::TrackState::NAME_CHARS).collect();
            track.armed = false;
            track.monitor = false;
            track.sync_to_audio();
            clip.number = 1;
            track.clips = vec![clip];
            self.resync_track_clips_to_audio(idx, 0);
            made.push(idx);
        }
        if made.is_empty() {
            return;
        }
        let after: Vec<StateSlice> = made
            .iter()
            .filter_map(|&idx| Some(StateSlice::Track { track_idx: idx, track: Some(Box::new(self.nav.tracks.get(idx)?.clone())) }))
            .collect();
        // Undone from the last track up, so each removal leaves the ones
        // still to go where the step says they are.
        let before: Vec<StateSlice> = made.iter().rev().map(|&track_idx| StateSlice::Track { track_idx, track: None }).collect();
        self.nav.push_undo_step(StateSlice::Group(before), StateSlice::Group(after), "import audio");
        let at: Vec<(usize, usize)> = made.iter().map(|&idx| (idx, 0)).collect();
        self.select_landed(&at);
    }

    /// A paste from the terminal. Files dropped on the window — a paste
    /// naming nothing but files that can come in — import, when nothing on
    /// the screen is taking typed text (or the import picker is up, which
    /// the drop answers). Anything else is typed, key by key, exactly as
    /// the terminal sent a paste before it marked them.
    pub(crate) fn take_paste(&mut self, text: &str) {
        // A question is answered by a key the player meant, never by a
        // letter that happens to be in a path or a paste.
        if self.nav.confirm_modal.open {
            crate::debug_log::user("paste ignored: a y/n question is up");
            return;
        }
        let picker_waits = self.nav.file_picker.open && self.nav.file_picker.purpose == PickerPurpose::Import;
        if !self.nav.keys_spoken_for() || picker_waits {
            if let Some(files) = dropped_files(text) {
                crate::debug_log::user(&format!("dropped {} file(s)", files.len()));
                self.nav.file_picker.close();
                if self.nav.space_menu.open {
                    self.nav.space_menu.toggle();
                }
                let (midi, audio): (Vec<PathBuf>, Vec<PathBuf>) =
                    files.into_iter().partition(|f| phosphor_app::midi_file::is_midi_path(f));
                for file in &midi {
                    self.do_import_midi(&file.display().to_string());
                }
                if !audio.is_empty() {
                    self.import_audio_files(audio);
                }
                return;
            }
        }
        // A line ends once, however the clipboard ended it: `\r\n` is one
        // Enter, not two.
        let text = text.replace("\r\n", "\n");
        for c in text.chars() {
            let code = match c {
                '\r' | '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                c => KeyCode::Char(c),
            };
            // A capital comes from the terminal with Shift held.
            let modifiers = if c.is_uppercase() { KeyModifiers::SHIFT } else { KeyModifiers::NONE };
            self.take_event(Event::Key(crossterm::event::KeyEvent::new(code, modifiers)));
        }
    }

    /// Where new recordings and imports go: the song's sidecar once it has
    /// a file, the scratch folder until then.
    pub(crate) fn recordings_folder(&self) -> PathBuf {
        match self.session_path.as_deref() {
            Some(session) => phosphor_app::sampler::sidecar::sidecar_dir(session),
            None => phosphor_app::audio_track::scratch::folder(),
        }
    }
}

/// The files a paste names, when every word of it is one that exists and
/// can be imported — what a terminal types when a file is dropped on it:
/// a path, or several, with a space as `\ ` or the whole path in quotes.
/// `None` for anything else, which is typing, not a drop.
#[must_use]
pub(crate) fn dropped_files(text: &str) -> Option<Vec<PathBuf>> {
    let words = shell_words(text.trim())?;
    let files: Vec<PathBuf> = words.into_iter().map(PathBuf::from).collect();
    let all_ours = !files.is_empty()
        && files.iter().all(|f| f.is_file() && (import::can_read(f) || phosphor_app::midi_file::is_midi_path(f)));
    all_ours.then_some(files)
}

/// The words of `text` the way a shell splits them: spaces between, a
/// backslash keeping the next character, quotes keeping what is in them.
/// On Windows a backslash is the path's own separator, so it is kept as it
/// is — terminals there quote a dropped path with spaces instead.
/// A `file://` URL — what some terminals drop — is its path. `None` when a
/// quote is left open.
fn shell_words(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut chars = text.chars();
    let mut started = false;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '\\') if !cfg!(windows) => {
                word.extend(chars.next());
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if started || !word.is_empty() {
        words.push(word);
    }
    Some(words.into_iter().map(|w| w.strip_prefix("file://").map_or(w.clone(), str::to_string)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_path_reads_the_way_a_shell_reads_it() {
        assert_eq!(shell_words("/a/b.wav").unwrap(), ["/a/b.wav"]);
        if cfg!(windows) {
            // The separator survives, and a quoted path keeps its spaces.
            assert_eq!(
                shell_words(r#"C:\Music\beat.wav "C:\My Music\a b.wav""#).unwrap(),
                [r"C:\Music\beat.wav", r"C:\My Music\a b.wav"]
            );
        } else {
            assert_eq!(shell_words(r"/My\ Music/a\ b.wav /c.mp3").unwrap(), ["/My Music/a b.wav", "/c.mp3"]);
        }
        assert_eq!(shell_words("'/My Music/a b.wav' \"/c d.mid\"").unwrap(), ["/My Music/a b.wav", "/c d.mid"]);
        assert_eq!(shell_words("file:///tmp/x.wav").unwrap(), ["/tmp/x.wav"]);
        assert!(shell_words("'/open").is_none());
    }
}
