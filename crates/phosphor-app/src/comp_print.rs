//! Printing a comp: the stretches of every take it plays, and the
//! crossfades between them, rendered into one new take on top of the
//! stack — the old takes kept under it, so nothing chosen against is lost.
//!
//! The render is the engine's own clip reader
//! ([`phosphor_core::mixer::render_clips`]), so the print is what the
//! comp played, frame for frame. It reaches a bar past each end of the
//! comp, into the sound the takes hide there, so the printed take has
//! handles like any recording; the comp's own fade-in and fade-out stay
//! on the clip rather than in the print, where they can still be moved.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use phosphor_core::clip::MidiClip;
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::PUNCH_HANDLE_TICKS;
use phosphor_plugin::sample::SamplePcm;

use crate::audio_file::Depth;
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
}

/// Why a comp cannot be printed, in words for the bar.
pub const MISSING: &str = "a take here is missing \u{b7} find its file first";

/// Render `comp` of `clips` as it plays, a handle past each end. `Err`
/// says why not.
pub fn render(clips: &[Clip], comp: Comp, map: &TempoMap) -> Result<Printed, &'static str> {
    let pieces = &clips[comp.head..=comp.tail];
    if pieces.iter().any(|c| c.audio.as_ref().is_none_or(crate::state::AudioClip::is_missing)) {
        return Err(MISSING);
    }
    let first = pieces[0].audio.as_ref().ok_or(MISSING)?;
    let rate = first.rate();
    let channels = if first.buffers().any(|p| p.channels > 1) { 2 } else { 1 };
    // One level for all, kept on the clip; levels that differ, printed in.
    let shared = pieces.iter().all(|c| c.audio.as_ref().is_some_and(|a| a.gain == first.gain));
    let gain = if shared { first.gain } else { 1.0 };
    let (start, end) = (comp.start(clips), comp.end(clips));
    let (from, to) = ((start - PUNCH_HANDLE_TICKS).max(0), end + PUNCH_HANDLE_TICKS);
    let last = pieces.len() - 1;
    let engine: Vec<MidiClip> = pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let mut piece = piece.clone();
            if let Some(a) = piece.audio.as_mut() {
                if shared {
                    a.gain = 1.0;
                }
                // The outer ends reach into the handles, unfaded: the clip
                // keeps its fades.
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
    let frames = frames_between(map, from, to, rate).max(1) as usize;
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    phosphor_core::mixer::render_clips(&engine, map, rate as u32, from, &mut l, &mut r);
    let data = if channels == 2 { l.iter().zip(&r).flat_map(|(&a, &b)| [a, b]).collect() } else { l };
    Ok(Printed { pcm: Arc::new(SamplePcm { data, channels, sample_rate: rate }), from, gain })
}

/// Write a print where recordings go, under a recording's own kind of
/// name, whole or not at all. Answers where it went.
pub fn write(printed: &Printed, folder: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("print failed: {e}"))?;
    let target = crate::audio_track::recorder::free_name(folder);
    crate::audio_file::write_pcm(&target, &printed.pcm, Depth::Float32, &mut |_| true)
        .map_err(|e| format!("print failed: {e}"))?;
    crate::audio_track::files::note(&target, &printed.pcm);
    Ok(target)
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

    fn map() -> TempoMap {
        TempoMap::constant(12_000)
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

    #[test]
    fn a_print_is_what_the_comp_plays_and_lands_on_top_of_its_takes() {
        let (mut clips, comp) = comped();
        let printed = render(&clips, comp, &map()).unwrap();
        assert_eq!(printed.from, 0);
        let at = |tick: i64| printed.pcm.data[frames_between(&map(), 0, tick, 48_000.0) as usize];
        // Mid-stretch, each take whole; on the seam, the crossfade's middle
        // — two different takes at equal power, each at 0.707.
        assert!((at(BAR + BAR / 2) - 0.5).abs() < 1e-5);
        assert!((at(BAR * 2 + BAR / 2) - 0.25).abs() < 1e-5);
        let mid = std::f32::consts::FRAC_1_SQRT_2 * (0.25 + 0.5);
        assert!((at(BAR * 2) - mid).abs() < 0.01, "the seam reads {}", at(BAR * 2));
        // The handles hold the takes' hidden sound: the second take before
        // the comp, as the comp's first piece played it.
        assert!((at(BAR / 2) - 0.5).abs() < 1e-5);

        let new = AudioTake { path: "audio-9.wav".into(), pcm: Some(Arc::clone(&printed.pcm)), skip: 0 };
        let idx = land(&mut clips, comp, new, &printed, &map());
        assert_eq!(clips.len(), 1);
        let clip = &clips[idx];
        assert_eq!((clip.start_tick, clip.length_ticks), (BAR, BAR * 4));
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!((audio.takes.len(), audio.active), (3, 2), "the old takes went");
        // The clip's first tick hears the print's frame a bar in.
        assert_eq!(audio.engine().unwrap().source_start, BAR_FRAMES as i64);
    }

    #[test]
    fn a_print_refuses_a_missing_take() {
        let (mut clips, comp) = comped();
        clips[1].audio.as_mut().unwrap().takes[0].pcm = None;
        assert_eq!(render(&clips, comp, &map()).unwrap_err(), MISSING);
    }
}
