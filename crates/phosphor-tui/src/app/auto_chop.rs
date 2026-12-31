//! App methods: the effects browser's processes — auto chop, run on what
//! the cursor is at — and the render a clip of notes is chopped from.
//!
//! Auto chop is the chop screen opened on the clip at hand (see
//! `phosphor_app::sampler::chop::source`): an audio clip's sound onto a new
//! sampler track, as `C` on the clip does; a clip of notes played through
//! its instrument first, on a thread of its own with its progress said and
//! Esc to stop it, then cut where its own notes began; on a sampler, a
//! recording picked to chop across its keys, as `C` on the pad map does;
//! on a Drum Rack with no clip, a recording picked to chop onto a new
//! sampler's pads. One screen, whichever door: the settings it shows are
//! the preview, and nothing changes until it lands.

use std::sync::atomic::Ordering;

use phosphor_app::bounce::{Purpose, Render};
use phosphor_app::export::Running;
use phosphor_app::render::Progress;
use phosphor_app::sampler::chop::played;
use phosphor_app::sampler::chop::source::{self, ChopSource};
use phosphor_app::sampler::LayerState;
use phosphor_app::state::fx_browser::{Entry, Process};
use phosphor_app::state::PickerPurpose;
use phosphor_plugin::sample::SamplePcm;

use super::freeze::Sound;
use super::*;

/// What a cancelled render says.
const CANCELLED: &str = "chop cancelled \u{b7} nothing changed";

/// A clip of notes being played through its instrument for a chop.
pub(crate) struct NoteRender {
    thread: std::thread::JoinHandle<Result<(Arc<SamplePcm>, i64), String>>,
    progress: Arc<Progress>,
    running: Running,
    /// The track, by identity, and the clip, by where it starts: rows and
    /// clips can move while it renders.
    track_id: usize,
    clip_start: i64,
    name: String,
    instrument: String,
    /// What the render is of, to tell an edit made while it ran.
    sound: Sound,
}

impl App {
    /// A process chosen in the effects browser.
    pub(crate) fn run_process(&mut self, process: Process) {
        match process {
            Process::AutoChop => self.auto_chop(),
        }
    }

    /// Auto chop on the clip at hand — or, refused, why not.
    pub(crate) fn auto_chop(&mut self) {
        let found = source::source(&self.nav);
        if found.is_ok() {
            self.nav.fx_menu.added(Entry::Process(Process::AutoChop));
        }
        match found {
            Ok(ChopSource::Audio { track, clip } | ChopSource::Notes { track, clip }) => {
                self.nav.track_cursor = track;
                self.chop_clip(clip);
            }
            Ok(ChopSource::File { track }) => {
                // The pads first: the screen opens over them.
                self.nav.track_cursor = track;
                self.nav.show_current_track_controls();
                self.open_chop_picker();
            }
            Ok(ChopSource::NewSampler { track }) => {
                // The chop picker's answer goes to a new sampler when the
                // track it was asked from is not one.
                self.nav.track_cursor = track;
                self.open_sample_picker_for(PickerPurpose::ChopSample);
                self.flash("choose a recording to chop onto a new sampler's pads \u{b7} / types a path");
            }
            Err(why) => self.flash(why),
        }
    }

