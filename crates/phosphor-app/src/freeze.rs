//! Freezing a track: its sound rendered once, so its instrument and its
//! inserts can rest.
//!
//! `F` renders the track with the one offline renderer ([`crate::render`])
//! — on its own, at unity, centred, from bar 1 to where the song ends and
//! on until it has rung out — and the track then plays that audio instead
//! (`phosphor_core::mixer::frozen`). Pre-fader, as Ableton and Logic
//! freeze: the fader, pan, mute, solo and sends go on working live.
//!
//! The audio is written beside the session, in `<session>.samples/freeze/`,
//! whole or not at all, the way the sampler's takes are; a session names
//! it relative to its own folder. A freeze file that is not found when the
//! song opens leaves the track playing live and says so. Audio rendered
//! through tempos and signatures the song no longer has is out of date: the
//! track plays live until it is frozen again. So is the audio of a track
//! that hears the chord track, once the chords change.
//!
//! The track a frozen track's sidechain names goes into the render with
//! it, muted, so the key it heard is in the frozen audio — and once that
//! track sounds otherwise, the audio is out of date too ([`keys`]).

pub mod keys;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use phosphor_core::chord_map::ChordMap;
use phosphor_core::clip::{ClipAudio, MidiClip};
use phosphor_core::tempo_map::TempoMap;
use phosphor_plugin::sample::SamplePcm;

use crate::audio_file::Depth;
use crate::audio_track::files;
use crate::render::{self, Progress, Song, Span};
use crate::sampler::sidecar::{self, sidecar_dir};
use crate::state::TrackState;

/// What an edit that would change frozen music is told, naming the track:
/// short enough to be whole beside the mode tag on the smallest screen,
/// with the way out at the end of it.
#[must_use]
pub fn frozen_words(name: &str) -> String {
    format!("'{name}' is frozen \u{00b7} F on it unfreezes it")
}

/// What a job that writes audio beside the song is told while the song has
/// never been saved — `what` is `frozen` or `bounced`: the audio needs the
/// song's own folder.
#[must_use]
pub fn save_first(what: &str) -> String {
    format!("save the song first (ctrl+s) \u{00b7} {what} audio lives beside it")
}

/// A track's frozen audio, as the track keeps it.
#[derive(Debug, Clone)]
pub struct Frozen {
    /// The file, relative to the session's folder:
    /// `song.samples/freeze/synth.wav`.
    pub path: PathBuf,
    /// The audio; `None` when the file was not found, and the track plays
    /// live.
    pub pcm: Option<Arc<SamplePcm>>,
    /// The map it was rendered through.
    pub map: Arc<TempoMap>,
    /// The chords it was rendered through, when the track hears the chord
    /// track (it follows it, or a chord effect takes its key from it):
    /// other chords would have made other notes. `None` for a track that
    /// does not hear them — chords or none, its audio is the same.
    pub chords: Option<Followed>,
    /// Seconds from the top to the audio's last audible frame. Past it the
    /// audio is silence, which no tempo change can move: only the map up
    /// to here decides whether the audio is still in time.
    pub sounds_until: f64,
    /// The print of what its sidechain keys sounded like when it was
    /// rendered ([`keys::print`]); `None` for a track keyed off nothing,
    /// and for a freeze saved before keys were printed.
    pub keys: Option<u64>,
    /// Whether the keys sound otherwise now, as [`keys::refresh`] last
    /// found: the audio is out of date and the track plays live.
    pub keys_changed: bool,
}

/// Below this a frame is silence (−100 dB): the far end of a ring that no
/// one hears, wherever it lands.
const SILENT: f32 = 1e-5;

/// The chords a frozen track was rendered through: by name, for the
/// session to keep, and in the engine's form, to compare with the song's.
#[derive(Debug, Clone, PartialEq)]
pub struct Followed {
    pub names: crate::chords::ChordTrack,
    pub map: Arc<ChordMap>,
    /// Whether the song's key reached the notes: only scale follow hears
    /// it, so for any other track a new key leaves the audio in date.
    pub hears_key: bool,
}

impl Followed {
    /// The chords in `names`, the key counted until
    /// [`Self::hearing_key`] says otherwise.
    #[must_use]
    pub fn of(names: crate::chords::ChordTrack) -> Self {
        let map = Arc::new(names.to_engine());
        Self { names, map, hears_key: true }
    }

    /// The same, with whether the track hears the key.
    #[must_use]
    pub fn hearing_key(self, hears_key: bool) -> Self {
        Self { hears_key, ..self }
    }
}

