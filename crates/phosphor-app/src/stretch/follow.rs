//! Keeping every synced sound on the right render for the song's tempo.
//!
//! A sound's `sync` and its own `bpm` say what it should be playing; its
//! [`Follow`] is what it *is* playing. The pass here closes the gap: once a
//! frame for the live song, and once — synchronously — for every offline
//! render. A repitch needs no render, so it follows at once. A stretch
//! takes its render from [`super::Renders`] when one is ready and asks for
//! one when not; until it lands the sound **plays as it did before**, so a
//! tempo change never makes a loop jump in pitch or go silent, and the
//! swap happens at its next note.
//!
//! Pads follow the song's opening tempo. A pad can be struck anywhere, so
//! a song whose tempo changes would need a render per tempo; one tempo,
//! the song's own, keeps what plays and what an export renders the same.
//!
//! An audio clip knows where it is, so it follows every change of the map
//! exactly (see [`super::clip`]). In a song whose tempo changes, a clip
//! moved is a new render, and until it lands the clip plays the one it
//! had, from where its first frame lands on it — near, not exact, for that
//! moment. Under one tempo a clip's render does not care where it sits.
//! Repitch is a render for a clip: the mixer reads a clip at its own speed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use phosphor_core::tempo_map::TempoMap;
use phosphor_dsp::stretch::Warp;
use phosphor_plugin::sample::SamplePcm;

use super::job::centi;
use super::job::Made;
use super::renders::Table;
use super::{synced, Job, RenderKey, SyncMode};
use crate::sampler::{LayerState, SamplerState};
use crate::state::{AudioClip, Clip, TrackState};

/// What a synced sound is playing in place of its recording.
///
/// Derived, never saved and never compared: it is rebuilt from `sync`,
/// `bpm` and the tempo whenever they change, and two sounds that differ
/// only in it are the same sound to undo.
#[derive(Debug, Clone)]
pub struct Follow {
    /// The render's key; `None` for a pad's repitch, which plays the
    /// recording.
    pub key: Option<RenderKey>,
    pub pcm: Arc<SamplePcm>,
    /// Where every frame of the recording is in `pcm`: how a trim point or
    /// a clip's first frame is moved onto it.
    pub warp: Warp,
    /// The voice's speed: the song's tempo over the loop's for a pad's
    /// repitch, one for a render.
    pub speed: f32,
}

impl Follow {
    /// Whether this follows `source`. A clip whose take was just changed
    /// still holds the old take's follow until the next pass, and must not
    /// play it.
    #[must_use]
    pub fn is_of(&self, source: &Arc<SamplePcm>) -> bool {
        self.key.map_or_else(|| Arc::ptr_eq(&self.pcm, source), |key| key.is_of(source))
    }

    /// Where frame `frame` of the recording is in what this plays.
    #[must_use]
    pub fn moved(&self, frame: i64) -> i64 {
        self.warp.output_at(frame as f64).round() as i64
    }
}

/// What a sound should be playing now.
#[derive(Clone, Copy)]
enum Want {
    /// Its own recording, as it is.
    Plain,
    /// The recording at this speed: a pad's repitch.
    Repitch(f32),
    /// The render under this key.
    Render(RenderKey),
}

fn layer_want(layer: &LayerState, source: &Arc<SamplePcm>, song_bpm: f64) -> Want {
    match synced(layer.sync, layer.bpm) {
        None => Want::Plain,
        Some((_, bpm)) if centi(bpm) == centi(song_bpm) => Want::Plain,
        Some((SyncMode::Repitch, bpm)) => Want::Repitch((song_bpm / bpm) as f32),
        Some((mode, bpm)) => Want::Render(RenderKey::for_tempo(source, mode, bpm, song_bpm)),
    }
}

/// The frame of a clip's recording heard at its first tick.
fn clip_skip(audio: &AudioClip) -> i64 {
    audio.active_take().map_or(0, |t| t.skip) + audio.trim
}

