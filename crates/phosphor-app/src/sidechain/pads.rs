//! The pads a key can name: one sound of a drum kit or a sampler, by the
//! keys it sits on and by the name a player calls it.
//!
//! Only a Drum Rack and a Sampler offer pads; every other instrument offers
//! the whole track, because a synth has no pads to tell apart.

use phosphor_core::project::TrackKind;
use phosphor_dsp::drum_rack::{DrumKit, DrumRole};
use phosphor_plugin::pad_tap::PadRange;

use crate::sampler::{MapMode, SamplerState, PAD_BASE_NOTE};
use crate::state::{elide_right, InstrumentType, TrackState};

/// The widest a pad's name is drawn: a sample's file name can be long.
const PAD_NAME_CHARS: usize = 14;

/// Whether `track`'s instrument has pads to key off one at a time.
#[must_use]
pub fn has_pads(track: &TrackState) -> bool {
    track.kind == TrackKind::Instrument
        && matches!(track.instrument_type, Some(InstrumentType::DrumRack | InstrumentType::Sampler))
}

/// `track`'s pads, in key order, each by the keys it sits on and its
/// name. Empty for an instrument with no pads.
///
/// A sampler, or a Drum Rack playing one of the player's own kits, offers
/// the pads that hold a sound — or its zones, in keys mode. A drum machine
/// offers the sounds the song can reach: the kit's own kick, snare, hats,
/// toms and cymbals, and every other note the track's clips and patterns
/// play.
#[must_use]
pub fn pads(track: &TrackState) -> Vec<(PadRange, String)> {
    if !has_pads(track) {
        return Vec::new();
    }
    if let Some(state) = track.engine_sampler() {
        return sampler_pads(state);
    }
    let Some(kit) = track.drum_kit() else { return Vec::new() };
    (0u8..128).filter(|&n| drum_plays(track, kit, n)).map(|n| (PadRange::note(n), drum_pad_name(kit, n))).collect()
}

/// Whether a drum machine offers `note` as a pad: the kit has a job for
/// it, or the track's clips or patterns play it. Checked one note at a
/// time, the kit first, and stopping at the first that plays it — what a
/// panel drawn every frame asks, without building the whole list.
fn drum_plays(track: &TrackState, kit: DrumKit, note: u8) -> bool {
    DrumRole::ALL.iter().any(|&role| kit.role_note(role) == Some(note))
        || track.clips.iter().any(|clip| clip.notes.iter().any(|n| n.note == note))
        || track.sequencer.as_deref().is_some_and(|sequencer| {
            (0..phosphor_core::pattern::SLOTS).any(|slot| {
                sequencer.pattern_at(slot).lanes.iter().any(|lane| lane.note == note && lane.steps.iter().any(|s| s.on))
            })
        })
}

/// A sampler's pads that hold a sound, or its zones in keys mode.
fn sampler_pads(state: &SamplerState) -> Vec<(PadRange, String)> {
    match state.mode {
        MapMode::Pads => (0..state.pads.len())
            .filter_map(|index| {
                let note = PAD_BASE_NOTE + index as u8;
                let pad = PadRange::note(note);
                sampler_pad_name(state, pad).map(|name| (pad, name))
            })
            .collect(),
        MapMode::Keys => state
            .zones
            .iter()
            .filter_map(|zone| {
                let pad = PadRange::span(PAD_BASE_NOTE + zone.lo as u8, PAD_BASE_NOTE + zone.hi as u8);
                sampler_pad_name(state, pad).map(|name| (pad, name))
            })
            .collect(),
    }
}

/// The name of the sampler's pad, or zone, on exactly `pad`'s keys, when
/// one holds a sound there: its first sample's name, else where it is.
fn sampler_pad_name(state: &SamplerState, pad: PadRange) -> Option<String> {
    let name_of = |layers: &[crate::sampler::LayerState]| layers.first().map(|l| elide_right(&l.name, PAD_NAME_CHARS));
    match state.mode {
        MapMode::Pads => {
            let held = state.pads.get(usize::from(pad.lo.checked_sub(PAD_BASE_NOTE)?)).filter(|p| pad.lo == pad.hi && !p.layers.is_empty())?;
            Some(name_of(&held.layers).unwrap_or_else(|| format!("{} pad", phosphor_midi::note::note_name(pad.lo))))
        }
        MapMode::Keys => {
            let zone = state.zones.iter().find(|z| {
                !z.pad.layers.is_empty() && PadRange::span(PAD_BASE_NOTE + z.lo as u8, PAD_BASE_NOTE + z.hi as u8) == pad
            })?;
            let span = format!("{}-{}", phosphor_midi::note::note_name(pad.lo), phosphor_midi::note::note_name(pad.hi));
            Some(name_of(&zone.pad.layers).map_or_else(|| format!("{span} zone"), |n| format!("{n} {span}")))
        }
    }
}

/// Whether `track` still has pad `pad`: one pad looked up, nothing built.
#[must_use]
pub fn has_pad(track: &TrackState, pad: PadRange) -> bool {
    if !has_pads(track) {
        return false;
    }
    if let Some(state) = track.engine_sampler() {
        return match state.mode {
            MapMode::Pads => {
                pad.lo == pad.hi
                    && pad.lo.checked_sub(PAD_BASE_NOTE).and_then(|i| state.pads.get(usize::from(i))).is_some_and(|p| !p.layers.is_empty())
            }
            MapMode::Keys => state.zones.iter().any(|z| {
                !z.pad.layers.is_empty() && PadRange::span(PAD_BASE_NOTE + z.lo as u8, PAD_BASE_NOTE + z.hi as u8) == pad
            }),
        };
    }
    pad.lo == pad.hi && track.drum_kit().is_some_and(|kit| drum_plays(track, kit, pad.lo))
}

/// A drum machine's sound on `note`, as a player calls it: the kit's own
/// name for it (`snare 12`), else its job (`kick`), else the note.
fn drum_pad_name(kit: DrumKit, note: u8) -> String {
    match kit.sound_name(note) {
        Some((family, Some(number))) => format!("{family} {number}"),
        Some((name, None)) => name.to_string(),
        None => match kit.role_of(note) {
            Some(role) => role.name().to_string(),
            None => format!("{} pad", phosphor_midi::note::note_name(note)),
        },
    }
}

/// The name of pad `pad` on `track` now, or `None` when the track has no
/// such pad any more — emptied, its kit changed, its instrument swapped.
#[must_use]
pub fn pad_name(track: &TrackState, pad: PadRange) -> Option<String> {
    if !has_pad(track, pad) {
        return None;
    }
    match (track.engine_sampler(), track.drum_kit()) {
        (Some(state), _) => sampler_pad_name(state, pad),
        (None, Some(kit)) => Some(drum_pad_name(kit, pad.lo)),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::drums;
    use super::*;

    /// A drum machine offers its own kick and snare by name, on the notes
    /// the kit keeps them on.
    #[test]
    fn a_drum_kit_offers_its_sounds_by_name() {
        let pads = pads(&drums());
        let kick = pads.iter().find(|(r, _)| *r == PadRange::note(36)).expect("the kick is a pad");
        assert_eq!(kick.1, "kick");
        assert!(pads.iter().any(|(r, n)| *r == PadRange::note(38) && n == "snare"));
    }
}
