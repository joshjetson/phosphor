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
use phosphor_dsp::fx::compressor;
use phosphor_plugin::pad_tap::{PadRange, MAX_PAD_TAPS};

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

/// Why the engine cannot give the strip at `here` its own tap of pad
/// `pad` on `source`, if it cannot: the instrument already renders
/// [`MAX_PAD_TAPS`] other pads for the strips above it, or another strip
/// above it keys a different stretch of keys that overlaps this one.
/// The engine hands out taps in track order, and so does this.
fn tap_refused(nav: &NavState, here: usize, source: usize, pad: PadRange) -> Option<&'static str> {
    // The taps the strips above have taken, as the engine's own set holds
    // them: a fixed array, since a panel asks this every frame.
    let mut taken = [PadRange::note(0); MAX_PAD_TAPS];
    let mut count = 0;
    for track in nav.tracks.iter().take(here) {
        // Only a strip the engine serves takes a tap: one keyed off this
        // source's pad, with a compressor to hear it.
        let Some(other) = track.key_pad.filter(|_| track.key_source == Some(source) && keys_from_chain(track)) else { continue };
        let held = &taken[..count];
        if count < MAX_PAD_TAPS && !held.contains(&other) && !held.iter().any(|t| t.overlaps(other)) {
            taken[count] = other;
            count += 1;
        }
    }
    let held = &taken[..count];
    if held.contains(&pad) {
        return None;
    }
    if held.iter().any(|t| t.overlaps(pad)) {
        return Some(OVERLAPS);
    }
    (count >= MAX_PAD_TAPS).then_some(TOO_MANY)
}

/// Whether a strip's chain listens to its key at all.
fn keys_from_chain(track: &TrackState) -> bool {
    track.fx_chain.iter().any(|fx| fx.fx_type == crate::state::FxType::Compressor)
}

/// Why a pad cannot be picked when another strip's key already covers
/// keys inside it.
pub const OVERLAPS: &str = "overlaps a zone another strip keys off";

/// Why a pad cannot be picked when its instrument renders as many pads
/// on their own as it can.
pub const TOO_MANY: &str = "16 pads of this one already key \u{00b7} pick another";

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
                refused: if frozen { Some(FROZEN_PADS) } else { tap_refused(nav, here, id, range) },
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
            // The engine could not give it a tap: it keys off its own
            // track, and says so rather than naming a pad it is not hearing.
            Some(name) => match tap_refused(nav, here, id, pad) {
                Some(OVERLAPS) => format!("{whole} \u{00b7} {name} \u{00b7} overlaps \u{00b7} own sound"),
                Some(_) => format!("{whole} \u{00b7} {name} \u{00b7} too many pads \u{00b7} own sound"),
                None => format!("{whole} \u{00b7} {name}"),
            },
            // Its tap plays nothing now, so the compressor rests.
            None => format!("{whole} \u{00b7} pad gone \u{00b7} off"),
        },
    }
}

/// Whether the strip at `here` is keyed by another track's signal as the
/// engine runs it — not off, not fallen back to its own sound for a key
/// track deleted, frozen or refused a tap. What the compressor's automatic
/// makeup stands down for (see `phosphor_dsp::fx::compressor::makeup_db_of`),
/// asked here so the panel reads what is heard.
#[must_use]
pub fn keyed_externally(nav: &NavState, here: usize) -> bool {
    let Some(track) = nav.tracks.get(here).filter(|t| keys(t)) else { return false };
    let Some(id) = track.key_source else { return false };
    let Some(source) = nav.tracks.iter().find(|t| t.mixer_id == Some(id)) else { return false };
    !is_frozen(nav, source) && track.key_pad.is_none_or(|pad| !has_pad(source, pad) || tap_refused(nav, here, id, pad).is_none())
}

/// [`keyed_externally`] for the compressor on the open panel: a loop's
/// compressor keys off the loop, never another track.
#[must_use]
pub fn panel_keyed(nav: &NavState) -> bool {
    nav.loop_fx().is_none() && keyed_externally(nav, nav.track_cursor)
}

/// Whether a compressor in `chain` has its makeup on the automatic.
#[must_use]
pub fn has_auto_makeup(chain: &[crate::state::FxInstance]) -> bool {
    chain.iter().any(|fx| fx.fx_type == crate::state::FxType::Compressor && compressor::auto_makeup_on(&fx.params))
}