/// A clip renders every mode, repitch included — the mixer reads a clip at
/// its own speed — and follows the map exactly. Under one tempo its render
/// is keyed as a pad's is, so it does not care where the clip sits.
fn clip_want(audio: &AudioClip, source: &Arc<SamplePcm>, start: i64, map: &TempoMap, digest: u64) -> Want {
    match synced(audio.sync, audio.bpm) {
        None => Want::Plain,
        Some((_, bpm)) if map.is_constant() && centi(bpm) == centi(map.base_bpm()) => Want::Plain,
        Some((mode, bpm)) if map.is_constant() => Want::Render(RenderKey::for_tempo(source, mode, bpm, map.base_bpm())),
        Some((mode, bpm)) => Want::Render(RenderKey::for_clip(source, mode, bpm, start, clip_skip(audio), digest)),
    }
}

/// What one pass over the song asks of its table: jobs for renders nobody
/// has asked for yet, and the keys of those already asked for and still
/// wanted. A sound waiting for its render costs a key a frame, not a job.
#[derive(Default)]
pub struct Asks {
    pub jobs: Vec<Job>,
    pub keys: Vec<RenderKey>,
}

impl Asks {
    fn ask(&mut self, key: RenderKey, table: &dyn Table, make: impl FnOnce() -> Job) {
        if table.asked(&key) {
            if !self.keys.contains(&key) {
                self.keys.push(key);
            }
        } else if !self.jobs.iter().any(|j| j.key == key) {
            self.jobs.push(make());
        }
    }
}

/// Bring one follow up to what is wanted, finding renders in `table` and
/// asking for the missing ones (made by `make`), and answer whether what
/// plays changed. A render that is missing leaves the follow alone: the
/// sound plays as it did before.
fn settle(
    follow: &mut Option<Follow>,
    source: &Arc<SamplePcm>,
    want: Want,
    make: impl FnOnce() -> Job,
    table: &dyn Table,
    asks: &mut Asks,
) -> bool {
    let next = match want {
        Want::Plain => None,
        Want::Repitch(speed) => {
            if follow.as_ref().is_some_and(|f| f.key.is_none() && f.speed == speed && Arc::ptr_eq(&f.pcm, source)) {
                return false;
            }
            Some(Follow { key: None, pcm: Arc::clone(source), warp: Warp::constant(source.frames(), 1.0), speed })
        }
        Want::Render(key) => {
            if follow.as_ref().is_some_and(|f| f.key == Some(key)) {
                return false;
            }
            match table.made(&key) {
                Some(made) => Some(Follow { key: Some(key), pcm: made.pcm, warp: made.warp, speed: 1.0 }),
                None => {
                    asks.ask(key, table, make);
                    return false;
                }
            }
        }
    };
    let changed = follow.is_some() || next.is_some();
    *follow = next;
    changed
}

fn follow_layer(layer: &mut LayerState, song_bpm: f64, table: &dyn Table, asks: &mut Asks) -> bool {
    let Some(source) = layer.pcm.clone() else {
        return layer.follow.take().is_some();
    };
    let want = layer_want(layer, &source, song_bpm);
    let (sync, bpm) = (layer.sync, layer.bpm.unwrap_or(song_bpm));
    settle(&mut layer.follow, &source, want, || Job::for_tempo(&source, sync, bpm, song_bpm), table, asks)
}

/// The notes a clip's take is to be sung with, when any is moved (see
/// [`crate::retune`]).
fn moved_notes(audio: &AudioClip) -> Option<&crate::retune::TakeNotes> {
    audio.take_notes().filter(|n| n.is_moved())
}

/// A clip in two stages: first its take sung with its moved notes, then
/// that — as it would a take — stretched to the tempo. Each stage waits for
/// its render as a stretch does, the clip playing as it did meanwhile.
fn follow_clip(clip: &mut Clip, map: &TempoMap, digest: u64, table: &dyn Table, asks: &mut Asks) -> bool {
    let start = clip.start_tick;
    let Some(audio) = clip.audio.as_mut() else { return false };
    let Some(take) = audio.active_take().and_then(|t| t.pcm.clone()) else {
        return audio.follow.take().is_some() | audio.tuned.take().is_some();
    };
    // The notes by their field, so the render they want can be settled
    // beside them without a copy a frame.
    let active = audio.active;
    let tuned = match audio.pitch.iter().find(|n| n.take == active && n.is_moved()) {
        Some(notes) => {
            let want = Want::Render(RenderKey::for_pitch(&take, notes));
            settle(&mut audio.tuned, &take, want, || Job::for_pitch(&take, notes), table, asks)
        }
        None => audio.tuned.take().is_some(),
    };
    let source = audio.heard_take(&take);
    let want = clip_want(audio, &source, start, map, digest);
    let (sync, bpm, skip) = (audio.sync, audio.bpm.unwrap_or_else(|| map.base_bpm()), clip_skip(audio));
    let make = || {
        if map.is_constant() {
            Job::for_tempo(&source, sync, bpm, map.base_bpm())
        } else {
            Job::for_clip(&source, sync, bpm, start, skip, map)
        }
    };
    settle(&mut audio.follow, &source, want, make, table, asks) | tuned
}

