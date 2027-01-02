//! Where Tune's played notes come from, in the words its panel uses: the
//! `from` row's list, what it reads, and the readout while it plays to
//! notes.
//!
//! The track is the slot's key ([`crate::sidechain`]): named, saved,
//! copied, followed past a delete and undone the way a compressor's
//! sidechain is. The keyboard is the track's own — the keys while the
//! track is the one they reach — so it needs no track named.

use phosphor_dsp::fx::tune::{no_note_of, played_of, NoNote, Played};

use crate::sidechain::{self, Choice, KeyAt};
use crate::state::{NavState, TrackState};

/// Whether a track has notes for Tune to play to: an instrument's.
fn has_notes(track: &TrackState) -> bool {
    track.kind == phosphor_core::project::TrackKind::Instrument
}

/// What the keyboard choice reads on `track`: on an instrument's track the
/// track's own notes come with the keys.
fn keyboard_words(track: &TrackState) -> &'static str {
    if has_notes(track) { "this track \u{00b7} its notes and keys" } else { "keyboard" }
}

/// Whether a Tune on `track` plays to the track's own keys: the keyboard
/// then reaches the track, an audio track's too, while it is selected.
#[must_use]
pub fn plays_to_own_keys(track: &TrackState) -> bool {
    track.fx_chain.iter().any(|fx| fx.fx_type == crate::state::FxType::Tune && played_of(&fx.params) == Played::Keyboard)
}

/// The `from` row's list for the slot at `at`: off, the keyboard, then
/// every other instrument track. The keyboard's line names this track, so
/// the one list serves the picker and `h`/`l` alike.
#[must_use]
pub fn choices(nav: &NavState, at: KeyAt) -> Vec<Choice> {
    let line = |source: Option<usize>, label: String| Choice { source: source.map(|id| (id, None)), label, pad: false, refused: None };
    let Some(here) = nav.tracks.get(at.track) else { return vec![line(None, "off".into())] };
    let mut out = vec![line(None, "off".into()), line(here.mixer_id, keyboard_words(here).into())];
    for track in nav.tracks.iter().filter(|t| has_notes(t) && t.mixer_id.is_some() && t.mixer_id != here.mixer_id) {
        out.push(line(track.mixer_id, track.name.clone()));
    }
    out
}

/// What choosing `source` from [`choices`] sets: where the notes come
/// from, and the key — only a track other than this one is a key.
#[must_use]
pub fn chosen(nav: &NavState, at: KeyAt, source: Option<usize>) -> (Played, Option<usize>) {
    let here = nav.tracks.get(at.track).and_then(|t| t.mixer_id);
    match source {
        None => (Played::Off, None),
        Some(id) if Some(id) == here => (Played::Keyboard, None),
        Some(id) => (Played::Track, Some(id)),
    }
}

/// The line of [`choices`] the slot at `at` runs now.
#[must_use]
pub fn position(nav: &NavState, at: KeyAt, params: &[f32], choices: &[Choice]) -> usize {
    let here = nav.tracks.get(at.track).and_then(|t| t.mixer_id);
    let wanted = match played_of(params) {
        Played::Off => None,
        Played::Keyboard => here,
        Played::Track => sidechain::slot_key(nav, at).and_then(|k| k.source),
    };
    choices.iter().position(|c| c.source.map(|(id, _)| id) == wanted).unwrap_or(0)
}

/// What the `from` row reads: `off`, `keyboard`, the track's name — or
/// `Lead (missing)` for a track deleted.
#[must_use]
pub fn from_words(nav: &NavState, at: KeyAt, params: &[f32]) -> String {
    match played_of(params) {
        Played::Off => "off".into(),
        Played::Keyboard => nav.tracks.get(at.track).map_or("keyboard", keyboard_words).into(),
        Played::Track => sidechain::label(nav, at),
    }
}

/// Whether the track the slot plays to has gone: drawn in red.
#[must_use]
pub fn from_missing(nav: &NavState, at: KeyAt, params: &[f32]) -> bool {
    played_of(params) == Played::Track
        && sidechain::slot_key(nav, at).and_then(|k| k.source).is_none_or(|id| !nav.tracks.iter().any(|t| t.mixer_id == Some(id)))
}

/// The readout while Tune plays to played notes, `held` the pitch classes
/// held now: `from Lead · C E held`, `from Lead · nothing held ·
/// passing` — or, where nothing is held and `no note` says so, what the
/// song gives (`song`, the usual readout). `None` while it follows no
/// notes.
#[must_use]
pub fn readout(nav: &NavState, at: KeyAt, params: &[f32], held: u16, song: &str) -> Option<String> {
    if played_of(params) == Played::Off {
        return None;
    }
    let from = match played_of(params) {
        Played::Track if from_missing(nav, at, params) => {
            return Some(format!("{} \u{00b7} pick a track with enter on from", from_words(nav, at, params)));
        }
        Played::Track => from_words(nav, at, params),
        _ if nav.tracks.get(at.track).is_some_and(has_notes) => "this track".into(),
        _ => "keyboard".into(),
    };
    Some(if held != 0 {
        let names: Vec<&str> = (0..12u8).filter(|c| held & 1 << c != 0).map(phosphor_midi::note::pitch_class_name).collect();
        format!("from {from} \u{00b7} {} held", names.join(" "))
    } else if no_note_of(params) == NoNote::Pass {
        format!("from {from} \u{00b7} nothing held \u{00b7} passing")
    } else {
        format!("from {from} \u{00b7} nothing held \u{00b7} {song}")
    })
}
