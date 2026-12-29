//! Printing a comp: the stretches of every take it plays, and the
//! crossfades between them, rendered into one new take on top of the
//! stack — the old takes kept under it, so nothing chosen against is lost.
//!
//! The render is the engine's own clip reader
//! ([`phosphor_core::mixer::ClipRender`]), so the print is what the comp
//! played, frame for frame. It reaches a bar past each end of the comp,
//! into the sound the takes hide there, so the printed take has handles
//! like any recording; the comp's own fade-in and fade-out stay on the
//! clip rather than in the print, where they can still be moved.
//!
//! A [`Job`] is made on the screen's thread and run on one of its own, a
//! second of sound at a time: each second written to the file as it is
//! made, under a `.part` name until the whole is there, and kept once in
//! memory for the take to play — never a second copy. Cancelled or failed,
//! nothing is left on the disk.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use phosphor_core::clip::MidiClip;
use phosphor_core::mixer::ClipRender;
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::PUNCH_HANDLE_TICKS;
use phosphor_plugin::sample::SamplePcm;

use crate::audio_file::{Depth, WavFile};
use crate::render::{Progress, Span};
use crate::state::comp::{self, Comp};
use crate::state::{frames_between, AudioTake, Clip};

/// The comp rendered, and the song tick its first frame is heard at.
#[derive(Debug, Clone)]
pub struct Printed {
    pub pcm: Arc<SamplePcm>,
    pub from: i64,
    /// The clip gain the print was made under, and keeps: the pieces'
    /// own when they all share one, unity when they differed and the
    /// print holds each piece's level.
    pub gain: f32,
    /// Where it was written: empty for a print kept only in memory.
    pub path: PathBuf,
}

/// Why a comp cannot be printed, in words for the bar.
pub const MISSING: &str = "a take here is missing \u{b7} find its file first";

/// What the print is stopped with, said.
pub const CANCELLED: &str = "print cancelled \u{b7} nothing changed";

/// A print waiting to run: the comp's pieces as the engine plays them,
/// and where the sound goes.
pub struct Job {
    clips: Vec<MidiClip>,
    tempo: Arc<TempoMap>,
    rate: u32,
    channels: u16,
    from: i64,
    to: i64,
    gain: f32,
    folder: PathBuf,
}

