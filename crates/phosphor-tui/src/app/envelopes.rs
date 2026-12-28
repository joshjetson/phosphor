//! App methods: the automation lanes' road to the engine — the once-a-frame
//! follow, with the knob recorder's look before it, and a captured set of
//! lanes put back. See `phosphor_app::envelope`.

use super::*;

impl App {
    /// Before each frame: overrides seen, and every track whose lanes
    /// changed told them (see `phosphor_app::envelope::follow`).
    pub(crate) fn follow_automation(&mut self) {
        // Knob moves being recorded first: what they write the follow
        // then sends, and the turns they took it never sees.
        self.nav.record_frame(std::time::Instant::now());
        if let Some(words) = self.nav.automation.record.take_words() {
            self.flash(words);
        }
        let lent = self.nav.sampler_source.as_deref().map(|mode| mode.track_idx);
        let playhead = self.engine.transport.position_ticks();
        let commands = self.nav.automation.follow.follow(&mut self.nav.tracks, lent, playhead);
        for command in commands {
            let _ = self.engine.shared.mixer_command_tx.send(command);
        }
    }

    /// A player's input — a key, the mouse, a learned knob, the Deck —
    /// arriving at `stamp` on the MIDI clock: knob moves it makes are
    /// written at the tick it was played, walked back from its arrival as a
    /// live note is (`capture::played_tick`). Pair with
    /// [`Self::close_input`].
    pub(crate) fn open_input(&mut self, stamp: u64) {
        if !self.nav.automation.record.armed {
            return;
        }
        let now = phosphor_midi::clock::now_micros();
        let playing = self.engine.transport.is_playing();
        let tick = playing.then(|| phosphor_app::capture::played_tick(&self.heard(now), stamp));
        self.nav.open_record_input(tick);
    }

    /// The input handled: the knob moves it made written.
    pub(crate) fn close_input(&mut self) {
        self.nav.close_record_input(std::time::Instant::now());
    }

    /// Space A, or Enter on the transport's `write` cell: knob moves
    /// written into the lanes while the song plays, or not.
    pub(crate) fn toggle_write_arm(&mut self) {
        let words = self.nav.toggle_write_arm();
        // Disarmed mid-run, what was written is the run's step now, and
        // its word says so.
        let words = self.nav.automation.record.take_words().unwrap_or(words);
        self.flash(words);
    }

    /// Space W: touch, or latch — kept as this computer's preference.
    pub(crate) fn flip_write_mode(&mut self) {
        let words = self.nav.flip_write_mode();
        // A test build's config.json is a scratch folder of its own run.
        self.nav.automation.record.mode.save();
        self.flash(words);
    }

    /// The engine track behind row `track_idx` holds lanes other than the
    /// follow last sent — a build, an instrument put in its slot — so they
    /// are sent again now, after whatever the build queued.
    pub(crate) fn resend_automation(&mut self, track_idx: usize) {
        if let Some(id) = self.nav.tracks.get(track_idx).and_then(|t| t.mixer_id) {
            self.nav.automation.follow.resend(id);
            self.follow_automation();
        }
    }

    /// Every track's lanes put back as a song-wide step kept them — a track
    /// it does not list had none — after a section moved or stamped.
    pub(crate) fn apply_song_lanes(&mut self, lanes: &[(usize, phosphor_app::envelope::Lanes)]) {
        for index in 0..self.nav.tracks.len() {
            if self.nav.tracks[index].mixer_id.is_none() {
                continue;
            }
            let kept = lanes.iter().find(|(i, _)| *i == index).map(|(_, l)| l.clone()).unwrap_or_default();
            if self.nav.tracks[index].automation != kept {
                self.nav.tracks[index].automation = kept;
                self.nav.tracks[index].automation.forget_seen();
            }
        }
        self.nav.automation.held = None;
        self.follow_automation();
    }

    /// A captured set of lanes put back on a track: an undo, a redo, a
    /// chain pasted. The follow tells the engine.
    pub(crate) fn apply_lanes_slice(&mut self, track_idx: usize, lanes: &phosphor_app::envelope::Lanes) {
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            track.automation = lanes.clone();
            // What the lanes saw is the moment they were kept: the setting
            // may have moved since, and that is no turn of the knob.
            track.automation.forget_seen();
        }
        // A held point's place may be another point's now.
        self.nav.automation.held = None;
        self.follow_automation();
    }
}
