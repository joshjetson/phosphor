//! Bouncing a track: its sound printed to audio, on a new audio track.
//!
//! `b` renders a track the way a freeze does ([`crate::freeze::stem`]) —
//! on its own, at unity, centred, dry of its sends, its instrument, MIDI
//! effects and inserts all in the sound — and lays the audio on a new
//! audio track right under it, which takes over the strip: the fader, the
//! pan, the sends, the channel EQ, the group and the lanes and LFOs that
//! ride them. The source is muted, not removed, so the part can still be
//! changed and bounced again; `B` replaces it instead. Either is one undo
//! step, and redo puts the audio back without rendering again.
//!
//! One render covers every clip bounced, from bar 1 — where the song's
//! playback starts its instruments' clocks — to the last one's end and
//! its ring, so the audio joins as the music did and holds what was heard;
//! it is then cut into a clip for each clip of the source — clips that
//! touch make one — each running on until its sound has rung out or the
//! next one starts. A frozen track whose audio is up to date is not
//! rendered again: its frozen audio is cut the same way.
//!
//! The audio is a recording like any other: written whole into the song's
//! samples folder under a recording's name, kept by every save while a
//! clip or an undo step holds it, and swept when none does.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use phosphor_core::chord_map::ChordMap;
use phosphor_core::project::TrackKind;
use phosphor_core::tempo_map::TempoMap;
use phosphor_plugin::sample::SamplePcm;

use crate::audio_file::Depth;
use crate::audio_track::files;
use crate::render::{self, Progress, Song, Span};
use crate::sampler::sidecar;
use crate::state::{frames_between, tick_after_frames, AudioClip, AudioTake, Clip, TrackState};

/// Why the track at hand cannot be rendered for `verb` — a bounce, a
/// chop — in the words the screen says, or `None` when it can. Asked
/// before anything is rendered.
#[must_use]
pub fn refusal(track: &TrackState, picked: Option<&[usize]>, (map, chords): (&TempoMap, &ChordMap), verb: &str) -> Option<String> {
    let name = crate::state::elide_right(&track.name, 12);
    match track.kind {
        TrackKind::Return(_) => return Some("returns can't bounce \u{00b7} spc+b exports them as stems".into()),
        TrackKind::Master => return Some("the master can't bounce \u{00b7} spc+b exports the mix".into()),
        TrackKind::Group => return Some("groups can't bounce yet \u{00b7} bounce their tracks".into()),
        TrackKind::Instrument | TrackKind::Audio => {}
    }
    if ranges(track, picked).is_empty() {
        return Some(format!("'{name}' has no clips to {verb}"));
    }
    let one = std::slice::from_ref(track);
    if crate::state::export_panel::missing_plugins(one, map, chords) > 0 {
        return Some(format!("'{name}' is missing a plugin \u{00b7} fix it, then {verb}"));
    }
    if crate::state::export_panel::missing_sounds(one) > 0 {
        return Some(format!("'{name}' is missing a sound \u{00b7} fix it, then {verb}"));
    }
    None
}

