//! Saved versions in the terminal front end: when one is kept, the list
//! behind Space+U, going back to one, and the question after a run that did
//! not exit. What a version is, where it lives and how it is written are
//! the application's — see `phosphor_app::versions`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent};

use phosphor_app::versions::{self, running, writer, Home, Reason};
use phosphor_app::wall_clock;

use super::App;
use crate::state::ConfirmKind;

impl App {
    /// The real launch, after the plugin crash note is read: keep versions
    /// from here on — untitled ones in `root`, the autosave folder — leave
    /// this run's note there, and look for a run that ended without
    /// exiting. `copy` is the version a plugin crash names. Answers whether
    /// it asked about one.
    pub(crate) fn start_versions(&mut self, root: Option<PathBuf>, copy: Option<PathBuf>) -> bool {
        self.versions.turn_on(root.clone());
        let Some(root) = root else { return false };
        let swept = versions::sweep_untitled(&root, wall_clock::now());
        if swept > 0 {
            crate::debug_log::system(&format!("{swept} old untitled version folder(s) swept"));
        }
        let left = running::leftovers(&root);
        self.note_running();
        let offer = copy.or_else(|| {
            left.iter().filter_map(running::worth_offering).max_by_key(|v| v.at).map(|v| v.path)
        });
        let Some(path) = offer else { return false };
        let which = versions::which_copy(&path, wall_clock::now());
        let question = format!("Phosphor closed unexpectedly \u{00b7} open {which} copy?  y/n");
        self.pending_version = Some(path);
        self.nav.confirm_modal.show(ConfirmKind::OpenCrashCopy, &question);
        true
    }

    /// Every recording a saved version of an untitled song names — kept
    /// when the waiting recordings are cleared away.
    pub(crate) fn untitled_audio(&self) -> Vec<PathBuf> {
        self.versions.root().map(versions::audio::named_by_untitled).unwrap_or_default()
    }

    /// Tell the autosave folder what this run has open, so the next launch
    /// can tell a crash from a clean exit. Through the one door a song's
    /// path changes by (`set_session_path`), and when an untitled song
    /// first gets a folder.
    pub(crate) fn note_running(&self) {
        let Some(root) = self.versions.root() else { return };
        let untitled = self.session_path.is_none().then(|| self.versions.untitled().map(Path::to_path_buf)).flatten();
        running::write(root, &running::Note { song: self.session_path.clone(), untitled });
    }

    /// Once a frame: hear a finished write, and keep a version when the
    /// clock says one is due. `now` is passed in so a test can turn the
    /// clock without waiting for it.
    pub(crate) fn tick_versions(&mut self, now: Instant) {
        if let Some(done) = self.versions.poll() {
            self.hear_version(&done);
        }
        let recording = self.engine.transport.is_recording();
        if self.versions.due(now, self.nav.undo_stack.edit_id(), recording) {
            self.keep_version(Reason::Auto);
        }
    }

    /// Keep the song as it is now, for `reason`: the snapshot a save takes,
    /// handed to the writer.
    ///
    /// The snapshot is the one part done on this thread, and it reads each
    /// plugin's state as it sounds now (`refresh_plugins`), as a save does:
    /// a heavy plugin can make the frame it happens on a little late, once
    /// every five minutes of changes. Everything else is the writer's.
    pub(crate) fn keep_version(&mut self, reason: Reason) {
        self.keep_version_sparing(reason, None);
    }

    /// [`App::keep_version`], with a version the prune after it must leave.
    fn keep_version_sparing(&mut self, reason: Reason, spare: Option<PathBuf>) {
        if !self.versions.is_on() {
            return;
        }
        let had_folder = self.versions.untitled().is_some();
        let folder = match self.versions.folder(self.session_path.as_deref()) {
            Ok(folder) => folder,
            Err(message) => {
                if let Some(message) = message {
                    self.flash(message);
                }
                return;
            }
        };
        if self.session_path.is_none() && !had_folder {
            self.note_running();
        }
        self.nav.refresh_plugins();
        let song = crate::session::snapshot(&self.nav, &self.engine.transport);
        let at = wall_clock::now();
        self.write_version(writer::Job { folder, at, reason, body: writer::Body::Song(Box::new(song)), spare });
        self.versions.kept(self.nav.undo_stack.edit_id(), Instant::now());
    }

