//! App methods: Space+K keeps what was just played. The ring, the phrase
//! and the clip are `phosphor_app::capture`'s; this is the glue — the tap
//! in, the refusals, and the landing, which is a recorded take's own.

use phosphor_app::capture::{self, Empty, Heard, How, Song};
use phosphor_core::clip::ClipSnapshot;
use phosphor_midi::MidiMessage;

use super::*;

impl App {
    /// A performance off the tap, into the ring at the place on the song it
    /// was played.
    pub(crate) fn capture_played(&mut self, message: &MidiMessage) {
        self.nav.capture.follow_transport(self.engine.transport.is_playing());
        let now = phosphor_midi::clock::now_micros();
        let stamp = message.received_micros.unwrap_or(now);
        let tick = capture::played_tick(&self.heard(now), stamp);
        let [status, data1, data2] = message.raw;
        self.nav.capture.push(stamp, tick, status, data1, data2);
    }

    /// The transport and the mix as a message arriving now would meet them.
    fn heard(&self, now: u64) -> Heard<'_> {
        let transport = &self.engine.transport;
        Heard {
            position: transport.position_ticks(),
            now,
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
        if transport.is_recording() && transport.is_playing() {
            return self.flash("Recording now \u{00b7} R stops and keeps it");
        }
        let now = phosphor_midi::clock::now_micros();
        let phrase = match self.nav.capture.phrase(now) {
            Ok(phrase) => phrase,
            Err(Empty::NothingPlayed) => return self.flash(NOTHING),
            Err(Empty::AlreadyKept) => return self.flash("Already kept \u{00b7} play something new first"),
        };
        // The track the phrase was played to, wherever it is in the list
        // now — gone with a delete, there is nothing to keep it on.
        let Some(index) = phrase.track.and_then(|id| self.nav.tracks.iter().position(|t| t.mixer_id == Some(id)))
        else {
            return self.flash(NOTHING);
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
            playhead: heard.position,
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
        self.nav.capture.mark_kept();
        let words = kept_words(&self.nav.tempo, &take, &name, notes);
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
