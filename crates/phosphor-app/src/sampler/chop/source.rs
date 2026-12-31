//! What an auto chop is of, from where the player stands: the one answer
//! the effects browser's row, its sentence, the Space menu and Enter all
//! read.
//!
//! The clip is the one under the cursor on the track, or else the one the
//! playhead is in, or else the track's only clip — the browser is opened
//! from the rack, where no clip is under the cursor, and "the clip at the
//! playhead" is what a player looking at the timeline means.

use crate::state::{InstrumentType, NavState, TrackState};

/// Where an auto chop takes its sound from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChopSource {
    /// An audio clip: what it plays, onto a new sampler under its track.
    Audio { track: usize, clip: usize },
    /// A clip of notes, played through its instrument first, onto a new
    /// sampler under its track.
    Notes { track: usize, clip: usize },
    /// A recording picked from the samples folder, onto this sampler.
    File { track: usize },
    /// A recording picked from the samples folder, onto a new sampler
    /// under this track — a Drum Rack's, whose kit is a machine.
    NewSampler { track: usize },
}

/// The clip on track `track` a chop means: the cursor's, the playhead's,
/// or the only one.
#[must_use]
pub fn clip_at_hand(nav: &NavState, track: usize) -> Option<usize> {
    let clips = &nav.tracks.get(track)?.clips;
    if let Some((t, c)) = nav.cursor_clip() {
        if t == track {
            return Some(c);
        }
    }
    nav.clip_at(track, nav.playhead_ticks).or_else(|| (clips.len() == 1).then_some(0))
}

fn is_sampler(track: &TrackState) -> bool {
    track.instrument_type == Some(InstrumentType::Sampler) && track.sampler.is_some()
}

/// What an auto chop on the track under the cursor is of — or why there
/// is nothing to chop there, in words that say what to do.
pub fn source(nav: &NavState) -> Result<ChopSource, String> {
    let index = nav.track_cursor;
    let track = nav.tracks.get(index).ok_or("no track here")?;
    if track.is_bus() || track.is_group() || track.is_master() {
        return Err("auto chop works on a track's clip \u{b7} this strip has none".into());
    }
    if is_sampler(track) {
        return Ok(ChopSource::File { track: index });
    }
    if track.plays_hardware() {
        return Err("an external synth plays outside \u{b7} record it to audio, then chop".into());
    }
    let clip = clip_at_hand(nav, index).and_then(|c| track.clips.get(c).map(|clip| (c, clip)));
    match clip {
        Some((clip, c)) if c.audio.is_some() => Ok(ChopSource::Audio { track: index, clip }),
        Some((clip, c)) if c.sounds() => Ok(ChopSource::Notes { track: index, clip }),
        Some(_) => Err("this clip has nothing that sounds \u{b7} nothing to chop".into()),
        None if track.is_audio() => Err("select an audio clip on this track first".into()),
        None if track.instrument_type == Some(InstrumentType::DrumRack) => Ok(ChopSource::NewSampler { track: index }),
        None => Err("select a clip on this track first".into()),
    }
}

/// What Enter on the browser's auto chop will do, said in full.
#[must_use]
pub fn sentence(nav: &NavState, source: ChopSource) -> String {
    let at = |track: usize, clip: usize| {
        let t = nav.tracks.get(track);
        let name = t.map_or("", |t| t.name.as_str());
        let bar = t.and_then(|t| t.clips.get(clip)).map_or(1, |c| nav.tempo.bar_at(c.start_tick) + 1);
        (name.to_string(), bar)
    };
    match source {
        ChopSource::Audio { track, clip } => {
            let (name, bar) = at(track, clip);
            format!("chops {name}'s clip at bar {bar} onto a new sampler track")
        }
        ChopSource::Notes { track, clip } => {
            let (name, bar) = at(track, clip);
            format!("plays {name}'s clip at bar {bar} through its instrument and chops it onto a new sampler track")
        }
        ChopSource::File { .. } => "picks a recording to chop across this sampler's keys".into(),
        ChopSource::NewSampler { .. } => "picks a recording to chop onto a new sampler track's pads".into(),
    }
}