/// Whether a follow is still waiting for the render `want` names.
fn waiting(follow: Option<&Follow>, want: Want) -> bool {
    match want {
        Want::Render(key) => follow.is_none_or(|f| f.key != Some(key)),
        _ => false,
    }
}

/// Whether a layer is waiting for a render: synced, and not yet playing
/// the one the tempo wants.
#[must_use]
pub fn is_pending(layer: &LayerState, song_bpm: f64) -> bool {
    layer.pcm.as_ref().is_some_and(|source| waiting(layer.follow.as_ref(), layer_want(layer, source, song_bpm)))
}

/// The same for an audio clip, against the whole map.
#[must_use]
pub fn clip_is_pending(clip: &Clip, map: &TempoMap) -> bool {
    let Some(audio) = clip.audio.as_ref() else { return false };
    let Some(take) = audio.active_take().and_then(|t| t.pcm.as_ref()) else { return false };
    let source = audio.heard_take(take);
    waiting(audio.follow.as_ref(), clip_want(audio, &source, clip.start_tick, map, super::clip::digest(map)))
}

/// Whether a clip is waiting for its take to be sung with its moved notes
/// as they are now.
#[must_use]
pub fn pitch_is_pending(audio: &AudioClip) -> bool {
    let Some(take) = audio.active_take().and_then(|t| t.pcm.as_ref()) else { return false };
    moved_notes(audio).is_some_and(|notes| waiting(audio.tuned.as_ref(), Want::Render(RenderKey::for_pitch(take, notes))))
}

/// What a playground loop should play: a player reads its loop tick-locked
/// — its phase onto its length — so the recording itself, read that way,
/// is already a repitch in time. Only the modes that keep the pitch need a
/// render, made as a pad's is, for the song's tempo.
fn loop_want(sync: SyncMode, bpm: f64, source: &Arc<SamplePcm>, song_bpm: f64) -> Want {
    match sync {
        SyncMode::Beats | SyncMode::Smooth if centi(bpm) != centi(song_bpm) => {
            Want::Render(RenderKey::for_tempo(source, sync, bpm, song_bpm))
        }
        _ => Want::Plain,
    }
}

/// The live pass over one playground loop, recorded at `bpm`: its follow
/// brought up to the render for `song_bpm` when one is wanted and ready,
/// asked for when not. Answers whether what it plays changed.
pub fn follow_loop(
    follow: &mut Option<Follow>,
    source: &Arc<SamplePcm>,
    (sync, bpm): (SyncMode, f64),
    song_bpm: f64,
    table: &dyn Table,
    asks: &mut Asks,
) -> bool {
    let want = loop_want(sync, bpm, source, song_bpm);
    settle(follow, source, want, || Job::for_tempo(source, sync, bpm, song_bpm), table, asks)
}

/// The live pass over one sampler. Answers whether anything it plays
/// changed — the pads then go to the engine again.
pub fn follow_sampler(state: &mut SamplerState, song_bpm: f64, table: &dyn Table, asks: &mut Asks) -> bool {
    let mut changed = false;
    for layer in state.all_layers_mut() {
        changed |= follow_layer(layer, song_bpm, table, asks);
    }
    changed
}

/// The live pass over one track's audio clips, `digest` being the map's
/// (see [`super::clip::digest`]) — worked out once a frame, not once a
/// clip. Answers the clips whose sound changed, for the engine to hear.
pub fn follow_clips(clips: &mut [Clip], map: &TempoMap, digest: u64, table: &dyn Table, asks: &mut Asks) -> Vec<usize> {
    clips
        .iter_mut()
        .enumerate()
        .filter_map(|(index, clip)| follow_clip(clip, map, digest, table, asks).then_some(index))
        .collect()
}