    /// `C` on a clip of notes, or auto chop on one: play it through its
    /// instrument on a thread of its own, then chop what came out.
    pub(crate) fn chop_note_clip(&mut self, idx: usize) {
        let index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(index) else { return };
        let why = if self.note_render.is_some() {
            Some("a clip is already being played for a chop \u{b7} esc stops it".to_string())
        } else if self.engine.transport.is_recording() {
            Some("stop recording first (spc+r) \u{b7} then chop".to_string())
        } else if track.plays_hardware() {
            Some(super::freeze::EXTERNAL_OFFLINE.to_string())
        } else {
            None
        };
        if let Some(why) = why {
            return self.flash(why);
        }
        // The render builds its own plugins from the state each slot holds,
        // so that state is read from the live ones first.
        self.nav.refresh_plugins();
        let render = Render::new(&self.nav.tracks, index, Some(&[idx]), (&self.nav.tempo, &self.nav.chord_map), self.nav.sample_rate, Purpose::Chop);
        let render = match render {
            Ok(render) => render,
            Err(why) => return self.flash(why),
        };
        let track = &self.nav.tracks[index];
        let (Some(track_id), Some(clip)) = (track.mixer_id, track.clips.get(idx)) else { return };
        let instrument = track.instrument_type.map_or_else(|| "its instrument".to_string(), |i| i.label().into_owned());
        let (name, clip_start, sound) = (track.name.clone(), clip.start_tick, Sound::of(track));
        let progress = Arc::new(Progress::default());
        let running = render.running(Arc::clone(&progress));
        let watched = Arc::clone(&progress);
        match std::thread::Builder::new().name("phosphor-chop-render".into()).spawn(move || render.audio(&watched, CANCELLED)) {
            Ok(thread) => {
                self.note_render = Some(NoteRender { thread, progress, running, track_id, clip_start, name, instrument, sound });
                self.say_note_render();
            }
            Err(e) => self.flash(format!("the chop could not start: {e}")),
        }
    }

    /// "playing keys through Juno-60 · bar 2 of 4 · esc cancels".
    fn say_note_render(&mut self) {
        let Some(job) = &self.note_render else { return };
        let name = phosphor_app::state::elide_right(&job.name, 10);
        let words = format!("playing {name} through {} \u{b7} {} \u{b7} esc cancels", job.instrument, job.running.line());
        self.flash(words);
    }

    /// Esc while a clip is being played for a chop: stop it. Nothing was
    /// made yet, so nothing is lost and nothing is asked.
    pub(crate) fn esc_stops_note_render(&mut self) -> bool {
        let Some(job) = &mut self.note_render else { return false };
        job.progress.cancel.store(true, Ordering::Relaxed);
        job.running.cancelling = true;
        self.say_note_render();
        true
    }

    /// Once a frame: the progress line, or the render handed to the chop.
    pub(crate) fn poll_note_render(&mut self) {
        match &self.note_render {
            Some(job) if job.thread.is_finished() => self.finish_note_render(),
            Some(_) => self.say_note_render(),
            None => {}
        }
    }

    /// Quitting, or opening another song: stop a render still running.
    pub(crate) fn abandon_note_render(&mut self) {
        let Some(job) = self.note_render.take() else { return };
        job.progress.cancel.store(true, Ordering::Relaxed);
        let _ = job.thread.join();
    }

    /// The clip played: the chop screen on what came out, on a new sampler
    /// under its track, cut where its notes began.
    fn finish_note_render(&mut self) {
        let Some(job) = self.note_render.take() else { return };
        let (pcm, lead) = match job.thread.join().unwrap_or_else(|_| Err("the render stopped".to_string())) {
            Ok(done) => done,
            Err(why) => return self.flash(why),
        };
        let shown = phosphor_app::state::elide_right(&job.name, 12);
        let Some(index) = self.nav.tracks.iter().position(|t| t.mixer_id == Some(job.track_id)) else {
            return self.flash(format!("'{shown}' is gone \u{b7} nothing chopped"));
        };
        let track = &self.nav.tracks[index];
        let clip = track.clips.iter().position(|c| c.start_tick == job.clip_start);
        let (Some(clip_idx), true) = (clip, Sound::of(track) == job.sound) else {
            return self.flash(format!("'{shown}' changed while it played \u{b7} C again"));
        };
        let clip = &track.clips[clip_idx];
        // Each note where the render has it — swung by the groove, as it
        // is heard: its tick in the song, less the bars before the clip the
        // render left out. A track whose MIDI effects or chord following
        // change what plays is listened to instead.
        let (map, rate) = (&self.nav.tempo, pcm.sample_rate);
        let frame_of = |tick: i64| (phosphor_app::state::frames_between(map, 0, clip.start_tick + tick, rate) - lead).max(0) as u64;
        let chords = played::plays_as_heard(track).then(|| played::chords(clip.tiled_heard_notes(map), rate, frame_of));
        let frames = pcm.frames();
        let source = LayerState::from_recording(String::new(), pcm, 0, frames);
        self.nav.track_cursor = index;
        self.open_bridged_chop(index, clip_idx, source, chords);
    }
}