/// A keyed song saved before the automatic makeup rested while keyed:
/// each compressor's automatic makeup becomes the manual makeup the old
/// rule gave for its threshold and ratio, so the song plays as it was
/// left rather than up to 10 dB quieter. New settings follow the new rule.
pub fn keep_old_keyed_makeup(chain: &mut [crate::state::FxInstance]) {
    for fx in chain.iter_mut().filter(|fx| fx.fx_type == crate::state::FxType::Compressor) {
        if !compressor::auto_makeup_on(&fx.params) {
            continue;
        }
        let old = compressor::makeup_db_of(&fx.params, false) as f32;
        if fx.params.len() > compressor::PARAM_AUTO_MAKEUP.max(compressor::PARAM_MAKEUP_DB) {
            fx.params[compressor::PARAM_AUTO_MAKEUP] = 0.0;
            fx.params[compressor::PARAM_MAKEUP_DB] = old;
        }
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

/// The track whose pad the strip at `here` keys off, when that pad has
/// gone from it: what the watch every frame asks, one pad looked up and
/// nothing built. `None` for every key that is fine.
#[must_use]
pub fn gone_pad(nav: &NavState, here: usize) -> Option<&TrackState> {
    let track = nav.tracks.get(here)?;
    let pad = track.key_pad?;
    let id = track.key_source?;
    let source = nav.tracks.iter().find(|t| t.mixer_id == Some(id))?;
    (!is_frozen(nav, source) && !has_pad(source, pad)).then_some(source)
}

/// What a pad key whose pad has gone from `source` says, once.
#[must_use]
pub fn gone_message(source: &TrackState) -> String {
    format!("sidechain off \u{00b7} its pad on {} is gone \u{00b7} enter picks", source.name)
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

    /// A bass with a compressor, keyed off `pad` of the drums.
    fn keyed(id: usize, pad: PadRange) -> TrackState {
        let mut track = synth(id);
        track.fx_chain = vec![crate::state::FxInstance::new(
            crate::state::FxType::Compressor,
            crate::fx::default_params(crate::state::FxType::Compressor),
        )];
        track.key_source = Some(0);
        track.key_pad = Some(pad);
        track
    }

    /// **No silent fallbacks.** Past sixteen pads of one kit, or on keys
    /// another strip's range already covers, the engine cannot give a
    /// strip its pad: the picker refuses the line and says why, and a key
    /// that lands there anyway says it hears its own track.
    #[test]
    fn a_pad_the_engine_cannot_serve_is_refused_and_said() {
        let mut kit = drums();
        kit.clips = vec![crate::state::Clip::of_notes(
            0,
            1920,
            (36u8..80).map(|n| phosphor_core::clip::NoteSnapshot::new(n, 100, 0, 10)).collect(),
        )];
        let mut tracks = vec![kit];
        for (i, note) in (36u8..52).enumerate() {
            tracks.push(keyed(i + 1, PadRange::note(note)));
        }
        tracks.push(synth(17));
        let mut nav = NavState::new(tracks);
        let choices = choices(&nav, 17);
        let line = |note: u8| choices.iter().find(|c| c.source == Some((0, Some(PadRange::note(note))))).unwrap();
        assert_eq!(line(60).refused, Some(TOO_MANY), "a seventeenth pad was offered");
        assert_eq!(line(40).refused, None, "a pad already tapped was refused");

        nav.tracks[17] = keyed(17, PadRange::note(60));
        assert!(label(&nav, 17).ends_with("too many pads \u{b7} own sound"), "{}", label(&nav, 17));

        // A range above that covers this pad's key.
        nav.tracks[1].key_pad = Some(PadRange::span(58, 62));
        assert!(label(&nav, 17).contains("overlaps"), "{}", label(&nav, 17));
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
        assert!(gone_pad(&nav, 1).is_none());
        nav.tracks[1].key_pad = Some(PadRange::note(5));
        assert_eq!(label(&nav, 1), "Drums \u{00b7} pad gone \u{00b7} off");
        assert!(gone_pad(&nav, 1).is_some());
    }
}