/// The stretches of `track` a bounce prints, in ticks, in order, those
/// that touch made one: its clips that sound — `picked` of them, when some
/// are picked — or, for a pattern chain running with no clips, the chain
/// from bar 1.
#[must_use]
pub fn ranges(track: &TrackState, picked: Option<&[usize]>) -> Vec<(i64, i64)> {
    let mut ranges: Vec<(i64, i64)> = track
        .clips
        .iter()
        .enumerate()
        .filter(|(i, c)| picked.is_none_or(|p| p.contains(i)) && c.sounds())
        .map(|(_, c)| (c.start_tick, c.start_tick + c.length_ticks))
        .collect();
    if ranges.is_empty() && picked.is_none() {
        let chain = track.sequencer.as_deref().filter(|s| s.is_playing()).map(crate::sequencer::SequencerState::pass_ticks);
        ranges.extend(chain.filter(|&end| end > 0).map(|end| (0, end)));
    }
    ranges.sort_unstable();
    let mut merged: Vec<(i64, i64)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// What a bounced track is called: the source's name, short, with `-au`
/// — `Bass-au` — or a number on it when that is taken. Eight letters at
/// most, as every track name is.
#[must_use]
pub fn bounced_name(name: &str, taken: &[&str]) -> String {
    derived_name(name, "au", taken)
}

/// A track made from `name`'s — a bounce's `-au`, a chop's `-ch` — called
/// `<name>-<tag>`, the name cut short to leave room, with a number on it
/// when that is taken: `Bass-au`, `Bass-au2`. Eight letters at most, as
/// every track name is.
#[must_use]
pub fn derived_name(name: &str, tag: &str, taken: &[&str]) -> String {
    // Made from one made before is still the source's: `wave-au`, not
    // `wave--au`.
    let mark = format!("-{tag}");
    let name = name.strip_suffix(mark.as_str()).filter(|n| !n.is_empty()).unwrap_or(name);
    let head = |n: usize| name.chars().take(n).collect::<String>();
    let room = TrackState::NAME_CHARS - mark.len();
    let first = format!("{}{mark}", head(room));
    if !taken.contains(&first.as_str()) {
        return first;
    }
    (2..100).map(|n| format!("{}{mark}{n}", head(room - n.to_string().len()))).find(|c| !taken.contains(&c.as_str())).unwrap_or(first)
}

/// The audio track a bounce of `source` makes, playing `clips`: the
/// source's strip — fader, pan, sends, channel EQ, group, colour, mute, solo and
/// the lanes and LFOs on them — and nothing of its sound, which is in the
/// audio now. Not armed, and not listening to an input.
#[must_use]
pub fn new_track(source: &TrackState, name: &str, clips: Vec<Clip>) -> TrackState {
    let mut track = TrackState::new(name, source.color_index, false, TrackKind::Audio, clips);
    take_strip(&mut track, source, false);
    track.monitor = false;
    for (i, clip) in track.clips.iter_mut().enumerate() {
        clip.number = i + 1;
    }
    track
}

/// `source`'s strip onto `track`, a track made from it: the fader, pan,
/// sends, channel EQ, group, mute, solo and the lanes and LFOs on them —
/// and, `with_inserts`, its insert chain and the lanes and LFOs on that
/// too. A bounce prints the inserts into its audio and takes the strip; a
/// chop cuts the sound before the inserts, and its sampler plays them live,
/// so the slices go through them as the part did.
pub fn take_strip(track: &mut TrackState, source: &TrackState, with_inserts: bool) {
    track.volume = source.volume;
    track.pan = source.pan;
    track.sends = source.sends;
    track.eq = source.eq;
    track.group = source.group;
    track.muted = source.muted;
    // A soloed source keeps its solo: the new track takes the solo too, so
    // what was heard alone is still heard alone — and undoing it leaves
    // the solo exactly where it was.
    track.soloed = source.soloed;
    if with_inserts {
        // A slot keyed off the new track itself cannot be: its key goes.
        let mut chain = source.fx_chain.clone();
        crate::sidechain::fit_keys(&mut chain, track);
        track.fx_chain = chain;
    }
    // The instrument's own lanes and LFOs are the source's instrument's,
    // not this one's.
    let kept = |target: phosphor_core::modulation::Target| target.is_strip() || (with_inserts && target.is_effect());
    track.automation = source.automation.clone();
    track.automation.retain(|lane| match lane.param {
        phosphor_core::envelope::Param::Control(target) => kept(target),
        phosphor_core::envelope::Param::Mute => true,
    });
    track.lfos = source.lfos;
    let gone: Vec<usize> = track.lfos.iter().filter(|(_, lfo)| !kept(lfo.target)).map(|(slot, _)| slot).collect();
    for slot in gone {
        track.lfos.remove(slot);
    }
}

/// What a [`Render`] is for, which decides whether the inserts are in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Printed whole, inserts and all: the new track takes only the strip.
    Bounce,
    /// The sound before the inserts: the chop's sampler takes the chain
    /// and plays it live (see [`take_strip`]).
    Chop,
    /// Recordings joined into one (see [`crate::state::clip_join`]): the
    /// sound the clips play, before the inserts, which go on playing it
    /// live — one stretch from the first clip's start to the last one's
    /// end, the gaps between them silence in it.
    Join,
}

impl Purpose {
    /// The word a refusal uses: "fix it, then bounce".
    #[must_use]
    pub fn verb(self) -> &'static str {
        match self {
            Self::Bounce => "bounce",
            Self::Chop => "chop",
            Self::Join => "join",
        }
    }
}

/// The stem without its inserts, nor what they followed: the lanes and
/// LFOs on them, and the tracks that only keyed them.
fn dry(stem: &mut Vec<TrackState>) {
    let Some(track) = stem.first_mut() else { return };
    track.fx_chain.clear();
    track.automation.retain(|lane| !matches!(lane.param, phosphor_core::envelope::Param::Control(t) if t.is_effect()));
    let on_effects: Vec<usize> = track.lfos.iter().filter(|(_, lfo)| lfo.target.is_effect()).map(|(slot, _)| slot).collect();
    for slot in on_effects {
        track.lfos.remove(slot);
    }
    let keys = crate::sidechain::sources_of(track);
    let mut first = true;
    stem.retain(|t| std::mem::take(&mut first) || t.mixer_id.is_some_and(|id| keys.contains(&id)));
}