impl Job {
    /// The print of `comp` of `clips`, a handle past each end, into
    /// `folder`. `Err` says why not.
    pub fn new(clips: &[Clip], comp: Comp, tempo: &Arc<TempoMap>, folder: &Path) -> Result<Self, &'static str> {
        let map = &**tempo;
        let pieces = &clips[comp.head..=comp.tail];
        if pieces.iter().any(|c| c.audio.as_ref().is_none_or(crate::state::AudioClip::is_missing)) {
            return Err(MISSING);
        }
        let first = pieces[0].audio.as_ref().ok_or(MISSING)?;
        let rate = first.rate() as u32;
        let channels = if first.buffers().any(|p| p.channels > 1) { 2 } else { 1 };
        // One level for all, kept on the clip; levels that differ, printed in.
        let shared = pieces.iter().all(|c| c.audio.as_ref().is_some_and(|a| a.gain == first.gain));
        let gain = if shared { first.gain } else { 1.0 };
        let (start, end) = (comp.start(clips), comp.end(clips));
        let (from, to) = ((start - PUNCH_HANDLE_TICKS).max(0), end + PUNCH_HANDLE_TICKS);
        let last = pieces.len() - 1;
        let engine = pieces
            .iter()
            .enumerate()
            .map(|(i, piece)| {
                let mut piece = piece.clone();
                if let Some(a) = piece.audio.as_mut() {
                    if shared {
                        a.gain = 1.0;
                    }
                    // The outer ends reach into the handles, unfaded: the
                    // clip keeps its fades.
                    if i == 0 {
                        a.shift_start(piece.start_tick, from, map);
                        a.fades.fade_in = phosphor_core::fade::Fade::default();
                        a.fades.cross = false;
                        piece.length_ticks += piece.start_tick - from;
                        piece.start_tick = from;
                    }
                    if i == last {
                        a.fades.fade_out = phosphor_core::fade::Fade::default();
                        piece.length_ticks = to - piece.start_tick;
                    }
                }
                let mut clip = MidiClip::new(piece.start_tick, piece.length_ticks, Vec::new());
                clip.audio = piece.audio.as_ref().and_then(crate::state::AudioClip::engine);
                clip
            })
            .collect();
        Ok(Self { clips: engine, tempo: Arc::clone(tempo), rate, channels, from, to, gain, folder: folder.to_path_buf() })
    }

    /// What it renders, for the progress line.
    #[must_use]
    pub fn span(&self) -> Span {
        Span { start: self.from, end: self.to, tail: false }
    }

    #[must_use]
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Render and write it, a second at a time, `progress` told the frames
    /// made and heard for a cancel. A file the disk refuses is no failure:
    /// the print is kept in memory, naming no file, for the next save.
    pub fn run(self, progress: &Progress) -> Result<Printed, String> {
        let frames = frames_between(&self.tempo, self.from, self.to, self.rate as f32).max(1) as usize;
        let chunk = self.rate.max(1) as usize;
        let mut render = ClipRender::new(&self.tempo, self.rate, self.from);
        let named = crate::audio_track::recorder::claim_name(&self.folder).ok();
        let mut file = named.as_deref().and_then(|p| WavFile::create(p, self.rate, self.channels, Depth::Float32).ok());
        // A name claimed for a file that would not open gives its claim back.
        if let (None, Some(claimed)) = (&file, &named) {
            let _ = std::fs::remove_file(crate::audio_file::part_path(claimed));
        }
        let mut data = Vec::with_capacity(frames * usize::from(self.channels));
        let (mut l, mut r) = (vec![0.0f32; chunk], vec![0.0f32; chunk]);
        let mut done = 0;
        while done < frames {
            if progress.cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.to_string());
            }
            let n = chunk.min(frames - done);
            l[..n].fill(0.0);
            r[..n].fill(0.0);
            render.render(&self.clips, &mut l[..n], &mut r[..n]);
            let at = data.len();
            if self.channels == 2 {
                data.extend(l[..n].iter().zip(&r[..n]).flat_map(|(&a, &b)| [a, b]));
            } else {
                data.extend_from_slice(&l[..n]);
            }
            if file.as_mut().is_some_and(|f| f.write(&data[at..]).is_err()) {
                file = None;
            }
            done += n;
            progress.frames.store(done as u64, Ordering::Relaxed);
        }
        let pcm = Arc::new(SamplePcm { data, channels: self.channels, sample_rate: self.rate as f32 });
        let path = match file.map(|f| f.close().and_then(|part| part.commit())) {
            Some(Ok(path)) => {
                crate::audio_track::files::note(&path, &pcm);
                path
            }
            _ => PathBuf::new(),
        };
        Ok(Printed { pcm, from: self.from, gain: self.gain, path })
    }
}

