//! What a compressor's sidechain can key off, in the words its panel uses.
//!
//! A key is another track's sound — the whole track — or, on a track whose
//! instrument has pads, one pad's own sound: the kick of a drum kit, one
//! sample of a sampler, one zone of a sampler in keys mode. Only a Drum
//! Rack and a Sampler offer pads; every other instrument offers the whole
//! track, because a synth has no pads to tell apart.
//!
//! A pad is named by the keys it sits on ([`PadRange`]), so renaming a
//! sound never moves a key, and a pad that has been emptied is found to be
//! gone rather than silently keying off nothing.

use phosphor_core::project::TrackKind;
use phosphor_dsp::drum_rack::{DrumKit, DrumRole};
use phosphor_plugin::pad_tap::PadRange;

use crate::sampler::{MapMode, SamplerState, PAD_BASE_NOTE};
use crate::state::{elide_right, InstrumentType, NavState, TrackState};

/// The widest a pad's name is drawn: a sample's file name can be long.
const PAD_NAME_CHARS: usize = 14;

/// One line of the source picker: what choosing it keys off, and how it
/// reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The key track's mixer id and the pad, or `None` for no key.
    pub source: Option<(usize, Option<PadRange>)>,
    pub label: String,
    /// A pad, drawn under its track.
    pub pad: bool,
    /// Why it cannot be chosen now, when it cannot.
    pub refused: Option<&'static str>,
}

/// Why a frozen track's pads cannot key: its instrument is resting.
pub const FROZEN_PADS: &str = "frozen \u{00b7} unfreeze it to key off one pad";

/// Whether `track` can be a key at all, and be keyed: an instrument or an
/// audio track, never a group, a return or the master.
#[must_use]
pub fn keys(track: &TrackState) -> bool {
    matches!(track.kind, TrackKind::Instrument | TrackKind::Audio)
}

/// Whether `track`'s instrument has pads to key off one at a time.
#[must_use]
pub fn has_pads(track: &TrackState) -> bool {
    track.kind == TrackKind::Instrument
        && matches!(track.instrument_type, Some(InstrumentType::DrumRack | InstrumentType::Sampler))
}

/// Whether `track` plays its frozen audio in place of its instrument.
#[must_use]
pub fn is_frozen(nav: &NavState, track: &TrackState) -> bool {
    track.frozen.as_ref().is_some_and(|f| f.audio_for(&nav.tempo, &nav.chord_map).is_ok())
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
    let mut notes = [false; 128];
    for role in DrumRole::ALL {
        if let Some(note) = kit.role_note(role) {
            notes[usize::from(note & 0x7F)] = true;
        }
    }
    for clip in &track.clips {
        for note in &clip.notes {
            notes[usize::from(note.note & 0x7F)] = true;
        }
    }
    if let Some(sequencer) = track.sequencer.as_deref() {
        for slot in 0..phosphor_core::pattern::SLOTS {
            for lane in &sequencer.pattern_at(slot).lanes {
                if lane.note < 128 && lane.steps.iter().any(|s| s.on) {
                    notes[usize::from(lane.note)] = true;
                }
            }
        }
    }
    (0u8..128).filter(|&n| notes[usize::from(n)]).map(|n| (PadRange::note(n), drum_pad_name(kit, n))).collect()
}

/// A sampler's pads that hold a sound, or its zones in keys mode.
fn sampler_pads(state: &SamplerState) -> Vec<(PadRange, String)> {
    let name_of = |layers: &[crate::sampler::LayerState]| layers.first().map(|l| elide_right(&l.name, PAD_NAME_CHARS));
    match state.mode {
        MapMode::Pads => state
            .pads
            .iter()
            .enumerate()
            .filter(|(_, pad)| !pad.layers.is_empty())
            .map(|(index, pad)| {
                let note = PAD_BASE_NOTE + index as u8;
                let name = name_of(&pad.layers).unwrap_or_else(|| format!("{} pad", phosphor_midi::note::note_name(note)));
                (PadRange::note(note), name)
            })
            .collect(),
        MapMode::Keys => state
            .zones
            .iter()
            .filter(|zone| !zone.pad.layers.is_empty())
            .map(|zone| {
                let (lo, hi) = (PAD_BASE_NOTE + zone.lo as u8, PAD_BASE_NOTE + zone.hi as u8);
                let span = format!(
                    "{}-{}",
                    phosphor_midi::note::note_name(lo),
                    phosphor_midi::note::note_name(hi)
                );
                let name = name_of(&zone.pad.layers).map_or_else(|| format!("{span} zone"), |n| format!("{n} {span}"));
                (PadRange::span(lo, hi), name)
            })
            .collect(),
    }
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
    pads(track).into_iter().find(|(range, _)| *range == pad).map(|(_, name)| name)
}

/// Every key the strip at `here` can take, in the order `h`/`l` walks them
/// and the picker lists them: no key, then every other instrument and
/// audio track, each followed by its pads when it has them.
#[must_use]
pub fn choices(nav: &NavState, here: usize) -> Vec<Choice> {
    let mut out = vec![Choice { source: None, label: "off".to_string(), pad: false, refused: None }];
    let here_id = nav.tracks.get(here).and_then(|t| t.mixer_id);
    for track in &nav.tracks {
        let Some(id) = track.mixer_id.filter(|id| keys(track) && Some(*id) != here_id) else { continue };
        out.push(Choice { source: Some((id, None)), label: track.name.clone(), pad: false, refused: None });
        let frozen = is_frozen(nav, track);
        for (range, name) in pads(track) {
            out.push(Choice {
                source: Some((id, Some(range))),
                label: name,
                pad: true,
                refused: frozen.then_some(FROZEN_PADS),
            });
        }
    }
    out
}

