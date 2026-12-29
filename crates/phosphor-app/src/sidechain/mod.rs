//! What an effect's sidechain can key off, in the words its panel uses.
//!
//! A key is another track's sound — the whole track — or, on a track whose
//! instrument has pads, one pad's own sound: the kick of a drum kit, one
//! sample of a sampler, one zone of a sampler in keys mode ([`pads`]).
//!
//! Each insert slot that listens to a key has a key of its own ([`slot`]):
//! a strip can duck to the kick in one slot and hear a singer in another.
//! Everything here is asked of one slot, addressed by a [`KeyAt`].
//!
//! A pad is named by the keys it sits on ([`PadRange`]), so renaming a
//! sound never moves a key, and a pad that has been emptied is found to be
//! gone rather than silently keying off nothing.

mod pads;
mod slot;

use phosphor_core::project::TrackKind;
use phosphor_dsp::fx::compressor;
use phosphor_plugin::pad_tap::{PadRange, MAX_PAD_TAPS};

use crate::state::{NavState, TrackState};

pub use pads::{has_pad, has_pads, pad_name, pads};
pub use slot::{delete_question, fit_keys, keys_of, keys_off, put_key, slot_key, sources_of, takes_key, KeyAt, SlotKey};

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

/// Whether `track` plays its frozen audio in place of its instrument.
#[must_use]
pub fn is_frozen(nav: &NavState, track: &TrackState) -> bool {
    track.frozen.as_ref().is_some_and(|f| f.audio_for(&nav.tempo, &nav.chord_map).is_ok())
}

/// The track with mixer id `id`, if it is in the song.
fn track_of(nav: &NavState, id: usize) -> Option<&TrackState> {
    nav.tracks.iter().find(|t| t.mixer_id == Some(id))
}