/// A bounce to run: the render of the track, and the song it goes beside.
pub struct Job {
    render: Render,
    /// The song the audio goes beside.
    session: PathBuf,
}

/// A track rendered alone, as a bounce renders it — what a bounce writes
/// into the samples folder, and what an auto chop of a clip of notes cuts
/// without writing anything (its pads hold the sound, and the next save
/// writes it to a file of theirs, as a recording's).
pub struct Render {
    /// The track alone, as a freeze renders it — `None` for a frozen track
    /// whose audio is cut as it is.
    song: Option<Song>,
    frozen: Option<Arc<SamplePcm>>,
    span: Span,
    rate: u32,
    tempo: Arc<TempoMap>,
    ranges: Vec<(i64, i64)>,
    purpose: Purpose,
}

impl Job {
    /// Bounce `picked` clips of the track at `index` of `tracks` — all of
    /// them for `None` — at `rate`, into the samples folder of the session
    /// at `session`. Refused in words ([`refusal`]) when it cannot be.
    pub fn new(
        tracks: &[TrackState],
        index: usize,
        picked: Option<&[usize]>,
        maps: (&Arc<TempoMap>, &Arc<ChordMap>),
        rate: u32,
        session: &Path,
    ) -> Result<Self, String> {
        Self::new_for(tracks, index, picked, maps, rate, session, Purpose::Bounce)
    }

    /// [`Self::new`] for `purpose`: a bounce, or a join of recordings.
    pub fn new_for(
        tracks: &[TrackState],
        index: usize,
        picked: Option<&[usize]>,
        maps: (&Arc<TempoMap>, &Arc<ChordMap>),
        rate: u32,
        session: &Path,
        purpose: Purpose,
    ) -> Result<Self, String> {
        Ok(Self { render: Render::new(tracks, index, picked, maps, rate, purpose)?, session: session.to_path_buf() })
    }

    /// The progress line's watch over this job.
    #[must_use]
    pub fn running(&self, progress: Arc<Progress>) -> crate::export::Running {
        self.render.running(progress)
    }

    /// Render, write the file whole, and hand back the clips the new track
    /// plays. Nothing is written unless all of it is.
    pub fn run(self, progress: &Progress) -> Result<Vec<Clip>, String> {
        let verb = self.render.purpose.verb();
        let (pcm, lead) = self.render.audio(progress, &format!("{verb} cancelled \u{00b7} nothing changed"))?;
        // Named as a recording is, and only now, as it is written: a take
        // landing while this rendered has had its pick of the names.
        let dir = sidecar::sidecar_dir(&self.session);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{verb} failed: {e}"))?;
        let target = crate::audio_track::recorder::free_name(&dir);
        sidecar::write_wav(&target, &pcm, Depth::Float32).map_err(|e| format!("{verb} failed: {e}"))?;
        files::note(&target, &pcm);
        let stored = sidecar::stored_path(Some(&self.session), &target);
        Ok(cut(&pcm, &stored, lead, &self.render.ranges, &self.render.tempo))
    }
}

impl Render {
    /// Render `picked` clips of the track at `index` of `tracks` — all of
    /// them for `None` — at `rate`, for `purpose`. Refused in words
    /// ([`refusal`]) when it cannot be.
    pub fn new(
        tracks: &[TrackState],
        index: usize,
        picked: Option<&[usize]>,
        (map, chords): (&Arc<TempoMap>, &Arc<ChordMap>),
        rate: u32,
        purpose: Purpose,
    ) -> Result<Self, String> {
        let track = tracks.get(index).ok_or("no track here")?;
        if let Some(why) = refusal(track, picked, (map, chords), purpose.verb()) {
            return Err(why);
        }
        let mut ranges = ranges(track, picked);
        let end = ranges[ranges.len() - 1].1;
        // A join is one clip, the gaps silence in it.
        if purpose == Purpose::Join {
            ranges = vec![(ranges[0].0, end)];
        }
        // The whole of a frozen track is its frozen audio, as it plays. Some
        // of its clips are rendered: frozen audio holds every clip's sound,
        // the others' tails too.
        let frozen = track
            .frozen
            .as_ref()
            .filter(|_| picked.is_none())
            .and_then(|f| f.audio_for(map, chords).ok())
            .map(Arc::clone);
        let song = frozen.is_none().then(|| {
            let mut alone = crate::freeze::stem(tracks, index, (map, chords));
            // Only the picked clips sound: the rest of the track is not in
            // this bounce.
            if let Some(picked) = picked {
                alone[0].clips = picked.iter().filter_map(|&i| track.clips.get(i).cloned()).collect();
            }
            if purpose != Purpose::Bounce {
                dry(&mut alone);
            }
            Song { tracks: alone, tempo: Arc::clone(map), chords: Arc::clone(chords) }
        });
        // From the top of the song, as frozen audio is and as the song
        // plays: an instrument's free-running LFOs and drift have run
        // since bar 1 by the time its first clip comes, so a render from
        // the clip would print another phase of them than is heard.
        let span = Span { start: 0, end, tail: true };
        Ok(Self { song, frozen, span, rate, tempo: Arc::clone(map), ranges, purpose })
    }

