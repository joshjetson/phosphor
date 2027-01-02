//! How an audio clip goes into a `.phos` file and comes back.
//!
//! The same rule as the sampler's: audio never enters the JSON. A take is
//! the path of its file, and a file that is not there on open keeps its
//! take — and its clip — in place, silent and drawn red.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use phosphor_core::fade::{ClipFades, Fade, FadeShape};
use phosphor_plugin::sample::SamplePcm;

use crate::retune::session::SessionTakeNotes;
use crate::state::{AudioClip, AudioTake};
use crate::stretch::SyncMode;

/// One take as the file stores it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionTake {
    /// Relative to the session for a recording in its sidecar, with `/`
    /// between the parts whatever machine wrote it.
    pub path: String,
    /// The frame of the file heard at the clip's first tick, before the
    /// trim — see `crate::state::audio_clip`. Absent when zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub skip: i64,
}

/// The recording side of a saved audio clip.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionAudio {
    /// Every take, oldest first.
    pub takes: Vec<SessionTake>,
    /// Which take plays. Absent when it is the first.
    #[serde(default, skip_serializing_if = "is_zero_index")]
    pub active: usize,
    /// Frames the left edge has moved by. Absent when none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub trim: i64,
    /// Clip gain, linear. Absent at unity.
    #[serde(default = "unity", skip_serializing_if = "is_unity")]
    pub gain: f32,
    /// How the recording follows the tempo, and the tempo it was made at —
    /// the sampler's two fields, kept the same way: both absent while sync
    /// is off, and the render never written.
    #[serde(default, skip_serializing_if = "SyncMode::is_off")]
    pub sync: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    /// The player's fades, each absent when there is none — so a song
    /// without them is written as it always was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<SessionFade>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<SessionFade>,
    /// The take editor's notes, a take each that was edited. Absent when
    /// none was, so a song without pitch edits is written as it always was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pitch: Vec<SessionTakeNotes>,
}

/// One fade as the file stores it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionFade {
    /// Its length in song ticks.
    pub ticks: i64,
    /// Its shape by name; absent when linear. A name this build does not
    /// know reads as linear.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shape: String,
    /// On a fade-in: it crosses with the clip before. Absent when not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cross: bool,
}

impl SessionFade {
    fn of(fade: Fade, cross: bool) -> Option<Self> {
        fade.is_on().then(|| Self {
            ticks: fade.ticks,
            shape: if fade.shape == FadeShape::Linear { String::new() } else { fade.shape.name().to_string() },
            cross,
        })
    }

    fn fade(&self) -> Fade {
        Fade { ticks: self.ticks.max(0), shape: FadeShape::from_name(&self.shape).unwrap_or_default() }
    }
}