/// The comp made one clip again, playing `take` — the print, made from
/// tick `from` — on top of every take it had, its fade-in and fade-out
/// where they were. Answers the clip's index.
pub fn land(clips: &mut Vec<Clip>, comp: Comp, take: AudioTake, printed: &Printed, map: &TempoMap) -> usize {
    let end = comp.end(clips);
    let fade_out = clips[comp.tail].audio.as_ref().map(|a| a.fades.fade_out);
    clips.drain(comp.head + 1..=comp.tail);
    let clip = &mut clips[comp.head];
    clip.length_ticks = end - clip.start_tick;
    clip.width = Clip::width_for(clip.length_ticks);
    if let Some(a) = clip.audio.as_mut() {
        if let Some(fade_out) = fade_out {
            a.fades.fade_out = fade_out;
        }
        a.gain = printed.gain;
    }
    let single = Comp { head: comp.head, tail: comp.head };
    let at = comp::stack(clips, single, take, printed.from, map);
    if let Some(a) = clips[comp.head].audio.as_mut() {
        a.active = at;
    }
    for (i, clip) in clips.iter_mut().enumerate() {
        clip.number = i + 1;
    }
    comp.head
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::comp::swipe;
    use crate::state::AudioClip;
    use phosphor_core::transport::Transport;

    const BAR: i64 = Transport::PPQ * 4;
    const BAR_FRAMES: usize = 96_000;

    fn map() -> Arc<TempoMap> {
        Arc::new(TempoMap::constant(12_000))
    }

    /// A take of six bars, every sample `level`, from a bar before the
    /// clip — so each has a handle.
    fn take(level: f32) -> AudioTake {
        AudioTake {
            path: format!("audio-{level}.wav").into(),
            pcm: Some(Arc::new(SamplePcm { data: vec![level; BAR_FRAMES * 6], channels: 1, sample_rate: 48_000.0 })),
            skip: BAR_FRAMES as i64,
        }
    }

    /// Four bars, two takes: bar 2 plays the first, the rest the second.
    fn comped() -> (Vec<Clip>, Comp) {
        let mut audio = AudioClip::of_take(take(0.25));
        audio.stack(take(0.5), 0, 0, &map());
        let mut clips = vec![Clip::of_audio(BAR, BAR * 4, audio)];
        let comp = Comp::of(&clips, 0, &map()).unwrap();
        let comp = swipe(&mut clips, comp, BAR * 2, BAR * 3, 0, &map()).unwrap();
        (clips, comp)
    }

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-comp-print-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_print_is_what_the_comp_plays_written_whole_and_lands_on_top_of_its_takes() {
        let (mut clips, comp) = comped();
        let dir = folder("whole");
        let printed = Job::new(&clips, comp, &map(), &dir).unwrap().run(&Progress::default()).unwrap();
        assert_eq!(printed.from, 0);
        let at = |tick: i64| printed.pcm.data[frames_between(&map(), 0, tick, 48_000.0) as usize];
        // Mid-stretch, each take whole; on the seam, the crossfade's middle
        // — two different takes at equal power, each at 0.707.
        assert!((at(BAR + BAR / 2) - 0.5).abs() < 1e-5);
        assert!((at(BAR * 2 + BAR / 2) - 0.25).abs() < 1e-5);
        let mid = std::f32::consts::FRAC_1_SQRT_2 * (0.25 + 0.5);
        assert!((at(BAR * 2) - mid).abs() < 0.01, "the seam reads {}", at(BAR * 2));
        // Across a second's boundary the reader carries on: no fade there.
        let second = 48_000usize;
        assert!((printed.pcm.data[second] - printed.pcm.data[second - 1]).abs() < 1e-5, "a chunk's edge was faded");
        // The handles hold the takes' hidden sound.
        assert!((at(BAR / 2) - 0.5).abs() < 1e-5);
        // On the disk, whole, the same sound; no `.part` left.
        let back = crate::audio_file::load_sound(&printed.path).unwrap();
        assert_eq!(back.data.len(), printed.pcm.data.len());
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().path().to_string_lossy().ends_with(".part")));

        let new = AudioTake { path: printed.path.clone(), pcm: Some(Arc::clone(&printed.pcm)), skip: 0 };
        let idx = land(&mut clips, comp, new, &printed, &map());
        assert_eq!(clips.len(), 1);
        let clip = &clips[idx];
        assert_eq!((clip.start_tick, clip.length_ticks), (BAR, BAR * 4));
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!((audio.takes.len(), audio.active), (3, 2), "the old takes went");
        // The clip's first tick hears the print's frame a bar in.
        assert_eq!(audio.engine().unwrap().source_start, BAR_FRAMES as i64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_print_leaves_nothing_on_the_disk() {
        let (clips, comp) = comped();
        let dir = folder("cancel");
        let progress = Progress::default();
        progress.cancel.store(true, Ordering::Relaxed);
        assert_eq!(Job::new(&clips, comp, &map(), &dir).unwrap().run(&progress).unwrap_err(), CANCELLED);
        let left: Vec<_> = std::fs::read_dir(&dir).map(|d| d.flatten().collect()).unwrap_or_default();
        assert!(left.is_empty(), "a cancelled print left {left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_print_refuses_a_missing_take() {
        let (mut clips, comp) = comped();
        clips[1].audio.as_mut().unwrap().takes[0].pcm = None;
        assert_eq!(Job::new(&clips, comp, &map(), &folder("missing")).err(), Some(MISSING));
    }
}