/// An offline pass's own renders: nothing is ever "asked" here, it is made
/// on the spot.
impl Table for HashMap<RenderKey, Made> {
    fn made(&self, key: &RenderKey) -> Option<Made> {
        self.get(key).cloned()
    }

    fn asked(&self, _: &RenderKey) -> bool {
        false
    }
}

/// Every synced sound in `tracks` — pads and audio clips — brought up to
/// date *now*, rendering what is missing on this thread: an export's,
/// before its first block. A buffer shared by several sounds (a chop's
/// slices) is rendered once. `stretching` is set while any render is being
/// made, for the progress line to say so. Answers `false` when `cancel`
/// was set part-way.
pub fn bring_current(tracks: &mut [TrackState], tempo: &TempoMap, cancel: &AtomicBool, stretching: &AtomicBool) -> bool {
    let song_bpm = tempo.base_bpm();
    let digest = super::clip::digest(tempo);
    let mut made: HashMap<RenderKey, Made> = HashMap::new();
    // Three times: the first pass asks for what is missing, the next plays
    // it — and a clip with moved notes whose sung take is then stretched
    // asks for the stretch only once its sung take is there, so a third.
    for _ in 0..3 {
        let mut asks = Asks::default();
        for track in tracks.iter_mut() {
            if let Some(sampler) = track.sampler.as_deref_mut() {
                for layer in sampler.all_layers_mut() {
                    follow_layer(layer, song_bpm, &made, &mut asks);
                }
            }
            for clip in &mut track.clips {
                follow_clip(clip, tempo, digest, &made, &mut asks);
            }
        }
        for job in asks.jobs {
            stretching.store(true, Ordering::Relaxed);
            let render = job.render(&mut |_| !cancel.load(Ordering::Relaxed));
            stretching.store(false, Ordering::Relaxed);
            let Some(render) = render else { return false };
            made.insert(job.key, render);
        }
    }
    true
}

/// Let go of every render a track holds — what an undo step keeps of it.
/// A follow is rebuilt from the settings that are kept; holding renders in
/// history would make a long evening of tempo changes a long list of
/// buffers. The table keeps whatever is still playing.
pub fn forget(track: &mut TrackState) {
    if let Some(sampler) = track.sampler.as_deref_mut() {
        forget_in_sampler(sampler);
    }
    forget_in_clips(&mut track.clips);
}

pub fn forget_in_sampler(state: &mut SamplerState) {
    for layer in state.all_layers_mut() {
        layer.follow = None;
    }
}

/// Hand restored clips the renders the clips they replace were playing,
/// where the two play the same recording and the restored one came back
/// with none — what an undo does to a clip whose render is not in the
/// table any more (a song whose tempo changes keys a clip's render by where
/// it sits, and a long clip's render at its old place may have been let go).
/// The next lookup replaces it with the right render when the table has it;
/// until then the clip plays as it did a moment ago, near, never plain.
pub fn carry_clips(outgoing: &[Clip], restored: &mut [Clip]) {
    // A take sung with moved notes is carried only to a clip that moves
    // them the same way: the same render, not a near one — a pitch a
    // moment wrong is heard.
    let sung: Vec<&Follow> = outgoing.iter().filter_map(|c| c.audio.as_ref()?.tuned.as_ref()).collect();
    for audio in restored.iter_mut().filter_map(|c| c.audio.as_mut()) {
        let Some(take) = audio.active_take().and_then(|t| t.pcm.clone()) else { continue };
        if audio.tuned.is_none() {
            let key = moved_notes(audio).map(|n| RenderKey::for_pitch(&take, n));
            audio.tuned = key.and_then(|key| sung.iter().find(|f| f.key == Some(key))).map(|f| (*f).clone());
        }
    }
    let playing: Vec<&Follow> = outgoing.iter().filter_map(|c| c.audio.as_ref()?.follow.as_ref()).collect();
    for audio in restored.iter_mut().filter_map(|c| c.audio.as_mut()) {
        if audio.follow.is_some() || audio.sync == SyncMode::Off {
            continue;
        }
        let Some(take) = audio.active_take().and_then(|t| t.pcm.clone()) else { continue };
        let source = audio.heard_take(&take);
        audio.follow = playing.iter().find(|f| f.is_of(&source)).map(|f| (*f).clone());
    }
}