/// Why the engine cannot give the slot at `at` its own tap of pad `pad`
/// on `source`, if it cannot: the instrument already renders
/// [`MAX_PAD_TAPS`] other pads for the slots before it, or a slot before
/// it keys a different stretch of keys that overlaps this one. The engine
/// hands out taps in track order and, on a track, in slot order, and so
/// does this.
fn tap_refused(nav: &NavState, at: KeyAt, source: usize, pad: PadRange) -> Option<&'static str> {
    // The taps the slots before have taken, as the engine's own set holds
    // them: a fixed array, since a panel asks this every frame.
    let mut taken = [PadRange::note(0); MAX_PAD_TAPS];
    let mut count = 0;
    for (index, track) in nav.tracks.iter().enumerate().take(at.track + 1) {
        // Only a slot the engine serves takes a tap: one keyed off this
        // source's pad, with an effect that listens to it, on a strip that
        // is not frozen — a frozen strip's inserts rest, and key off
        // nothing.
        if index != at.track && is_frozen(nav, track) {
            continue;
        }
        for (slot, key) in keys_of(track) {
            if index == at.track && slot >= at.slot {
                break;
            }
            let Some(other) = key.pad.filter(|_| key.source == Some(source)) else { continue };
            let held = &taken[..count];
            if count < MAX_PAD_TAPS && !held.contains(&other) && !held.iter().any(|t| t.overlaps(other)) {
                taken[count] = other;
                count += 1;
            }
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

/// Why a pad cannot be picked when another slot's key already covers
/// keys inside it.
pub const OVERLAPS: &str = "overlaps a zone another strip keys off";

/// Why a pad cannot be picked when its instrument renders as many pads
/// on their own as it can.
pub const TOO_MANY: &str = "16 pads of this one already key \u{00b7} pick another";

/// Every key the slot at `at` can take, in the order `h`/`l` walks them
/// and the picker lists them: no key, then every other instrument and
/// audio track, each followed by its pads when it has them.
#[must_use]
pub fn choices(nav: &NavState, at: KeyAt) -> Vec<Choice> {
    let mut out = vec![Choice { source: None, label: "off".to_string(), pad: false, refused: None }];
    let here_id = nav.tracks.get(at.track).and_then(|t| t.mixer_id);
    for track in &nav.tracks {
        let Some(id) = track.mixer_id.filter(|id| keys(track) && Some(*id) != here_id) else { continue };
        out.push(Choice { source: Some((id, None)), label: track.name.clone(), pad: false, refused: None });
        let frozen = is_frozen(nav, track);
        for (range, name) in pads(track) {
            out.push(Choice {
                source: Some((id, Some(range))),
                label: name,
                pad: true,
                refused: if frozen { Some(FROZEN_PADS) } else { tap_refused(nav, at, id, range) },
            });
        }
    }
    out
}

/// The key the slot at `at` runs, as its panel reads it: `off`, `Drums`,
/// `Drums · kick` — and what has gone wrong with it, when something has: a
/// key track deleted or frozen, a pad emptied.
#[must_use]
pub fn label(nav: &NavState, at: KeyAt) -> String {
    let Some(key) = nav.tracks.get(at.track).filter(|t| keys(t)).and_then(|_| slot_key(nav, at)) else {
        return "off".to_string();
    };
    let Some(id) = key.source else { return "off".to_string() };
    let Some(source) = track_of(nav, id) else {
        return match &key.source_name {
            Some(name) => format!("{name} (missing)"),
            None => "(missing)".to_string(),
        };
    };
    let whole = &source.name;
    // What the slot does with no key: a compressor hears its own track, a
    // vocoder has no voice and passes its sound on dry.
    // A pad gone keys silence: a compressor rests, a vocoder falls silent.
    let (fallback, gone) = match nav.tracks.get(at.track).and_then(|t| t.fx_chain.get(at.slot)).map(|fx| fx.fx_type) {
        Some(crate::state::FxType::Vocoder) => ("dry", "silent"),
        _ => ("own sound", "off"),
    };
    // A frozen track's own sound is gone into its frozen audio: the engine
    // keys this slot off its own track until it is unfrozen.
    if is_frozen(nav, source) {
        return format!("{} (frozen \u{00b7} {fallback})", source.name);
    }
    match key.pad {
        None => whole.clone(),
        Some(pad) => match pad_name(source, pad) {
            // The engine could not give it a tap: it keys off its own
            // track, and says so rather than naming a pad it is not hearing.
            Some(name) => match tap_refused(nav, at, id, pad) {
                Some(OVERLAPS) => format!("{whole} \u{00b7} {name} \u{00b7} overlaps \u{00b7} {fallback}"),
                Some(_) => format!("{whole} \u{00b7} {name} \u{00b7} too many pads \u{00b7} {fallback}"),
                None => format!("{whole} \u{00b7} {name}"),
            },
            // Its tap plays nothing now, so the compressor rests.
            None => format!("{whole} \u{00b7} pad gone \u{00b7} {gone}"),
        },
    }
}

/// Whether the slot at `at` is keyed by another track's signal as the
/// engine runs it — not off, not fallen back to its own sound for a key
/// track deleted, frozen or refused a tap. What the compressor's automatic
/// makeup stands down for (see `phosphor_dsp::fx::compressor::makeup_db_of`),
/// asked here so the panel reads what is heard.
#[must_use]
pub fn keyed_externally(nav: &NavState, at: KeyAt) -> bool {
    let Some(key) = nav.tracks.get(at.track).filter(|t| keys(t)).and_then(|_| slot_key(nav, at)) else { return false };
    let Some(id) = key.source else { return false };
    let Some(source) = track_of(nav, id) else { return false };
    !is_frozen(nav, source) && key.pad.is_none_or(|pad| !has_pad(source, pad) || tap_refused(nav, at, id, pad).is_none())
}

/// [`keyed_externally`] for the slot on the open panel: a loop's
/// compressor keys off the loop, never another track.
#[must_use]
pub fn panel_keyed(nav: &NavState) -> bool {
    KeyAt::panel(nav).is_some_and(|at| keyed_externally(nav, at))
}

/// Whether a keyed compressor in `chain` has its makeup on the automatic.
#[must_use]
pub fn has_auto_makeup(chain: &[crate::state::FxInstance]) -> bool {
    chain.iter().any(|fx| {
        fx.fx_type == crate::state::FxType::Compressor && fx.key.source.is_some() && compressor::auto_makeup_on(&fx.params)
    })
}

/// A keyed song saved before the automatic makeup rested while keyed:
/// each compressor `keyed` names (by slot) has its automatic makeup become
/// the manual makeup the old rule gave for its threshold and ratio, so the
/// song plays as it was left rather than up to 10 dB quieter. New settings
/// follow the new rule. A compressor that keys off nothing is left alone:
/// the old rule never touched one.
pub fn keep_old_keyed_makeup(chain: &mut [crate::state::FxInstance], keyed: impl Fn(usize) -> bool) {
    for (slot, fx) in chain.iter_mut().enumerate() {
        if fx.fx_type != crate::state::FxType::Compressor || !keyed(slot) || !compressor::auto_makeup_on(&fx.params) {
            continue;
        }
        let old = compressor::makeup_db_of(&fx.params, false) as f32;
        if fx.params.len() > compressor::PARAM_AUTO_MAKEUP.max(compressor::PARAM_MAKEUP_DB) {
            fx.params[compressor::PARAM_AUTO_MAKEUP] = 0.0;
            fx.params[compressor::PARAM_MAKEUP_DB] = old;
        }
    }
}

/// Where the slot's key is in `choices`: the line to start the picker on,
/// and where `h`/`l` steps from. A key that is not in the list — its track
/// or pad gone — is "off".
#[must_use]
pub fn position(nav: &NavState, at: KeyAt, choices: &[Choice]) -> usize {
    let Some(key) = slot_key(nav, at) else { return 0 };
    let Some(id) = key.source else { return 0 };
    choices.iter().position(|c| c.source == Some((id, key.pad))).unwrap_or(0)
}

/// The track whose pad the slot at `at` keys off, when that pad has gone
/// from it: what the watch every frame asks, one pad looked up and nothing
/// built. `None` for every key that is fine.
#[must_use]
pub fn gone_pad(nav: &NavState, at: KeyAt) -> Option<&TrackState> {
    let key = slot_key(nav, at)?;
    let pad = key.pad?;
    let source = track_of(nav, key.source?)?;
    (!is_frozen(nav, source) && !has_pad(source, pad)).then_some(source)
}

/// What a pad key whose pad has gone from `source` says, once.
#[must_use]
pub fn gone_message(source: &TrackState) -> String {
    format!("sidechain off \u{00b7} its pad on {} is gone \u{00b7} enter picks", source.name)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::InstrumentType;

    pub(crate) fn drums() -> TrackState {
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

    fn compressor() -> crate::state::FxInstance {
        crate::state::FxInstance::new(
            crate::state::FxType::Compressor,
            crate::fx::default_params(crate::state::FxType::Compressor),
        )
    }

    /// The first slot of the track at `track`.
    const fn first(track: usize) -> KeyAt {
        KeyAt { track, slot: 0 }
    }

    /// An ordinary synth track is one key: the whole track, no pads.
    #[test]
    fn a_synth_offers_only_the_whole_track() {
        let mut keys = synth(2);
        keys.name = "Keys".into();
        let nav = NavState::new(vec![drums(), synth(1), keys]);
        assert!(pads(&nav.tracks[1]).is_empty());
        let choices = choices(&nav, first(2));
        let bass: Vec<_> = choices.iter().filter(|c| matches!(c.source, Some((1, _)))).collect();
        assert_eq!(bass.len(), 1, "a synth offered more than itself: {bass:?}");
        assert_eq!(bass[0].source, Some((1, None)));
        assert!(choices.iter().any(|c| c.source == Some((0, Some(PadRange::note(36))))), "the kick was not offered");
        assert!(choices.iter().all(|c| !matches!(c.source, Some((2, _)))), "a strip was offered itself");
    }

    /// A bass with a compressor, keyed off `pad` of the drums.
    fn keyed(id: usize, pad: PadRange) -> TrackState {
        let mut track = synth(id);
        let mut comp = compressor();
        comp.key = SlotKey { source: Some(0), pad: Some(pad), source_name: None };
        track.fx_chain = vec![comp];
        track
    }

    /// **No silent fallbacks.** Past sixteen pads of one kit, or on keys
    /// another slot's range already covers, the engine cannot give a slot
    /// its pad: the picker refuses the line and says why, and a key that
    /// lands there anyway says it hears its own track.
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
        let choices = choices(&nav, first(17));
        let line = |note: u8| choices.iter().find(|c| c.source == Some((0, Some(PadRange::note(note))))).unwrap();
        assert_eq!(line(60).refused, Some(TOO_MANY), "a seventeenth pad was offered");
        assert_eq!(line(40).refused, None, "a pad already tapped was refused");

        nav.tracks[17] = keyed(17, PadRange::note(60));
        assert!(label(&nav, first(17)).ends_with("too many pads \u{b7} own sound"), "{}", label(&nav, first(17)));

        // A range above that covers this pad's key.
        nav.tracks[1].fx_chain[0].key.pad = Some(PadRange::span(58, 62));
        assert!(label(&nav, first(17)).contains("overlaps"), "{}", label(&nav, first(17)));
    }

    /// The taps go out in slot order on one strip too: a second
    /// compressor on the same track keyed off a pad the first one's range
    /// covers is refused, and the first is not.
    #[test]
    fn taps_are_handed_out_in_slot_order() {
        let mut nav = NavState::new(vec![drums(), keyed(1, PadRange::span(36, 40))]);
        let mut second = compressor();
        second.key = SlotKey { source: Some(0), pad: Some(PadRange::note(38)), source_name: None };
        nav.tracks[1].fx_chain.push(second);
        assert!(!label(&nav, first(1)).contains("own sound"), "{}", label(&nav, first(1)));
        let at = KeyAt { track: 1, slot: 1 };
        assert!(label(&nav, at).contains("overlaps"), "{}", label(&nav, at));
    }

    /// The label names the track and the pad, and says when the pad has
    /// gone.
    #[test]
    fn the_label_names_the_pad_and_says_when_it_has_gone() {
        let mut nav = NavState::new(vec![drums(), synth(1)]);
        nav.tracks[1].fx_chain = vec![compressor()];
        nav.tracks[1].fx_chain[0].key.source = Some(0);
        assert_eq!(label(&nav, first(1)), "Drums");
        nav.tracks[1].fx_chain[0].key.pad = Some(PadRange::note(36));
        assert_eq!(label(&nav, first(1)), "Drums \u{00b7} kick");
        assert!(gone_pad(&nav, first(1)).is_none());
        nav.tracks[1].fx_chain[0].key.pad = Some(PadRange::note(5));
        assert_eq!(label(&nav, first(1)), "Drums \u{00b7} pad gone \u{00b7} off");
        assert!(gone_pad(&nav, first(1)).is_some());
    }

    /// Each slot reads its own key: a second compressor on the strip with
    /// none of its own is off, whatever the first one keys off.
    #[test]
    fn each_slot_reads_its_own_key() {
        let mut nav = NavState::new(vec![drums(), keyed(1, PadRange::note(36))]);
        nav.tracks[1].fx_chain.push(compressor());
        assert_eq!(label(&nav, first(1)), "Drums \u{00b7} kick");
        assert_eq!(label(&nav, KeyAt { track: 1, slot: 1 }), "off");
        assert!(keyed_externally(&nav, first(1)));
        assert!(!keyed_externally(&nav, KeyAt { track: 1, slot: 1 }));
    }

    /// A pasted chain keeps the keys it can: one that names the strip it
    /// lands on is cleared, and so is every key landing on a strip that
    /// takes none.
    #[test]
    fn a_paste_clears_the_keys_it_cannot_keep() {
        let nav = NavState::new(vec![drums(), keyed(1, PadRange::note(36))]);
        let mut onto_bass = nav.tracks[1].fx_chain.clone();
        assert!(!fit_keys(&mut onto_bass, &nav.tracks[1]), "a key another track gives was cleared");
        assert_eq!(onto_bass[0].key.source, Some(0));
        let mut onto_drums = nav.tracks[1].fx_chain.clone();
        assert!(fit_keys(&mut onto_drums, &nav.tracks[0]), "a key onto its own track was kept");
        assert_eq!(onto_drums[0].key.source, None);
        let mut group = synth(5);
        group.kind = TrackKind::Group;
        let mut onto_group = nav.tracks[1].fx_chain.clone();
        assert!(fit_keys(&mut onto_group, &group), "a key onto a group was kept");
    }
}