fn unity() -> f32 {
    1.0
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` shape
fn is_unity(v: &f32) -> bool {
    *v == 1.0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(v: &i64) -> bool {
    *v == 0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_index(v: &usize) -> bool {
    *v == 0
}

impl SessionAudio {
    #[must_use]
    pub fn from_clip(clip: &AudioClip) -> Self {
        let (sync, bpm) = crate::stretch::to_session(clip.sync, clip.bpm);
        Self {
            takes: clip
                .takes
                .iter()
                .map(|t| SessionTake {
                    path: crate::sampler::session::portable_path(&t.path),
                    skip: t.skip,
                })
                .collect(),
            active: clip.active,
            trim: clip.trim,
            gain: clip.gain,
            sync,
            bpm,
            fade_in: SessionFade::of(clip.fades.fade_in, clip.fades.crosses()),
            fade_out: SessionFade::of(clip.fades.fade_out, false),
            pitch: clip.pitch.iter().map(SessionTakeNotes::from_notes).collect(),
        }
    }

    /// The clip back, each take's audio found through `decode`. A take
    /// whose file is not there keeps its place with no audio behind it.
    pub fn to_clip(&self, decode: &mut impl FnMut(&Path) -> Option<Arc<SamplePcm>>) -> AudioClip {
        let takes: Vec<AudioTake> = self
            .takes
            .iter()
            .map(|t| {
                let path = PathBuf::from(&t.path);
                AudioTake { pcm: decode(&path), path, skip: t.skip }
            })
            .collect();
        let (sync, bpm) = crate::stretch::from_session(&self.sync, self.bpm);
        AudioClip {
            active: self.active.min(takes.len().saturating_sub(1)),
            takes,
            trim: self.trim,
            gain: if self.gain.is_finite() { self.gain.clamp(0.0, AudioClip::MAX_GAIN) } else { 1.0 },
            sync,
            bpm,
            fades: ClipFades {
                fade_in: self.fade_in.as_ref().map(SessionFade::fade).unwrap_or_default(),
                fade_out: self.fade_out.as_ref().map(SessionFade::fade).unwrap_or_default(),
                cross: self.fade_in.as_ref().is_some_and(|f| f.cross),
            },
            follow: None,
            // A take's notes only for a take the clip has.
            pitch: self.pitch.iter().filter(|p| p.take < self.takes.len()).map(SessionTakeNotes::to_notes).collect(),
            tuned: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_round_trips_and_a_missing_take_keeps_its_place() {
        let pcm = Arc::new(SamplePcm { data: vec![0.25; 8], channels: 1, sample_rate: 48_000.0 });
        let mut clip = AudioClip::of_take(AudioTake {
            path: PathBuf::from("song.samples").join("audio-1.wav"),
            pcm: Some(pcm.clone()),
            skip: 64,
        });
        clip.stack(
            AudioTake { path: PathBuf::from("song.samples/audio-2.wav"), pcm: Some(pcm.clone()), skip: 64 },
            0,
            0,
            &phosphor_core::tempo_map::TempoMap::default(),
        );
        clip.gain = 0.5;
        clip.trim = 12;

        let stored = SessionAudio::from_clip(&clip);
        assert_eq!(stored.takes[0].path, "song.samples/audio-1.wav", "the path is not portable");
        let json = serde_json::to_string(&stored).unwrap();
        let back: SessionAudio = serde_json::from_str(&json).unwrap();

        // The second file has gone missing since the save.
        let mut decode = |path: &Path| path.ends_with("audio-1.wav").then(|| pcm.clone());
        let restored = back.to_clip(&mut decode);
        assert_eq!(restored.takes.len(), 2);
        assert_eq!(restored.active, 1);
        assert!((restored.gain - 0.5).abs() < 1e-6);
        assert_eq!(restored.trim, 12);
        assert!(restored.takes[0].pcm.is_some());
        assert!(restored.is_missing(), "the take that plays is the missing one");
        assert_eq!(restored.takes[1].path, PathBuf::from("song.samples/audio-2.wav"));
    }

    #[test]
    fn the_defaults_write_nothing() {
        let stored = SessionAudio {
            takes: vec![SessionTake { path: "a.wav".into(), skip: 0 }],
            active: 0,
            trim: 0,
            gain: 1.0,
            sync: String::new(),
            bpm: None,
            fade_in: None,
            fade_out: None,
            pitch: Vec::new(),
        };
        assert_eq!(serde_json::to_string(&stored).unwrap(), r#"{"takes":[{"path":"a.wav"}]}"#);
    }

    /// Fades and a crossfade come back as they went; a clip without them
    /// writes nothing new, and a song from before fades opens with none.
    #[test]
    fn fades_round_trip_and_are_absent_when_off() {
        use phosphor_core::fade::{Fade, FadeShape};
        let pcm = Arc::new(SamplePcm { data: vec![0.25; 8], channels: 1, sample_rate: 48_000.0 });
        let mut clip = AudioClip::of_take(AudioTake { path: PathBuf::from("a.wav"), pcm: Some(pcm.clone()), skip: 0 });
        let plain = serde_json::to_string(&SessionAudio::from_clip(&clip)).unwrap();
        assert!(!plain.contains("fade"), "{plain}");
        clip.fades.fade_in = Fade { ticks: 480, shape: FadeShape::EqualPower };
        clip.fades.cross = true;
        clip.fades.fade_out = Fade { ticks: 960, shape: FadeShape::Linear };
        let json = serde_json::to_string(&SessionAudio::from_clip(&clip)).unwrap();
        assert!(json.contains(r#""fade_in":{"ticks":480,"shape":"equal power","cross":true}"#), "{json}");
        assert!(json.contains(r#""fade_out":{"ticks":960}"#), "{json}");
        let back: SessionAudio = serde_json::from_str(&json).unwrap();
        assert_eq!(back.to_clip(&mut |_: &Path| Some(pcm.clone())).fades, clip.fades);
        let old: SessionAudio = serde_json::from_str(r#"{"takes":[{"path":"a.wav"}]}"#).unwrap();
        assert!(!old.to_clip(&mut |_: &Path| None).fades.any());
        // A shape from a later build reads as linear rather than failing.
        let later: SessionAudio = serde_json::from_str(r#"{"takes":[],"fade_out":{"ticks":5,"shape":"swoosh"}}"#).unwrap();
        assert_eq!(later.to_clip(&mut |_: &Path| None).fades.fade_out, Fade { ticks: 5, shape: FadeShape::Linear });
    }

    /// A synced clip keeps its sync and its tempo; turned off, it keeps
    /// only the tempo, and the render is never written either way.
    #[test]
    fn sync_and_bpm_are_kept_while_sync_is_on() {
        let pcm = Arc::new(SamplePcm { data: vec![0.25; 8], channels: 1, sample_rate: 48_000.0 });
        let mut clip = AudioClip::of_take(AudioTake { path: PathBuf::from("a.wav"), pcm: Some(pcm.clone()), skip: 0 });
        clip.sync = SyncMode::Smooth;
        clip.bpm = Some(92.5);
        let json = serde_json::to_string(&SessionAudio::from_clip(&clip)).unwrap();
        let back: SessionAudio = serde_json::from_str(&json).unwrap();
        let restored = back.to_clip(&mut |_: &Path| Some(pcm.clone()));
        assert_eq!((restored.sync, restored.bpm), (SyncMode::Smooth, Some(92.5)));
        assert!(restored.follow.is_none());
        clip.sync = SyncMode::Off;
        let json = serde_json::to_string(&SessionAudio::from_clip(&clip)).unwrap();
        assert!(!json.contains("sync") && json.contains("\"bpm\":92.5"), "{json}");
    }
}