/// The same for a sampler's layers, matched by their recording.
pub fn carry_sampler(outgoing: &SamplerState, restored: &mut SamplerState) {
    let playing: Vec<&Follow> = outgoing.all_layers().filter_map(|l| l.follow.as_ref()).collect();
    for layer in restored.all_layers_mut() {
        if layer.follow.is_some() || layer.sync == SyncMode::Off {
            continue;
        }
        let Some(source) = layer.pcm.as_ref() else { continue };
        layer.follow = playing.iter().find(|f| f.is_of(source)).map(|f| (*f).clone());
    }
}

pub fn forget_in_clips(clips: &mut [Clip]) {
    for audio in clips.iter_mut().filter_map(|c| c.audio.as_mut()) {
        audio.follow = None;
        audio.tuned = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn loop_layer() -> LayerState {
        let pcm = Arc::new(SamplePcm { data: vec![0.25; 96_000], channels: 1, sample_rate: 48_000.0 });
        let mut layer = LayerState::from_wav(PathBuf::from("loop 100bpm.wav"), pcm);
        layer.sync = SyncMode::Beats;
        layer.bpm = Some(100.0);
        layer
    }

    /// A buffer with a hit every half second, from silence.
    fn hits_layer() -> LayerState {
        let mut data = vec![0.0f32; 96_000];
        for k in 0..4 {
            for i in 0..2_000 {
                data[k * 24_000 + i] = (-(i as f32) / 300.0).exp() * (i as f32 * 0.2).sin();
            }
        }
        LayerState { pcm: Some(Arc::new(SamplePcm { data, channels: 1, sample_rate: 48_000.0 })), ..loop_layer() }
    }

    fn none() -> HashMap<RenderKey, Made> {
        HashMap::new()
    }

    #[test]
    fn a_pending_render_plays_as_before_and_is_asked_for_once() {
        let mut layer = loop_layer();
        let mut asks = Asks::default();
        assert!(!follow_layer(&mut layer, 120.0, &none(), &mut asks));
        assert!(layer.follow.is_none(), "a pending render changed what plays");
        assert!(is_pending(&layer, 120.0));
        assert!(!follow_layer(&mut layer.clone(), 120.0, &none(), &mut asks));
        assert_eq!(asks.jobs.len(), 1, "one buffer at one tempo was asked for twice");
        let engine = layer.engine_layer().unwrap();
        assert!(Arc::ptr_eq(&engine.pcm, layer.pcm.as_ref().unwrap()));
    }

    /// A table that has the job already: the pass hands back its key, and
    /// builds no job.
    #[test]
    fn a_render_already_asked_for_costs_a_key() {
        struct Asked;
        impl Table for Asked {
            fn made(&self, _: &RenderKey) -> Option<Made> {
                None
            }
            fn asked(&self, _: &RenderKey) -> bool {
                true
            }
        }
        let mut asks = Asks::default();
        follow_layer(&mut loop_layer(), 120.0, &Asked, &mut asks);
        assert!(asks.jobs.is_empty() && asks.keys.len() == 1);
    }

    /// A landed render plays with its trim moved by the render's own line:
    /// an edge on a hit lands on that hit's new place.
    #[test]
    fn a_landed_render_is_played_with_its_trim_mapped() {
        let mut layer = hits_layer();
        layer.start_frame = 24_000;
        layer.end_frame = 72_000;
        let mut asks = Asks::default();
        follow_layer(&mut layer, 120.0, &none(), &mut asks);
        let job = asks.jobs.remove(0);
        let mut table = none();
        table.insert(job.key, job.render(&mut |_| true).unwrap());
        assert!(follow_layer(&mut layer, 120.0, &table, &mut Asks::default()));
        assert!(!is_pending(&layer, 120.0));
        let engine = layer.engine_layer().unwrap();
        assert!(Arc::ptr_eq(&engine.pcm, &table[&job.key].pcm));
        assert!(engine.start_frame.abs_diff(20_000) <= 24, "{}", engine.start_frame);
        assert!(engine.end_frame.abs_diff(60_000) <= 24, "{}", engine.end_frame);
        assert_eq!(engine.speed, 1.0);
        // The same tempo again changes nothing.
        assert!(!follow_layer(&mut layer, 120.0, &table, &mut Asks::default()));
    }

    #[test]
    fn repitch_follows_at_once_and_off_lets_go() {
        let mut layer = loop_layer();
        layer.sync = SyncMode::Repitch;
        assert!(follow_layer(&mut layer, 125.0, &none(), &mut Asks::default()));
        let engine = layer.engine_layer().unwrap();
        assert_eq!(engine.speed, 1.25);
        assert_eq!(engine.end_frame, 96_000, "a repitch moved the trim");
        layer.sync = SyncMode::Off;
        assert_eq!(layer.engine_layer().unwrap().speed, 1.0, "off still played the old follow");
        assert!(follow_layer(&mut layer, 125.0, &none(), &mut Asks::default()));
        assert!(layer.follow.is_none());
    }

    #[test]
    fn at_its_own_tempo_a_loop_plays_its_recording() {
        let mut layer = loop_layer();
        let mut asks = Asks::default();
        follow_layer(&mut layer, 100.0, &none(), &mut asks);
        assert!(asks.jobs.is_empty() && layer.follow.is_none());
    }

    /// A synced recording plays its take until its render lands, then the
    /// render from where its first frame landed on it; a different take
    /// picked plays that take at once, not the old take's render.
    #[test]
    fn a_clip_plays_its_render_from_its_first_frame_and_never_another_takes() {
        use crate::state::{AudioClip, AudioTake};
        let take = |frames: usize| AudioTake {
            path: PathBuf::from("vox.wav"),
            pcm: Some(Arc::new(SamplePcm { data: vec![0.25; frames], channels: 1, sample_rate: 48_000.0 })),
            skip: 4_800,
        };
        let mut audio = AudioClip::of_take(take(96_000));
        audio.takes.push(take(48_000));
        audio.sync = SyncMode::Repitch;
        audio.bpm = Some(100.0);
        let mut clip = Clip::of_audio(0, 3_840, audio);
        let map = TempoMap::constant(12_000);
        let digest = super::super::clip::digest(&map);
        let mut asks = Asks::default();
        assert!(!follow_clip(&mut clip, &map, digest, &none(), &mut asks));
        assert!(clip_is_pending(&clip, &map));
        assert_eq!(clip.audio.as_ref().unwrap().engine().unwrap().source_start, 4_800, "pending moved the take");

        let job = asks.jobs.remove(0);
        let mut table = none();
        table.insert(job.key, job.render(&mut |_| true).unwrap());
        assert!(follow_clip(&mut clip, &map, digest, &table, &mut Asks::default()));
        let engine = clip.audio.as_ref().unwrap().engine().unwrap();
        assert!(Arc::ptr_eq(&engine.pcm, &table[&job.key].pcm));
        assert_eq!(engine.source_start, 4_000);

        let audio = clip.audio.as_mut().unwrap();
        audio.active = 1;
        let engine = audio.engine().unwrap();
        assert_eq!(engine.pcm.frames(), 48_000, "another take played the old take's render");
    }

    /// The slices of one chopped break share one render.
    #[test]
    fn an_offline_pass_renders_a_shared_buffer_once() {
        let mut state = SamplerState::new();
        let layer = hits_layer();
        for (pad, (start, end)) in [(0usize, (0u64, 48_000u64)), (1, (48_000, 96_000))] {
            state.pads[pad].layers.push(LayerState { start_frame: start, end_frame: end, ..layer.clone() });
        }
        let mut track = TrackState::new("s", 0, false, phosphor_core::project::TrackKind::Instrument, Vec::new());
        track.sampler = Some(Box::new(state));
        let tracks = std::slice::from_mut(&mut track);
        let flag = AtomicBool::new(false);
        assert!(bring_current(tracks, &TempoMap::constant(12_000), &AtomicBool::new(false), &flag));
        assert!(!flag.load(Ordering::Relaxed), "still said to be stretching");
        let sampler = tracks[0].sampler.as_deref().unwrap();
        let (a, b) = (&sampler.pads[0].layers[0], &sampler.pads[1].layers[0]);
        let (fa, fb) = (a.follow.as_ref().unwrap(), b.follow.as_ref().unwrap());
        assert!(Arc::ptr_eq(&fa.pcm, &fb.pcm), "two renders of one break");
        assert!(b.engine_layer().unwrap().start_frame.abs_diff(40_000) <= 24);
        forget(&mut tracks[0]);
        assert!(tracks[0].sampler.as_deref().unwrap().pads[0].layers[0].follow.is_none());
    }
}
