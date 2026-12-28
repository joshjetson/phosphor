//! App methods: Space+K keeps what was just played. The ring, the phrase
//! and the clip are `phosphor_app::capture`'s; this is the glue — the tap
//! in, the refusals, and the landing, which is a recorded take's own.

use phosphor_app::capture::{self, Empty, Heard, How, Song};
use phosphor_core::clip::ClipSnapshot;
use phosphor_midi::MidiMessage;

use super::*;

impl App {
    /// A performance off the tap, into the ring at the place on the song it
    /// was played. While a take is recording it, it is the recorder's, and
    /// is marked kept as it arrives.
    pub(crate) fn capture_played(&mut self, message: &MidiMessage) {
        let now = phosphor_midi::clock::now_micros();
        self.follow_transport_for_capture(now);
        let stamp = message.received_micros.unwrap_or(now);
        let tick = capture::played_tick(&self.heard(now), stamp);
        let [status, data1, data2] = message.raw;
        self.nav.capture.push(stamp, tick, status, data1, data2);
        if self.recorder_takes_notes() {
            self.nav.capture.mark_recorded();
        }
    }

    /// The transport's run and where it has got to, for the capture.
    pub(crate) fn follow_transport_for_capture(&mut self, now: u64) {
        let transport = &self.engine.transport;
        self.nav.capture.follow_transport(transport.is_playing(), (transport.position_ticks(), now));
    }

    /// The transport and the mix as a message arriving now meets them.
    /// Rolling, the anchor is the block the recorder last drained MIDI at;
    /// stopped — or with no audio running — it is the playhead now. A knob
    /// move being recorded is placed by the same pair.
    pub(crate) fn heard(&self, now: u64) -> Heard<'_> {
        let transport = &self.engine.transport;
        let here = (transport.position_ticks(), now);
        Heard {
            at: if transport.is_playing() { transport.anchor.read().unwrap_or(here) } else { here },
            map: &self.nav.tempo,
            delay_frames: self.nav.audio_setup.plugin_delay,
            sample_rate: self.nav.sample_rate,
            looped: transport.is_looping().then(|| (transport.loop_start(), transport.loop_end())),
        }
    }

    /// Space+K: the newest phrase, kept as a clip on the track it was
    /// played to, one undo step.
    pub(crate) fn capture_midi(&mut self) {
        let transport = &self.engine.transport;
        // Recording, or a take still on its way in from the audio thread:
        // the recorder has these notes.
        if (transport.is_recording() && transport.is_playing()) || self.nav.recording_grace > 0 {
            return self.flash("Recording now \u{00b7} R stops and keeps it");
        }
        let now = phosphor_midi::clock::now_micros();
        let stack = &self.nav.undo_stack;
        let phrase = match self.nav.capture.phrase(now, |id| stack.holds(id)) {
            Ok(phrase) => phrase,
            Err(Empty::NothingPlayed) => return self.flash(NOTHING),
            Err(Empty::AlreadyKept) => return self.flash("Already kept \u{00b7} play something new first"),
        };
        // The track the phrase was played to, wherever it is in the list
        // now.
        let Some(index) = phrase.track.and_then(|id| self.nav.tracks.iter().position(|t| t.mixer_id == Some(id)))
        else {
            return self.flash("The track it was played on is gone");
        };
        // R's own refusal for a group or a bus; notes only on an
        // instrument; a frozen one asks to be unfrozen, as an edit does.
        if self.refuse_clipless(index) {
            return;
        }
        if self.nav.tracks[index].kind != TrackKind::Instrument {
            return self.flash("Space K keeps notes \u{00b7} use an instrument track");
        }
        if self.ask_unfreeze_to_edit(index) {
            return;
        }

        let heard = self.heard(now);
        let track = &self.nav.tracks[index];
        let song = Song {
            map: &self.nav.tempo,
            clips: &track.clips,
            playhead: self.engine.transport.position_ticks(),
            looped: heard.looped,
            now,
            now_tick: capture::played_tick(&heard, now),
        };
        let Some(take) = capture::take(&phrase, &song) else {
            return self.flash(NOTHING);
        };
        let Some(mixer_id) = track.mixer_id else { return };
        let (name, on_audio) = (track.name.clone(), track.clips.len());
        let snap = ClipSnapshot::from_clip(mixer_id, 0, &take.clip);
        let notes = snap.notes.len();
        self.nav.land_take(snap);
        // The audio thread never had this take — it was not recorded there
        // — so its copy of the track is rebuilt from the clips it had.
        self.resync_track_clips_to_audio(index, on_audio);
        self.sync_take_copies(mixer_id);
        let stack = &self.nav.undo_stack;
        self.nav.capture.mark_kept(stack.newest_id(), |id| stack.holds(id));
        // A kept phrase that took a clip out of its group says that first.
        let words = self.nav.take_left_link.take().unwrap_or_else(|| kept_words(&self.nav.tempo, &take, &name, notes));
        self.flash(words);
    }
}

const NOTHING: &str = "Nothing played yet \u{00b7} play, then Space K";

/// What the message says was kept, in at most 60 columns: track names are
/// eight characters at most.
fn kept_words(map: &phosphor_core::tempo_map::TempoMap, take: &capture::Take, name: &str, notes: usize) -> String {
    let clip = &take.clip;
    let first = map.bar_at(clip.start_tick) + 1;
    let last = map.bar_at(clip.end_tick() - 1) + 1;
    let bars = last - first + 1;
    match take.how {
        How::Played => {
            let s = if notes == 1 { "" } else { "s" };
            let span = if bars == 1 { format!("bar {first}") } else { format!("bars {first}\u{2013}{last}") };
            format!("Kept {span} on {name} \u{00b7} {notes} note{s} \u{00b7} u undoes")
        }
        How::Lap => format!("Kept the last lap into the loop on {name} \u{00b7} u undoes"),
        How::Placed => {
            let s = if bars == 1 { "" } else { "s" };
            format!("Kept {bars} bar{s} at bar {first} on {name} \u{00b7} u undoes")
        }
        How::Trimmed => format!("Kept the last {} bars on {name} \u{00b7} u undoes", capture::MAX_BARS),
    }
}