impl PartialEq for Frozen {
    /// The same file, the same audio by identity — never compared sample
    /// by sample.
    fn eq(&self, other: &Self) -> bool {
        let same_audio = match (&self.pcm, &other.pcm) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        self.path == other.path && same_audio
    }
}

/// Why a frozen track is playing live instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Live {
    /// Its file was not found when the song opened.
    Missing,
    /// The song's tempos or signatures have changed since.
    OutOfDate,
    /// The track hears the chord track, and the chords have changed since.
    ChordsChanged,
    /// A track its sidechain keys off sounds otherwise since.
    KeyChanged,
}

impl Live {
    /// The words for the track's row and the status line.
    #[must_use]
    pub fn sentence(self) -> &'static str {
        match self {
            Self::Missing => "frozen audio not found \u{00b7} playing live \u{00b7} F refreezes",
            Self::OutOfDate => "tempo changed since freezing \u{00b7} F refreezes",
            Self::ChordsChanged => "chords changed since freezing \u{00b7} F refreezes",
            Self::KeyChanged => "its key changed since freezing \u{00b7} F refreezes",
        }
    }
}

impl Frozen {
    /// A track's frozen audio, found where it sounds last — once, here,
    /// rather than whenever its timing is asked.
    #[must_use]
    pub fn new(path: PathBuf, pcm: Option<Arc<SamplePcm>>, map: Arc<TempoMap>, chords: Option<Followed>) -> Self {
        let sounds_until = pcm.as_deref().map_or(0.0, |pcm| {
            let channels = usize::from(pcm.channels.max(1));
            let last = pcm.data.iter().rposition(|s| s.abs() > SILENT).map_or(0, |i| i / channels + 1);
            last as f64 / f64::from(pcm.sample_rate.max(1.0))
        });
        Self { path, pcm, map, chords, sounds_until, keys: None, keys_changed: false }
    }

    /// The same, rendered with its keys sounding as `keys` prints them.
    #[must_use]
    pub fn keyed(self, keys: Option<u64>) -> Self {
        Self { keys, ..self }
    }

    /// The audio the engine plays for this track in a song of `map` and
    /// `chords`, or why it plays live. Only the tempos and signatures
    /// matter of the map — moving or naming a section does not move the
    /// music the audio holds — and the chords only to a track that hears
    /// them.
    pub fn audio_for(&self, map: &TempoMap, chords: &ChordMap) -> Result<&Arc<SamplePcm>, Live> {
        let pcm = self.pcm.as_ref().ok_or(Live::Missing)?;
        if !self.timed_by(map) {
            return Err(Live::OutOfDate);
        }
        if !self.chorded_by(chords) {
            return Err(Live::ChordsChanged);
        }
        if self.keys_changed {
            return Err(Live::KeyChanged);
        }
        Ok(pcm)
    }

    /// Whether the audio was rendered through `chords` — always, for a
    /// track that does not hear the chord track; the key counted only for
    /// a track that hears it.
    #[must_use]
    pub fn chorded_by(&self, chords: &ChordMap) -> bool {
        self.chords.as_ref().is_none_or(|followed| {
            if followed.hears_key {
                *followed.map == *chords
            } else {
                followed.map.same_chords(chords)
            }
        })
    }

    /// Whether the audio was rendered through `map`'s tempos and
    /// signatures — over the stretch it sounds in, from bar 1 to its last
    /// audible frame: a tempo change after the track has rung out moves
    /// nothing in it. Sections do not count either: moving or naming one
    /// does not move the music the audio holds.
    #[must_use]
    pub fn timed_by(&self, map: &TempoMap) -> bool {
        self.map.same_timing_through(map, self.map.tick_at_seconds(self.sounds_until))
    }

    /// What the engine plays for this track in a song of `map`: the audio
    /// as one region from the top of the song, played by the audio tracks'
    /// own player — or why the track plays live. The region runs as long
    /// as the audio, through the map it was rendered with.
    pub fn region_for(&self, map: &TempoMap, chords: &ChordMap) -> Result<MidiClip, Live> {
        let pcm = self.audio_for(map, chords)?;
        let seconds = pcm.frames() as f64 / f64::from(pcm.sample_rate.max(1.0));
        let length = self.map.tick_at_seconds(seconds) + 1;
        let mut region = MidiClip::new(0, length.max(1), Vec::new());
        region.audio = Some(ClipAudio::plain(Arc::clone(pcm), 0, 1.0));
        // A render, not a recording: its ends are the song's, not cuts.
        region.edge_fades = false;
        Ok(region)
    }
}

// ── Rendering ──