    /// The progress line's watch over this render.
    #[must_use]
    pub fn running(&self, progress: Arc<Progress>) -> crate::export::Running {
        crate::export::Running::new(&self.tempo, self.span, self.rate, progress)
    }

    /// The audio, from the first stretch's start to the last one's ring,
    /// and how many frames of the song before it were left out — or, when
    /// `progress` is cancelled, `cancelled`.
    pub fn audio(&self, progress: &Progress, cancelled: &str) -> Result<(Arc<SamplePcm>, i64), String> {
        Ok(match (&self.frozen, &self.song) {
            (Some(pcm), _) => (Arc::clone(pcm), 0),
            (None, Some(song)) => {
                let whole = crate::freeze::render_alone(song, self.span, self.rate, progress, cancelled)?;
                // The bars before the first clip were rendered only to
                // bring the instrument's clocks to where the song has
                // them there: nothing of them is kept, so they are not
                // written.
                let lead = frames_between(&self.tempo, 0, self.ranges[0].0, whole.sample_rate).max(0);
                // Cut in place — the render is this job's alone — so a long
                // song's bounce never holds its audio twice.
                let mut pcm = Arc::try_unwrap(whole).unwrap_or_else(|shared| (*shared).clone());
                let channels = usize::from(pcm.channels.max(1));
                let from = (lead as usize * channels).min(pcm.data.len());
                pcm.data.drain(..from);
                (Arc::new(pcm), lead)
            }
            (None, None) => return Err("nothing to bounce".into()),
        })
    }
}

/// Below this a frame is silence: the floor the render's own tail stops
/// at, so a clip rings exactly as long as an export would let it.
fn silent() -> f32 {
    10f32.powf(render::TAIL_FLOOR_DB / 20.0)
}

/// `pcm` — a render from the top of the song, its first `lead` frames
/// left out — cut into a clip for each of `ranges`: each from its start
/// to where its sound has rung out after its end — at most
/// [`render::TAIL_CAP_SECONDS`] on — or the next one starts. Every clip
/// plays the one take, from the frame its start is heard at, so clips
/// that meet play on from each other's last frame. Frames are counted from
/// the top, whatever was left out, so each lands on the frame the song
/// plays it at.
#[must_use]
pub fn cut(pcm: &Arc<SamplePcm>, stored: &Path, lead: i64, ranges: &[(i64, i64)], map: &TempoMap) -> Vec<Clip> {
    let rate = pcm.sample_rate;
    let channels = usize::from(pcm.channels.max(1));
    let total = pcm.frames() as i64;
    let frame_of = |tick: i64| (frames_between(map, 0, tick, rate) - lead).clamp(0, total);
    let cap = (render::TAIL_CAP_SECONDS * f64::from(rate)) as i64;
    let floor = silent();
    ranges
        .iter()
        .enumerate()
        .map(|(i, &(start, end))| {
            let music_end = frame_of(end);
            let limit = ranges.get(i + 1).map_or(total, |&(next, _)| frame_of(next)).min(music_end + cap).max(music_end);
            // The last frame that still sounds, between the music's end
            // and the limit: a walk back over at most the cap.
            let rung = (music_end..limit)
                .rev()
                .find(|&f| (0..channels).any(|c| pcm.data[f as usize * channels + c].abs() > floor))
                .map_or(music_end, |f| f + 1);
            let length = tick_after_frames(map, 0, rung + lead, rate).max(end) - start;
            let take = AudioTake { path: stored.to_path_buf(), pcm: Some(Arc::clone(pcm)), skip: frame_of(start) };
            Clip::of_audio(start, length.max(1), AudioClip::of_take(take))
        })
        .collect()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod join_tests;
