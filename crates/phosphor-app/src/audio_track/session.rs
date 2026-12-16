//! How an audio clip goes into a `.phos` file and comes back.
//!
//! The same rule as the sampler's: audio never enters the JSON. A take is
//! the path of its file, and a file that is not there on open keeps its
//! take — and its clip — in place, silent and drawn red.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use phosphor_plugin::sample::SamplePcm;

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
            follow: None,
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
        };
        assert_eq!(serde_json::to_string(&stored).unwrap(), r#"{"takes":[{"path":"a.wav"}]}"#);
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