    /// [`App::keep_version`], waited for: the version that holds the song
    /// now — the one written, or the newest when it already held the same.
    pub(crate) fn keep_version_now(&mut self, reason: Reason) -> Option<PathBuf> {
        self.keep_version(reason);
        let done = self.versions.wait()?;
        self.hear_version(&done);
        done.path().cloned()
    }

    /// A save is about to write over `song`: keep the file it replaces, as
    /// it is, named for now like every other version. Skipped by the writer
    /// when the newest version already holds the same. Waited for — a copy
    /// of a file the save is about to write anyway — because the save's
    /// sweep must see it: the audio it names is kept by it. Not counted as
    /// keeping the song on the screen: that is the save's to say, if it
    /// lands.
    pub(crate) fn keep_outgoing(&mut self, song: &Path) {
        if !self.versions.is_on() {
            return;
        }
        let Ok(bytes) = std::fs::read(song) else { return };
        self.write_version(writer::Job {
            folder: versions::folder_of(song),
            at: wall_clock::now(),
            reason: Reason::Saved,
            body: writer::Body::Bytes(bytes),
            spare: None,
        });
        if let Some(done) = self.versions.wait() {
            self.hear_version(&done);
        }
    }

    fn write_version(&mut self, job: writer::Job) {
        if let Some(done) = self.versions.start(job) {
            self.hear_version(&done);
        }
    }

    fn hear_version(&mut self, done: &writer::Done) {
        if let writer::Done::Failed(why) = done {
            crate::debug_log::system(&format!("version not kept: {why}"));
        }
        if let Some(message) = self.versions.heard(done) {
            self.flash(message);
        }
    }

    /// The song's first save, as `song`: the versions it kept while it had
    /// no name move in beside it, before the save writes its recordings.
    /// Answers where they went; the save hands the keeper over to the song
    /// only once it has landed (`versions.move_untitled`).
    pub(crate) fn adopt_untitled_versions(&mut self, song: &Path) -> Option<PathBuf> {
        let untitled = self.versions.untitled()?.to_path_buf();
        if let Some(done) = self.versions.wait() {
            self.hear_version(&done);
        }
        versions::audio::adopt(&untitled, song)
            .map_err(|why| crate::debug_log::system(&format!("versions not moved beside the song: {why}")))
            .ok()
    }

    /// The way out, whichever way it was taken: the write in flight is
    /// waited for, and this run's note goes — a quit has nothing to
    /// recover. A hangup or a terminate keeps a take being recorded and
    /// any changes first, and leaves the note: the player did not choose
    /// to leave, so the next start offers them back.
    pub(crate) fn finish_versions(&mut self, hung_up: bool) {
        if hung_up {
            self.land_takes_before_leaving();
        }
        let keep = hung_up && self.nav.undo_stack.is_changed();
        if keep {
            self.keep_version(Reason::Auto);
        }
        if let Some(done) = self.versions.wait() {
            self.hear_version(&done);
        }
        if let Some(root) = self.versions.root().filter(|_| !keep) {
            running::remove(root);
        }
    }

    /// A terminal closed mid-take: stop, so the take ends where it is, and
    /// put it on the timeline — a MIDI pass from the engine, an audio take
    /// from the writer, finished — so the version kept next holds it.
    fn land_takes_before_leaving(&mut self) {
        if self.engine.transport.is_recording() || self.engine.transport.is_playing() {
            self.stop_playback();
            self.engine.transport.stop_loop_record();
            // The engine ends the pass on its next block or two.
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        while let Ok(snapshot) = self.clip_rx.try_recv() {
            self.receive_take(snapshot, false);
        }
        if let Some(recorder) = self.recorder.take() {
            let events = recorder.finish();
            self.hear_recorder(events);
        }
    }

    // ── The list ──

    /// Space+U: the song's versions, newest first — or a word on why there
    /// are none yet.
    pub(crate) fn open_versions(&mut self) {
        let folder = match self.session_path.as_deref() {
            Some(song) => Some(versions::folder_of(song)),
            None => self.versions.untitled().map(Path::to_path_buf),
        };
        let rows = folder.as_deref().map(versions::list).unwrap_or_default();
        if rows.is_empty() {
            return self.flash("no versions yet \u{00b7} one is kept every 5 min");
        }
        let song = self
            .session_path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| "untitled".to_string(), |s| s.to_string_lossy().into_owned());
        self.nav.versions.show(song, rows, wall_clock::now());
    }