/// The key the strip at `here` runs, as its panel reads it: `off`,
/// `Drums`, `Drums · kick` — and what has gone wrong with it, when
/// something has: a key track deleted or frozen, a pad emptied.
#[must_use]
pub fn label(nav: &NavState, here: usize) -> String {
    let Some(track) = nav.tracks.get(here).filter(|t| keys(t)) else { return "off".to_string() };
    let Some(id) = track.key_source else { return "off".to_string() };
    let Some(source) = nav.tracks.iter().find(|t| t.mixer_id == Some(id)) else {
        return match &track.key_source_name {
            Some(name) => format!("{name} (missing)"),
            None => "(missing)".to_string(),
        };
    };
    let whole = &source.name;
    // A frozen track's own sound is gone into its frozen audio: the engine
    // keys this strip off its own track until it is unfrozen.
    if is_frozen(nav, source) {
        return format!("{} (frozen \u{00b7} own sound)", source.name);
    }
    match track.key_pad {
        None => whole.clone(),
        Some(pad) => match pad_name(source, pad) {
            Some(name) => format!("{whole} \u{00b7} {name}"),
            // Its tap plays nothing now, so the compressor rests.
            None => format!("{whole} \u{00b7} pad gone \u{00b7} off"),
        },
    }
}

/// Where the strip's key is in `choices`: the line to start the picker
/// on, and where `h`/`l` steps from. A key that is not in the list — its
/// track or pad gone — is "off".
#[must_use]
pub fn position(nav: &NavState, here: usize, choices: &[Choice]) -> usize {
    let Some(track) = nav.tracks.get(here) else { return 0 };
    let Some(id) = track.key_source else { return 0 };
    choices.iter().position(|c| c.source == Some((id, track.key_pad))).unwrap_or(0)
}

/// What a pad key that no longer resolves should say, once: the pad it
/// named has gone from its track. `None` for every key that is fine.
#[must_use]
pub fn gone_pad(nav: &NavState, here: usize) -> Option<String> {
    let track = nav.tracks.get(here)?;
    let pad = track.key_pad?;
    let id = track.key_source?;
    let source = nav.tracks.iter().find(|t| t.mixer_id == Some(id))?;
    if is_frozen(nav, source) || pad_name(source, pad).is_some() {
        return None;
    }
    Some(format!("sidechain off \u{00b7} its pad on {} is gone \u{00b7} enter picks", source.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drums() -> TrackState {
        let mut track = TrackState::new("Drums", 0, false, TrackKind::Instrument, Vec::new());
        track.mixer_id = Some(0);
        track.instrument_type = Some(InstrumentType::DrumRack);
        track.synth_params = crate::preset::defaults(InstrumentType::DrumRack);
        track
    }

    fn synth(id: usize) -> TrackState {
        let mut track = TrackState::new("Bass", 1, false, TrackKind::Instrument, Vec::new());
        track.mixer_id = Some(id);
        track.instrument_type = Some(InstrumentType::Synth);
        track.synth_params = crate::preset::defaults(InstrumentType::Synth);
        track
    }

    /// A drum machine offers its own kick and snare by name, on the notes
    /// the kit keeps them on.
    #[test]
    fn a_drum_kit_offers_its_sounds_by_name() {
        let pads = pads(&drums());
        let kick = pads.iter().find(|(r, _)| *r == PadRange::note(36)).expect("the kick is a pad");
        assert_eq!(kick.1, "kick");
        assert!(pads.iter().any(|(r, n)| *r == PadRange::note(38) && n == "snare"));
    }

    /// An ordinary synth track is one key: the whole track, no pads.
    #[test]
    fn a_synth_offers_only_the_whole_track() {
        let mut keys = synth(2);
        keys.name = "Keys".into();
        let nav = NavState::new(vec![drums(), synth(1), keys]);
        assert!(pads(&nav.tracks[1]).is_empty());
        let choices = choices(&nav, 2);
        let bass: Vec<_> = choices.iter().filter(|c| matches!(c.source, Some((1, _)))).collect();
        assert_eq!(bass.len(), 1, "a synth offered more than itself: {bass:?}");
        assert_eq!(bass[0].source, Some((1, None)));
        assert!(choices.iter().any(|c| c.source == Some((0, Some(PadRange::note(36))))), "the kick was not offered");
        assert!(choices.iter().all(|c| !matches!(c.source, Some((2, _)))), "a strip was offered itself");
    }

    /// The label names the track and the pad, and says when the pad has
    /// gone.
    #[test]
    fn the_label_names_the_pad_and_says_when_it_has_gone() {
        let mut nav = NavState::new(vec![drums(), synth(1)]);
        nav.tracks[1].key_source = Some(0);
        assert_eq!(label(&nav, 1), "Drums");
        nav.tracks[1].key_pad = Some(PadRange::note(36));
        assert_eq!(label(&nav, 1), "Drums \u{00b7} kick");
        assert_eq!(gone_pad(&nav, 1), None);
        nav.tracks[1].key_pad = Some(PadRange::note(5));
        assert_eq!(label(&nav, 1), "Drums \u{00b7} pad gone \u{00b7} off");
        assert!(gone_pad(&nav, 1).is_some());
    }
}
