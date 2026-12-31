//! One sound on a pad: the layer as the UI holds it, and the door it takes
//! to the engine.
//!
//! Its own file because a layer is its own concern — where its audio came
//! from, its settings, how it follows the song's tempo — and the sampler's
//! module is about the pads and the kit around it.

use std::path::PathBuf;
use std::sync::Arc;

use phosphor_plugin::sample::{PadLayer, SamplePcm};

use super::render;
use crate::stretch::{Follow, SyncMode};

/// Where a layer's audio came from.
///
/// The difference is what a session save has to do about it: a file layer
/// is a reference to something the player already owns, and a take is
/// audio that exists nowhere else until the save writes it out. It is also
/// what the list calls the row, so a player can tell a loaded kick from
/// one they played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayerSource {
    /// A file on disk the player named. The default, so that every
    /// session written before takes existed reads back unchanged.
    #[default]
    File,
    /// A performance recorded through one of our own instruments and
    /// rendered here. Its `path` is empty until a save gives it one.
    Take,
}

/// A sound stacked on a pad, plus everything the UI knows that the
/// engine does not need: where it came from, what to call it, and
/// whether the file behind it was actually there on load.
#[derive(Debug, Clone)]
pub struct LayerState {
    /// The path as the session stores it — what the player typed, not
    /// what it resolved to, so a project that moves keeps its meaning.
    /// Empty on a take that has never been saved.
    pub path: PathBuf,
    pub source: LayerSource,
    /// Display name: the file stem.
    pub name: String,
    /// The decoded audio, or `None` when the file was missing on load.
    /// A missing layer keeps its seat and its settings — dropping it
    /// would punish the player for moving a folder.
    pub pcm: Option<Arc<SamplePcm>>,
    pub gain: f32,
    pub pan: f32,
    pub tune_st: i8,
    pub tune_cents: i8,
    pub start_frame: u64,
    pub end_frame: u64,
    pub reverse: bool,
    pub mute: bool,
    pub vel_lo: u8,
    pub vel_hi: u8,
    /// How the sound follows the song's tempo. Off for anything that is
    /// not a loop, and for a take, which was played at the song's tempo.
    pub sync: SyncMode,
    /// The tempo the recording was made at — guessed on load, corrected by
    /// the player. `None` until something knows it.
    pub bpm: Option<f64>,
    /// What it plays in place of its recording to follow the tempo. See
    /// [`crate::stretch::follow`]: derived, rebuilt, never saved.
    pub follow: Option<Follow>,
}