    /// The list's keys. It takes every key while it is up.
    pub(crate) fn handle_versions_keys(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.nav.versions.close(),
            KeyCode::Char('j') | KeyCode::Down => self.nav.versions.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.versions.move_cursor(-1),
            KeyCode::Enter => {
                if let Some(path) = self.nav.versions.selected().map(|v| v.path.clone()) {
                    self.ask_restore(path);
                }
            }
            _ => {}
        }
    }

    /// Ask before going back to the version at `path`: the list's Enter,
    /// and Space+O on a file inside a versions folder.
    ///
    /// The question says what a yes leads to, in the song's own name: the
    /// old save on the screen, and the next Ctrl+S putting it over the song
    /// — a habit of Ctrl+S after opening is how an old version became the
    /// song without anyone choosing it. Only `y` says yes; Enter is no
    /// answer, so a hand on autopilot changes nothing.
    pub(crate) fn ask_restore(&mut self, path: PathBuf) {
        let when = versions::when_named(&path, wall_clock::now());
        let song = match versions::home_of(&path) {
            Some(Home::Song(song)) => song.file_stem().map_or_else(|| "the song".to_string(), |s| s.to_string_lossy().into_owned()),
            _ => "the song".to_string(),
        };
        // The name gets what the smallest screen's 60 columns leave it.
        let words = |song: &str| format!("Go back to {when}? Ctrl+S puts it over {song}  y/n");
        let room = 60usize.saturating_sub(words("").chars().count()).max(4);
        let question = words(&phosphor_app::state::elide_right(&song, room));
        self.pending_version = Some(path);
        self.nav.confirm_modal.show(ConfirmKind::RestoreVersion, &question);
    }

    /// The yes to either question: go back to the version waiting.
    pub(crate) fn restore_pending_version(&mut self) {
        if let Some(path) = self.pending_version.take() {
            self.restore_version(&path);
        }
    }

    /// The version at `path` becomes the song — under the song's own name,
    /// with nothing to undo, and changed, so Ctrl+S is what makes it the
    /// song's file. The song as it was is kept first, when it has changes
    /// its file does not hold — and that write's prune leaves this version
    /// alone. The one road back for the list, Space+O and the question
    /// after a crash.
    pub(crate) fn restore_version(&mut self, path: &Path) {
        let Some(home) = versions::home_of(path) else { return self.do_load(&path.display().to_string()) };
        let parsed = match crate::session::load(path) {
            Ok(parsed) => parsed,
            Err(e) => return self.flash(format!("couldn't open that version \u{00b7} {e}")),
        };
        if self.nav.undo_stack.is_changed() {
            self.keep_version_sparing(Reason::BeforeRestore, Some(path.to_path_buf()));
        }
        self.open_session(path, parsed);
        let (song, untitled) = match home {
            Home::Song(song) => (Some(song), None),
            Home::Untitled(folder) => (None, Some(folder)),
        };
        self.versions.new_song(0, untitled);
        // The song's file does not hold what is on the screen now, and the
        // version it came from may be pruned away: the next turn of the
        // clock keeps it again.
        self.versions.unkept();
        self.set_session_path(song);
        self.nav.undo_stack.mark_changed();
        self.nav.versions.close();
        let when = versions::when_named(path, wall_clock::now());
        self.flash(format!("back to {when} \u{00b7} Ctrl+S makes it the song"));
    }
}
