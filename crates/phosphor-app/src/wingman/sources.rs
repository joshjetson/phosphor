//! Which tracks a wingman can light, and how its choice reads.
//!
//! A source is an instrument track whose notes are pitches: an audio
//! track has no notes, a group or a bus plays other tracks' notes, and a
//! drum kit's keys name sounds. The track the wingman is on lights its
//! own keys already. The choice is kept by the track's identity, not its
//! place, so tracks added or moved above it never re-point it.

use crate::state::TrackState;

use super::Source;

/// Why `candidate` cannot be the source of a wingman on `dest`, in words,
/// or `None` when it can.
#[must_use]
pub fn refusal(dest: &TrackState, candidate: &TrackState) -> Option<&'static str> {
    use crate::state::Unpitched;
    if candidate.mixer_id.is_some() && candidate.mixer_id == dest.mixer_id {
        return Some("wingman can't light its own track");
    }
    if candidate.is_audio() {
        return Some("audio tracks have no notes to light");
    }
    match candidate.unpitched() {
        Some(Unpitched::Group) => Some("a group has no notes \u{00b7} pick one of its tracks"),
        Some(Unpitched::NoNotes) => Some("only instrument tracks have keys to light"),
        Some(Unpitched::Drums | Unpitched::Pads) => Some("drum pads are sounds, not notes"),
        None => None,
    }
}

/// The places of the tracks a wingman on `tracks[dest]` can light, top to
/// bottom.
pub fn choices(tracks: &[TrackState], dest: usize) -> impl Iterator<Item = usize> + '_ {
    let here = tracks.get(dest);
    (0..tracks.len()).filter(move |&i| here.is_some_and(|d| tracks[i].mixer_id.is_some() && refusal(d, &tracks[i]).is_none()))
}

/// The source a new wingman on `tracks[dest]` starts on: the nearest
/// track above with notes in its clips — the chords are usually laid down
/// first, and higher up — then the nearest below, then any it can light.
#[must_use]
pub fn first_choice(tracks: &[TrackState], dest: usize) -> Option<usize> {
    let has_notes = |i: &usize| tracks[*i].clips.iter().any(|c| c.audio.is_none() && !c.notes.is_empty());
    let above = |i: &usize| *i < dest;
    let all: Vec<usize> = choices(tracks, dest).collect();
    all.iter().rev().copied().filter(above).find(has_notes)
        .or_else(|| all.iter().copied().filter(|i| !above(i)).find(has_notes))
        .or_else(|| all.iter().rev().copied().find(above))
        .or_else(|| all.first().copied())
}

/// The source `delta` choices on from `current` — wrapping round the
/// list, and from the first choice when `current` is gone.
#[must_use]
pub fn stepped(tracks: &[TrackState], dest: usize, current: Option<usize>, delta: i32) -> Option<usize> {
    let all: Vec<usize> = choices(tracks, dest).collect();
    if all.is_empty() {
        return None;
    }
    let at = current.and_then(|id| all.iter().position(|&i| tracks[i].mixer_id == Some(id)));
    let Some(at) = at else { return first_choice(tracks, dest) };
    let n = all.len() as i32;
    Some(all[(at as i32 + delta).rem_euclid(n) as usize])
}

/// `tracks[index]` as a wingman's source.
#[must_use]
pub fn source_of(tracks: &[TrackState], index: usize) -> Option<Source> {
    let track = tracks.get(index)?;
    Some(Source { id: track.mixer_id?, name: track.name.clone() })
}

/// The source of `track`'s wingman, when it has one pointed somewhere.
#[must_use]
pub fn of_track(track: &TrackState) -> Option<&Source> {
    wingman_slot(track).and_then(|slot| track.midi_fx[slot].source.as_ref())
}

/// Where `track`'s wingman sits in its MIDI rack, when it has one.
#[must_use]
pub fn wingman_slot(track: &TrackState) -> Option<usize> {
    track.midi_fx.iter().position(|s| s.fx_type == crate::state::MidiFxType::Wingman)
}

/// The live track a source names, by its identity.
#[must_use]
pub fn find(tracks: &[TrackState], source: &Source) -> Option<usize> {
    tracks.iter().position(|t| t.mixer_id == Some(source.id) && !t.is_bus())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Clip, InstrumentType};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::project::TrackKind;

    fn track(name: &str, id: usize, kind: TrackKind, instrument: Option<InstrumentType>, notes: bool) -> TrackState {
        let mut t = TrackState::new(name, id, false, kind, Vec::new());
        t.mixer_id = Some(id);
        t.instrument_type = instrument;
        if notes {
            t.clips = vec![Clip::of_notes(0, 3840, vec![NoteSnapshot::new(60, 100, 0, 960)])];
        }
        t
    }

    fn song() -> Vec<TrackState> {
        vec![
            track("Drums", 0, TrackKind::Instrument, Some(InstrumentType::DrumRack), true),
            track("Chords", 1, TrackKind::Instrument, Some(InstrumentType::Synth), true),
            track("Vox", 2, TrackKind::Audio, None, false),
            track("Bass", 3, TrackKind::Instrument, Some(InstrumentType::Synth), false),
            track("Lead", 4, TrackKind::Instrument, Some(InstrumentType::Synth), true),
        ]
    }

    /// Drums, audio and the track itself are never offered; the chords
    /// above with notes are the first choice; stepping wraps.
    #[test]
    fn the_choices_are_pitched_instruments() {
        let tracks = song();
        assert_eq!(choices(&tracks, 3).collect::<Vec<_>>(), vec![1, 4]);
        assert_eq!(first_choice(&tracks, 3), Some(1));
        assert_eq!(stepped(&tracks, 3, Some(1), 1), Some(4));
        assert_eq!(stepped(&tracks, 3, Some(4), 1), Some(1), "stepping wraps");
        assert_eq!(stepped(&tracks, 3, Some(77), -1), Some(1), "a lost source starts over");
        assert_eq!(refusal(&tracks[3], &tracks[2]), Some("audio tracks have no notes to light"));
        assert_eq!(refusal(&tracks[3], &tracks[0]), Some("drum pads are sounds, not notes"));
        assert_eq!(refusal(&tracks[3], &tracks[3]), Some("wingman can't light its own track"));
    }

    /// With nothing above that has notes, the nearest below that does.
    #[test]
    fn the_first_choice_looks_below_too() {
        let tracks = song();
        assert_eq!(first_choice(&tracks, 1), Some(4));
    }
}