impl LayerState {
    /// A fresh layer over the whole of `pcm`, at unity.
    pub fn from_wav(path: PathBuf, pcm: Arc<SamplePcm>) -> Self {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "sample".into());
        let end_frame = pcm.frames();
        Self {
            path,
            source: LayerSource::File,
            name,
            pcm: Some(pcm),
            gain: 1.0,
            pan: 0.0,
            tune_st: 0,
            tune_cents: 0,
            start_frame: 0,
            end_frame,
            reverse: false,
            mute: false,
            vel_lo: 0,
            vel_hi: 127,
            sync: SyncMode::Off,
            bpm: None,
            follow: None,
        }
    }

    /// A layer holding a take that was just rendered, trimmed where the
    /// render said and named for the pad it landed on.
    ///
    /// No path: a take exists in memory and nowhere else until a session
    /// save writes it into the sidecar beside the file. See
    /// [`super::sidecar`].
    pub fn from_take(name: String, take: &render::RenderedTake) -> Self {
        Self::from_recording(name, Arc::clone(&take.pcm), take.start_frame, take.end_frame)
    }

    /// A layer holding a recording held in memory — a render, or an audio
    /// track's take chopped onto a sampler — playing frames `start` to
    /// `end` of it. A take of its own, as [`LayerState::from_take`]: the
    /// next save writes the sampler its own copy in the sidecar, so
    /// deleting the audio clip later can never take the pads' sound with
    /// it.
    pub fn from_recording(name: String, pcm: Arc<SamplePcm>, start: u64, end: u64) -> Self {
        Self {
            path: PathBuf::new(),
            source: LayerSource::Take,
            name,
            pcm: Some(pcm),
            gain: 1.0,
            pan: 0.0,
            tune_st: 0,
            tune_cents: 0,
            start_frame: start,
            end_frame: end,
            reverse: false,
            mute: false,
            vel_lo: 0,
            vel_hi: 127,
            sync: SyncMode::Off,
            bpm: None,
            follow: None,
        }
    }

    /// Guess the tempo the recording was made at, from its name and its
    /// trimmed length, for a song at `song_bpm` with `quarters_per_bar`
    /// beats a bar — and start a loop synced by `beats`, a one-shot off.
    /// Answers the guess, for the player to be told what it was.
    pub fn guess_tempo(&mut self, song_bpm: f64, quarters_per_bar: f64) -> Option<crate::stretch::guess::Guess> {
        let guess = self.guessed(song_bpm, quarters_per_bar)?;
        // A one-shot keeps no tempo: nothing it plays depends on one, and
        // a sound with a tempo keeps it in the session.
        if guess.is_loop {
            self.bpm = Some(crate::stretch::clamp_source_bpm(guess.bpm));
            self.sync = SyncMode::Beats;
        }
        Some(guess)
    }

    fn guessed(&self, song_bpm: f64, quarters_per_bar: f64) -> Option<crate::stretch::guess::Guess> {
        let (pcm, region) = (self.pcm.as_ref()?, self.region()?);
        crate::stretch::guess::guess(&self.name, pcm, region, quarters_per_bar, song_bpm)
    }

    /// Give the sound a tempo to stretch from, if it has none, before its
    /// sync or tempo is turned: the guess's, or the song's when nothing
    /// about the sound says one — which changes nothing audible until the
    /// player sets it. Answers whether it had to fall back to the song's.
    pub fn ensure_tempo(&mut self, song_bpm: f64, quarters_per_bar: f64) -> bool {
        if self.bpm.is_some() {
            return false;
        }
        let guessed = self.guessed(song_bpm, quarters_per_bar);
        self.bpm = Some(crate::stretch::clamp_source_bpm(guessed.map_or(song_bpm, |g| g.bpm)));
        guessed.is_none()
    }

    /// The tempo the sound is stretched from, when it follows the song's:
    /// the speed its own seconds are counted at on the song's grid.
    pub fn synced_bpm(&self) -> Option<f64> {
        crate::stretch::synced(self.sync, self.bpm).map(|(_, bpm)| bpm)
    }

    /// The loudest sample in the region that plays, linear — what a
    /// normalize measures itself against. Zero for a layer with no audio
    /// behind it.
    pub fn region_peak(&self) -> f32 {
        let (Some((start, end)), Some(pcm)) = (self.region(), self.pcm.as_ref()) else {
            return 0.0;
        };
        let channels = usize::from(pcm.channels.max(1));
        let (from, to) = (start as usize * channels, (end as usize * channels).min(pcm.data.len()));
        render::peak_of(&pcm.data[from.min(to)..to])
    }

    /// How long the playable region lasts, in seconds — what the layer
    /// list prints beside its name. Zero while the file is missing: there
    /// is nothing to time.
    pub fn seconds(&self) -> f32 {
        let (Some((start, end)), Some(pcm)) = (self.region(), self.pcm.as_ref()) else {
            return 0.0;
        };
        (end - start) as f32 / pcm.sample_rate.max(1.0)
    }

    /// The engine's view of this layer, or `None` while the file behind
    /// it is missing.
    ///
    /// Clamped on the way out, through the table the engine clamps with. The
    /// app's one door to a [`PadLayer`] is also the one place it can promise
    /// a number the pad will not play, so it promises nothing the engine
    /// would quietly change its mind about.
    ///
    /// A synced layer hands over what it follows the tempo with — the
    /// render and the trim moved onto it, or the recording at a speed — and
    /// the recording itself while sync is off, even before the next pass
    /// has let go of the follow: turning sync off is heard at once.
    pub fn engine_layer(&self) -> Option<PadLayer> {
        let pcm = self.pcm.as_ref()?;
        let (pcm, start_frame, end_frame, speed) = match &self.follow {
            Some(f) if self.sync != SyncMode::Off && f.is_of(pcm) => {
                let moved = |frame: u64| f.moved(frame as i64).max(0) as u64;
                (&f.pcm, moved(self.start_frame), moved(self.end_frame), f.speed)
            }
            _ => (pcm, self.start_frame, self.end_frame, 1.0),
        };
        Some(phosphor_plugin::sample::clamp_layer(PadLayer {
            pcm: Arc::clone(pcm),
            gain: self.gain,
            pan: self.pan,
            tune_st: self.tune_st,
            tune_cents: self.tune_cents,
            start_frame,
            end_frame,
            reverse: self.reverse,
            mute: self.mute,
            vel_lo: self.vel_lo,
            vel_hi: self.vel_hi,
            speed,
        }))
    }
}

/// Two layers are the same layer when they point at the same buffer and
/// carry the same settings. What a layer follows the tempo with is not a
/// setting — it is rebuilt from the ones that are — so a render landing is
/// never an undo step.
///
/// Identity on the PCM, never contents: undo compares slices of this state
/// on every commit, and comparing two takes sample by sample would walk
/// megabytes to answer a question the pointer already answers. Two distinct
/// decodes of one file are "different" under this rule, which costs one
/// harmless undo step and never a missed one.
impl PartialEq for LayerState {
    fn eq(&self, other: &Self) -> bool {
        let same_pcm = match (&self.pcm, &other.pcm) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_pcm
            && self.path == other.path
            && self.source == other.source
            && self.name == other.name
            && self.gain == other.gain
            && self.pan == other.pan
            && self.tune_st == other.tune_st
            && self.tune_cents == other.tune_cents
            && self.start_frame == other.start_frame
            && self.end_frame == other.end_frame
            && self.reverse == other.reverse
            && self.mute == other.mute
            && self.vel_lo == other.vel_lo
            && self.vel_hi == other.vel_hi
            && self.sync == other.sync
            && self.bpm == other.bpm
    }
}