/// The song a freeze renders: the track alone at unity, centred, unmuted
/// and in no group, with no sends and its channel EQ flat — the mixer's
/// part goes on working live on the frozen sound — and every track its
/// slots' sidechains name, muted, so each key is the one it hears in the
/// song.
///
/// A key track that is itself frozen — its audio good for `map` and
/// `chords` — is left out: in the song the engine keys off a frozen track
/// not at all but off the keyed track's own sound, and the stem has to do
/// the same, or the frozen audio would duck to a kick the song never
/// keyed it to.
#[must_use]
pub fn stem(tracks: &[TrackState], index: usize, (map, chords): (&TempoMap, &ChordMap)) -> Vec<TrackState> {
    let Some(track) = tracks.get(index) else { return Vec::new() };
    let mut alone = track.clone();
    alone.volume = 1.0;
    alone.pan = TrackState::CENTRE_PAN;
    alone.sends = [0.0; phosphor_core::fx::MAX_RETURNS];
    alone.eq = phosphor_dsp::fx::channel_eq::EqSettings::FLAT;
    alone.muted = false;
    alone.soloed = false;
    alone.group = None;
    alone.frozen = None;
    // The instrument's and the effects' lanes are frozen into the audio;
    // the strip's — fader, pan, sends, mute — go on playing live.
    alone.automation.retain(|lane| !lane.param.is_strip());
    let mut stem = vec![alone];
    let plays_live = |t: &TrackState| t.frozen.as_ref().is_none_or(|f| f.audio_for(map, chords).is_err());
    // Every track a slot keys off — the voice a vocoder hears, the kick a
    // ducker follows — plays along, muted: each slot hears its own key.
    let keys = crate::sidechain::sources_of(track);
    for key in keys.iter().filter_map(|&id| tracks.iter().find(|t| t.mixer_id == Some(id))).filter(|t| plays_live(t)) {
        let mut key = key.clone();
        key.muted = true;
        // Muted it stays: no mute lane of its own unmutes it.
        key.automation.retain(|lane| !lane.param.is_strip());
        key.soloed = false;
        key.group = None;
        key.frozen = None;
        stem.push(key);
    }
    stem
}

/// A freeze to run: the stem, the stretch, where it goes.
pub struct Job {
    song: Song,
    span: Span,
    rate: u32,
    /// The file to write, and the path the session will name it by.
    target: PathBuf,
    stored: PathBuf,
    /// The chords the render plays through, when the track hears them.
    followed: Option<Followed>,
    /// What its keys sound like as it renders.
    keys: Option<u64>,
}

impl Job {
    /// Freeze the track at `index` of `tracks` into the sidecar of the
    /// session at `session`, at `rate`. The song plays from bar 1 to its
    /// end — the furthest of the end mark, the music and its own pattern
    /// chain — and rings out.
    pub fn new(
        tracks: &[TrackState],
        index: usize,
        (map, names, chords): (&Arc<TempoMap>, &crate::chords::ChordTrack, &Arc<ChordMap>),
        rate: u32,
        session: &Path,
    ) -> Result<Self, String> {
        let track = tracks.get(index).ok_or("no track here")?;
        // As far as anything could ask it to play: the end mark, the end of
        // the song's music — music after the mark included, since a loop or
        // a jump can still reach it — and the end of this track's own pattern
        // chain when its sequencer runs.
        let own_chain = track.sequencer.as_deref().filter(|s| s.is_playing()).map(crate::sequencer::SequencerState::pass_ticks);
        let end = [map.end(), crate::timeline::song_end(tracks), own_chain]
            .into_iter()
            .flatten()
            .max()
            .ok_or("nothing to freeze yet \u{00b7} the song has no music")?;
        let dir = freeze_dir(session);
        let file = free_file(&dir, &track.name);
        let stored = freeze_dir(Path::new(session.file_name().unwrap_or_default())).join(&file);
        Ok(Self {
            song: Song { tracks: stem(tracks, index, (map, chords)), tempo: Arc::clone(map), chords: Arc::clone(chords) },
            span: Span { start: 0, end, tail: true },
            rate,
            target: dir.join(file),
            stored,
            followed: track
                .hears_chords()
                .then(|| Followed { names: names.clone(), map: Arc::clone(chords), hears_key: track.hears_key() }),
            keys: keys::print(tracks, index, (map.as_ref(), chords.as_ref())),
        })
    }

    /// The progress line's watch over this job.
    #[must_use]
    pub fn running(&self, progress: Arc<Progress>) -> crate::export::Running {
        crate::export::Running::new(&self.song.tempo, self.span, self.rate, progress)
    }

    /// Render, write the file whole, and hand back what the track will
    /// play. Nothing is left behind unless everything is.
    pub fn run(self, progress: &Progress) -> Result<Frozen, String> {
        let pcm = render_alone(&self.song, self.span, self.rate, progress, "freeze cancelled \u{00b7} nothing written")?;
        if let Some(dir) = self.target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        sidecar::write_wav(&self.target, &pcm, Depth::Float32)?;
        files::note(&self.target, &pcm);
        Ok(Frozen::new(self.stored, Some(pcm), Arc::clone(&self.song.tempo), self.followed).keyed(self.keys))
    }
}

/// A track on its own — a [`stem`] — rendered into memory as its strip
/// makes it, with no limiter after it: what a freeze and a bounce print.
/// A cancel answers `cancelled`, in words.
pub fn render_alone(song: &Song, span: Span, rate: u32, progress: &Progress, cancelled: &str) -> Result<Arc<SamplePcm>, String> {
    let mut data = Vec::new();
    render::render_unlimited(song, span, rate, 1, progress, |block| {
        data.extend_from_slice(block);
        Ok(())
    })
    .map_err(|stopped| match stopped {
        render::Stopped::Cancelled => cancelled.to_string(),
        render::Stopped::Sink(e) => e.to_string(),
    })?;
    Ok(Arc::new(SamplePcm { data, channels: 2, sample_rate: rate as f32 }))
}

// ── Beside the session ──

/// Where a session's frozen audio lives: `<session>.samples/freeze/`.
#[must_use]
pub fn freeze_dir(session: &Path) -> PathBuf {
    sidecar_dir(session).join("freeze")
}

/// A free file for a track's audio in `dir`, after the track's name — kept
/// to letters and digits, so any name makes a file name.
fn free_file(dir: &Path, name: &str) -> PathBuf {
    let stem: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    sidecar::free_file(dir, if stem.is_empty() { "track" } else { &stem })
}

/// A save: every frozen track's audio written into this session's own
/// sidecar where it is not there already — a Save As to a new name, or a
/// file that holds other audio by now — and then the files no track names
/// any more swept out. Each track's path is pointed at the file it now
/// has. The files registry ([`files`]) knows which audio each file holds,
/// so a freeze held only by the undo history or a clipboard keeps its file
/// through the sweep, the same guarantee recordings have.
pub fn write_and_sweep<'a>(session: &Path, tracks: impl IntoIterator<Item = &'a mut TrackState>) -> Result<usize, String> {
    let dir = freeze_dir(session);
    let home = freeze_dir(Path::new(session.file_name().unwrap_or_default()));
    let base = crate::session_load::session_dir(session);
    let mut kept: Vec<OsString> = Vec::new();
    for track in tracks {
        let Some(frozen) = track.frozen.as_mut() else { continue };
        let at = base.join(&frozen.path);
        let here = frozen.path.parent() == Some(home.as_path())
            && at.is_file()
            && frozen.pcm.as_ref().is_none_or(|pcm| files::may_hold(&at, pcm));
        if !here {
            let Some(pcm) = frozen.pcm.as_ref() else { continue };
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let file = free_file(&dir, &track.name);
            sidecar::write_wav(&dir.join(&file), pcm, Depth::Float32)?;
            files::note(&dir.join(&file), pcm);
            frozen.path = home.join(file);
        }
        if let Some(name) = frozen.path.file_name() {
            kept.push(name.to_os_string());
        }
    }
    // The frozen audio a saved version of the song names stays too: a
    // version shares the song's files rather than copying them.
    let versions = crate::versions::audio::named_by(session);
    kept.extend(versions.iter().filter(|p| p.parent() == Some(home.as_path())).filter_map(|p| p.file_name()).map(OsString::from));
    Ok(sidecar::sweep(&dir, &kept, |name| name.ends_with(".wav"), true))
}

/// The audio a session names for a track, found beside the session: `None`
/// when it is not there, and the track plays live. `followed` are the
/// chords it was rendered through, when the track hears them.
#[must_use]
pub fn load(
    session_dir: &Path,
    stored: &Path,
    (map, followed): (&Arc<TempoMap>, Option<Followed>),
    wavs: &mut crate::sampler::wav::WavCache,
) -> Frozen {
    let at = session_dir.join(stored);
    // A song's length of audio, not a pad's: the audio tracks' own limit.
    let pcm = wavs.load_up_to(&at, crate::audio_track::MAX_FRAMES).ok();
    if let Some(pcm) = &pcm {
        files::note(&at, pcm);
    }
    Frozen::new(stored.to_path_buf(), pcm, Arc::clone(map), followed)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_keys;
