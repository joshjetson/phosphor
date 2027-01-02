//! Session save/load — .phos file format.
//!
//! Serializes the full project state to a human-readable JSON file.
//! Writes go through [`crate::safe_file`], so a file is whole or untouched.

use std::borrow::Cow;
use std::path::Path;
use serde::{Serialize, Deserialize};
use anyhow::Result;

use crate::state::{FxInstance, GridResolution, InstrumentType, NavState, TrackState};
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;

pub mod channel_eq;
mod groups;
pub mod keys;
pub mod returns;
mod tempo;
pub use channel_eq::SessionEq;
pub use groups::SessionGroup;
pub use returns::{SessionReturn, SessionSends};
pub use tempo::{SessionSection, SessionSignature, SessionTempo, SessionTempoMap};

// ── Session file format ──

/// Current `.phos` format version.
///
/// * **1** — every synth parameter stored as the normalised `f32` the panel
///   holds, selectors included.
/// * **2** — selectors additionally stored by the position they pick, in
///   [`SessionTrack::discrete`]. A fraction only names a patch as long as the
///   bank is the size it was when the fraction was written, and two banks have
///   since changed size; see [`crate::discrete`]. Version 1 files still load —
///   see `do_load` — but their selectors are only right if nothing has been
///   added to the bank since.
pub const FORMAT_VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
pub struct SessionFile {
    pub version: u32,
    pub transport: SessionTransport,
    pub tracks: Vec<SessionTrack>,
    /// The send buses and the master: their insert chains and return levels.
    ///
    /// Absent — not null — whenever all three are empty and both returns sit
    /// at unity, which is every session written before the insert layer
    /// existed and every session that has not used one since. That is what
    /// makes this addition invisible to `session_digest`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buses: Option<SessionBuses>,
    /// How this song was last exported, so the next export is Space B
    /// Enter. Absent while the settings are the defaults — every session
    /// written before export existed, and every one never exported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export: Option<crate::export::ExportSettings>,
    /// The chord track, each chord by name. Absent when the song has none,
    /// which is every session written before the chord track existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chords: Vec<crate::chords::SessionChord>,
    /// The song's key. Absent when it has none, which is every session
    /// written before the key existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<crate::chords::SessionKey>,
    /// The groups, each naming a run of the tracks above. Absent when there
    /// are none — every session written before groups existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<SessionGroup>,
    /// The playground's circles and settings. Absent when it was never
    /// used — every session written before it existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playground: Option<crate::playground::session::SessionPlayground>,
}

#[derive(Serialize, Deserialize)]
pub struct SessionTransport {
    pub tempo_bpm: f64,
    pub loop_enabled: bool,
    /// Legacy whole-bar markers, in bars of 4/4 — the only bars there were
    /// when they were the format. Still written, in those same 4/4 bars,
    /// for older builds that read nothing else; still read so old sessions
    /// load. Never authoritative when the tick fields are present.
    pub loop_start_bar: u32,
    pub loop_end_bar: u32,
    /// The markers in ticks — the form every save writes now, and the
    /// one that can sit inside a bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_start_ticks: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_end_ticks: Option<i64>,
    pub metronome: bool,
    /// Bars of count-in before recording. Absent in files written before
    /// the count-in existed, which is the same as off.
    #[serde(default)]
    pub count_in_bars: u32,
    /// Record quantize: 0 off, 1 = 1/32, 2 = 1/16, 3 = 1/8. Absent in
    /// older files, which is off.
    #[serde(default)]
    pub record_quantize: u8,
    /// Whether R clears the loop range before recording (re-record) rather
    /// than layering onto it (overdub, the default and the absent value).
    #[serde(default)]
    pub record_replace: bool,
    /// The punch: the bars of pre-roll R plays before the brace, absent
    /// when the punch is off — which is every song written before it, so
    /// those load and save byte for byte as they did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punch: Option<u8>,
    /// Clips on the lanes move freely, off the grid and the magnet (`#`).
    /// Absent — on, the default — in every song that snaps, which is every
    /// song written before the switch existed, so those load and save byte
    /// for byte as they did.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub snap_off: bool,
    /// The grid clips snap to on the lanes, by its words ("1/8T"). Absent
    /// on auto, which is every song written before it could be chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane_grid: Option<String>,
    /// The tempo changes and signatures. Absent — not null — on a song of
    /// one tempo in 4/4, which is every session written before the map
    /// existed, so those load and save byte for byte as they did; the
    /// song's tempo is `tempo_bpm` either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo_map: Option<SessionTempoMap>,
    /// The rate the song was last played at: what the export panel calls
    /// "the song's" rate. Saved so that `phosphor --export`, with no
    /// device to ask, renders the very file the panel would. Absent at
    /// 48 kHz, which is also what a song saved before it existed means —
    /// so those load and save byte for byte as they did.
    #[serde(default = "default_rate", skip_serializing_if = "is_default_rate")]
    pub sample_rate: u32,
}

/// The rate a song plays at when nothing says otherwise.
pub const DEFAULT_RATE: u32 = 48_000;

fn default_rate() -> u32 {
    DEFAULT_RATE
}

fn is_default_rate(rate: &u32) -> bool {
    *rate == DEFAULT_RATE
}

/// A new song's transport, as the application starts with one: 120 BPM in
/// 4/4, the brace on bars 1 to 5 and off, no click, no count-in, overdub
/// and no record quantize. What a song opened from a MIDI file starts from.
impl Default for SessionTransport {
    fn default() -> Self {
        Self {
            tempo_bpm: 120.0,
            loop_enabled: false,
            loop_start_bar: 1,
            loop_end_bar: 5,
            loop_start_ticks: None,
            loop_end_ticks: None,
            metronome: false,
            count_in_bars: 0,
            record_quantize: 0,
            record_replace: false,
            punch: None,
            snap_off: false,
            lane_grid: None,
            tempo_map: None,
            sample_rate: DEFAULT_RATE,
        }
    }
}

impl SessionTransport {
    /// The song's tempo map. See [`SessionTempoMap::to_map`].
    #[must_use]
    pub fn tempo_map(&self) -> TempoMap {
        SessionTempoMap::to_map(self.tempo_map.as_ref(), self.tempo_bpm)
    }

    /// The loop brace, in ticks. A session from before the brace went
    /// tick-native stored whole bars, counted from one.
    #[must_use]
    pub fn loop_ticks(&self) -> (i64, i64) {
        match (self.loop_start_ticks, self.loop_end_ticks) {
            (Some(start), Some(end)) => (start, end),
            _ => {
                let bar = Transport::PPQ * 4;
                (
                    (i64::from(self.loop_start_bar) - 1) * bar,
                    (i64::from(self.loop_end_bar) - 1) * bar,
                )
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct SessionTrack {
    pub name: String,
    pub instrument_type: String,
    pub synth_params: Vec<f32>,
    /// Where every selector on this panel was pointing, by position rather
    /// than by knob fraction. Absent in version 1 files.
    #[serde(default)]
    pub discrete: Vec<SessionSelector>,
    pub muted: bool,
    pub soloed: bool,
    pub armed: bool,
    pub volume: f32,
    pub color_index: usize,
    pub clips: Vec<SessionClip>,
    /// The step sequencer on this track, when it has one.
    ///
    /// Absent — not null — on every track that is not one, so a session with
    /// no sequencer in it is byte for byte the file it was before sequencers
    /// existed. That is what `session_digest` is run against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequencer: Option<crate::sequencer::SessionSequencer>,
    /// The sampler's pads, when this track's instrument is one. Absent on
    /// every other track, and only paths and settings — PCM never enters
    /// the JSON. See [`crate::sampler::session`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampler: Option<crate::sampler::session::SessionSampler>,
    /// The player's own drum kit a Drum Rack is playing, carried whole: the
    /// session keeps its own copy, so a kit edited or deleted later leaves
    /// this song as it was. Absent on every track not playing one, which is
    /// every track in every session written before kits existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<crate::kits::SessionKit>,
    /// The user preset the panel was loaded from or saved as, by name — a
    /// label, not the sound: the panel above is the sound, so a preset
    /// edited or deleted later leaves this song as it was. Absent on every
    /// track on a factory patch, which is every track of every session
    /// written before it existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// A wavetable synth's drawn LFO curves. Absent until one is drawn,
    /// which is every track of every session written before they existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lfo_curves: Option<crate::wavetable::saved::SavedCurves>,
    /// A wavetable synth's own tables, by name and id; their files are in
    /// the song's folder. Absent until one is imported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_tables: Vec<crate::wavetable::saved::SavedTable>,
    /// This track's insert chain, in order. Each effect by name, so that a
    /// build which reorders its menu — or gains an effect between it and the
    /// one that wrote the file — still loads the right thing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<SessionFx>,
    /// The pre-instrument MIDI effects, same shape as the audio chain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub midi_fx: Vec<SessionFx>,
    /// Pan position, −1..=1. Absent at centre, which is where every track
    /// written before pan existed sits.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pan: f32,
    /// Send levels as linear gains. Absent when closed, which is the default.
    ///
    /// Linear rather than decibels because a closed send is −inf dB and JSON
    /// has no infinity: `serde_json` writes it as `null`, and a level that
    /// round-trips into a different type is a bug waiting for the first
    /// player who closes a send and saves.
    ///
    /// `send_a` and `send_b` are how a song from before returns could be
    /// added kept its two; a newer one writes every open send in `sends`
    /// instead, `[slot, gain]` each, and leaves these out.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub send_a: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub send_b: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sends: SessionSends,
    /// Which track this one's sidechain keys off, as a position in this
    /// file's own track list.
    ///
    /// Identity, not a runtime id: the mixer's ids are handed out as tracks
    /// are created and mean nothing between one session and the next, whereas
    /// a position in the file is exactly as stable as the file is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_track: Option<usize>,
    /// The pad of the key track's drum kit or sampler the key is, as the
    /// lowest and highest key it covers — `[36, 36]` for a kick on C1.
    /// Absent for the whole track, which is every key a session written
    /// before pad keys has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_pad: Option<[u8; 2]>,
    /// Which track this one's wingman lights, as a position in this file's
    /// own track list, for the reason `key_track` gives. Absent with no
    /// wingman, or one not pointed anywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wingman_track: Option<usize>,
    /// Written on a keyed track whose compressor's automatic makeup rests
    /// while another track is the key — the rule since it stopped boosting
    /// a ducker by up to 10 dB. Absent on every keyed song saved before
    /// that: on loading one, an automatic makeup becomes the manual makeup
    /// the old rule gave, so the song sounds as it was left. See
    /// [`crate::sidechain::keep_old_keyed_makeup`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub keyed_makeup_rests: bool,
    /// The plugin this track's `instrument_type: "plugin"` is, and its saved
    /// state. Absent on every other track — see [`crate::plugins::session`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<crate::plugins::session::SessionPlugin>,
    /// The track's frozen audio, relative to the session's folder. Absent
    /// on every track not frozen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen: Option<String>,
    /// The tempos and signatures the frozen audio was rendered through,
    /// when they are not the song's — so audio gone out of date stays out
    /// of date across a save and plays live. Absent when they are the
    /// song's, and on every track not frozen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen_map: Option<SessionTempoMap>,
    /// The chords the frozen audio was rendered through, when the track
    /// hears the chord track and they are not the song's — so audio a
    /// chord change made out of date stays out of date across a save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen_chords: Option<Vec<crate::chords::SessionChord>>,
    /// The key those chords stood on, beside them when they were saved and
    /// there was one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen_key: Option<crate::chords::SessionKey>,
    /// What the frozen audio's sidechain keys sounded like when it was
    /// rendered, as `freeze::keys` prints them — so a key track edited
    /// since leaves the audio out of date across a save. Absent on a track
    /// keyed off nothing, and on every track not frozen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen_keys: Option<u64>,
    /// An audio track's input, as `InputChoice::to_u8`. Absent at input 1,
    /// which is every other track.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub input: u8,
    /// The one app an audio track records of the computer's sound. Absent
    /// for all computer audio, which is every track written before the
    /// computer could be recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer_app: Option<phosphor_core::computer_audio::AppInfo>,
    /// Whether an audio track monitors its input. Absent when it does,
    /// which is every other track.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub monitor: bool,
    /// How the track follows the chord track, as `Follow::to_u8`. Absent
    /// when off, which is every track written before following existed.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub follow: u8,
    /// The LFOs on the track's controls. Absent when it has none, which
    /// is every track written before LFOs existed. See
    /// [`crate::lfo::session`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lfos: Vec<crate::lfo::session::SessionLfo>,
    /// The automation lanes on the track's controls. Absent when it has
    /// none, which is every track written before they existed. See
    /// [`crate::envelope::session`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automation: Vec<crate::envelope::session::SessionLane>,
    /// The channel EQ. Absent while flat, which is every track written
    /// before it existed. See [`channel_eq`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq: Option<SessionEq>,
    /// Where an external synth's notes go out. Absent on every other
    /// track, which is every track written before they existed. See
    /// [`crate::midi_out`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<crate::midi_out::External>,
    /// A Dream Synth's patch, the song's own copy. Absent on every other
    /// track, which is every track written before it existed. See
    /// [`crate::dream`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dream: Option<crate::dream::snapshot::DreamTrack>,
}

fn yes() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` shape
fn is_true(v: &bool) -> bool {
    *v
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// One effect in a saved chain.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct SessionFx {
    /// The effect's stable name — see [`FxType::key`]. A name this build does
    /// not know keeps its slot, passing audio through untouched, and is
    /// written back as it was read.
    pub kind: String,
    /// Absent unless the slot is bypassed, which is the exception.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bypass: bool,
    /// The effect's controls in its own units, in the order it declares them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<f32>,
    /// A chord device's user progression, resolved. Stored in the same
    /// dual-read form the library uses, so learned voicings travel too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chords: Vec<crate::progressions::StoredChord>,
    /// The loaded progression's display name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chords_name: String,
    /// The plugin a `kind: "plugin"` slot holds, and its saved state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<crate::plugins::session::SessionPlugin>,
    /// Which track this slot's sidechain keys off, as a position in this
    /// file's own track list, for the reason [`SessionTrack::key_track`]
    /// gives. Absent with no key — and on every slot of a song saved while
    /// a track had one key for all its slots, which is read from there.
    /// See [`keys`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_track: Option<usize>,
    /// The pad of that track the key is, `[lo, hi]`, as
    /// [`SessionTrack::key_pad`] spells it. Absent for the whole track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_pad: Option<[u8; 2]>,
    /// The preset the slot was last loaded from, by name — a factory one
    /// or the player's. Absent on a slot never given one, which is every
    /// slot of a song saved before presets were, so those files are as
    /// they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<crate::sound_ref::SoundRef>,
}

/// The send buses and the master.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct SessionBuses {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub send_a: Vec<SessionFx>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub send_b: Vec<SessionFx>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub master: Vec<SessionFx>,
    /// Return level of each bus into the master, as a linear gain.
    #[serde(default = "unity", skip_serializing_if = "is_unity")]
    pub return_a: f32,
    #[serde(default = "unity", skip_serializing_if = "is_unity")]
    pub return_b: f32,
    /// The master fader, as a linear gain. Absent at unity, which is where
    /// every session written before the master fader was heard opens.
    #[serde(default = "unity", skip_serializing_if = "is_unity")]
    pub master_level: f32,
    /// Whether each strip is muted. Saved so that opening a song sets them,
    /// rather than leaving the last song's muted master silencing this one.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mute_a: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub mute_b: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub master_muted: bool,
    /// Every return, by its slot, in the order they stand. Written by every
    /// song since returns could be added — the legacy `send_a`/`send_b`
    /// fields above are then left out — and absent from one before, whose
    /// two returns those fields are. See [`returns`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<Vec<SessionReturn>>,
}

fn unity() -> f32 {
    1.0
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` shape
fn is_unity(v: &f32) -> bool {
    *v == 1.0
}

/// A number that is zero writes nothing. Shared with the sampler's own
/// session module, for [`is_false`]'s reason.
#[allow(clippy::trivially_copy_pass_by_ref)]
pub(crate) fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// A switch that is off writes nothing. Shared with the sampler's own
/// session module, because "absent means off" has to mean the same thing in
/// every block of the file.
#[allow(clippy::trivially_copy_pass_by_ref)]
pub(crate) fn is_false(v: &bool) -> bool {
    !*v
}

/// A chain as it is written to disk.
#[must_use]
pub fn chain_to_session(chain: &[FxInstance]) -> Vec<SessionFx> {
    chain
        .iter()
        .map(|slot| SessionFx {
            kind: slot.fx_type.key().into_owned(),
            bypass: slot.bypass,
            params: slot.params.clone(),
            chords: Vec::new(),
            chords_name: String::new(),
            plugin: slot.fx_type.plugin().and_then(|id| {
                crate::plugins::session::SessionPlugin::from_slot(id, slot.plugin.as_ref())
            }),
            // A key names a track by its place in the file, which only the
            // track writer knows: see [`keys::write`].
            key_track: None,
            key_pad: None,
            preset: slot.preset.clone(),
        })
        .collect()
}

/// A chain as it comes back.
///
/// Nothing is dropped. A slot naming an effect this build does not have —
/// or a plugin that is not installed — keeps its place and its settings and
/// passes audio through untouched, so saving the song again writes it back.
/// The count of those comes back so the caller can say so rather than
/// leaving the player to wonder why the reverb is quiet.
#[must_use]
pub fn chain_from_session(stored: &[SessionFx]) -> (Vec<FxInstance>, usize) {
    let mut unknown = 0;
    let chain = stored
        .iter()
        .map(|slot| {
            let (fx_type, plugin) = crate::plugins::session::effect_from(&slot.kind, slot.plugin.as_ref());
            if plugin.is_none() && fx_type.plugin().is_some() {
                unknown += 1;
            }
            FxInstance {
                fx_type,
                bypass: slot.bypass,
                params: slot.params.clone(),
                // Attached when the chain reaches the audio thread, which is
                // where the effect that owns the meter is actually built.
                gr: None,
                bands: None,
                pitch: None,
                plugin,
                // Set once every track it can name exists: see
                // [`crate::session_load::resolve_keys`].
                key: crate::sidechain::SlotKey::default(),
                preset: slot.preset.clone(),
            }
        })
        .collect();
    (chain, unknown)
}

/// The MIDI rack as it is stored, and as it comes back. The same
/// name-plus-params shape the audio chain uses, and the same rule for a
/// name this build does not know: the slot is dropped, the session opens.
#[must_use]
pub fn midi_fx_to_session(rack: &[crate::state::MidiFxInstance]) -> Vec<SessionFx> {
    rack.iter()
        .map(|slot| SessionFx {
            kind: slot.fx_type.key().to_string(),
            bypass: slot.bypass,
            params: slot.params.clone(),
            chords: slot
                .custom_chords
                .iter()
                .map(crate::progressions::StoredChord::from_wire)
                .collect(),
            chords_name: slot.custom_name.clone(),
            ..SessionFx::default()
        })
        .collect()
}

#[must_use]
pub fn midi_fx_from_session(stored: &[SessionFx]) -> (Vec<crate::state::MidiFxInstance>, usize) {
    let mut rack = Vec::new();
    let mut dropped = 0;
    for slot in stored {
        let Some(fx_type) = crate::state::MidiFxType::from_key(&slot.kind) else {
            dropped += 1;
            continue;
        };
        let mut params = slot.params.clone();
        if fx_type == crate::state::MidiFxType::Tonnetz {
            phosphor_core::midi_fx::tonnetz::complete_saved(&mut params);
        }
        rack.push(crate::state::MidiFxInstance {
            fx_type,
            bypass: slot.bypass,
            params,
            custom_chords: slot
                .chords
                .iter()
                .map(crate::progressions::StoredChord::to_wire)
                .collect(),
            custom_name: slot.chords_name.clone(),
            // A track, named by its place in the file: resolved once every
            // track exists (see [`SessionTrack::wingman_track`]).
            source: None,
        });
    }
    // In the chain's own order, whatever order a file holds: the audio
    // thread's rack numbers its devices as this one does only while the
    // wingman, which it never holds, stands last.
    rack.sort_by_key(|slot| crate::state::MidiFxType::ALL.iter().position(|&t| t == slot.fx_type));
    (rack, dropped)
}

/// One discrete control, stored by what it selects.
///
/// The knob fraction is still in `synth_params` — this is the authority when
/// both are present, and the fraction is what a version 1 file has to fall
/// back on.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionSelector {
    /// Index into `synth_params`.
    pub param: usize,
    /// Which position of that control, counting from zero.
    pub index: usize,
}

#[derive(Serialize, Deserialize)]
pub struct SessionClip {
    pub start_tick: i64,
    pub length_ticks: i64,
    pub notes: Vec<SessionNote>,
    /// Recorded performance controllers as `(tick, status, data1, data2)`,
    /// ticks from the clip's start. Absent — not an empty list — for every
    /// clip that has none, which is every clip written before controllers
    /// were recorded at all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<(i64, u8, u8, u8)>,
    /// The recorded takes, on an audio track's clip. Absent on every clip
    /// of notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<crate::audio_track::session::SessionAudio>,
    /// How much of the clip's start repeats across it, when it loops.
    /// Absent on every clip that does not, which is every clip written
    /// before clips could loop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_ticks: Option<i64>,
    /// Notes a shrink or a loop hides, in ticks from the clip's start, so
    /// that stretching the clip or ending its loop after a reopen gives
    /// them back as it would have before. Absent on every clip hiding
    /// nothing, which is every clip written before they were kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<SessionNote>,
    /// The group of linked copies the clip is one of. Absent on every clip
    /// of its own, which is every clip written before clips could link;
    /// each copy still holds its whole music, so a build without links
    /// opens them as clips of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<u32>,
    /// The swing and push the clip plays with. Absent on every clip that
    /// plays straight, which is every clip written before clips had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groove: Option<SessionGroove>,
    /// The pattern text the clip's notes were made from, on a pattern clip.
    /// Absent on every other clip, which is every clip written before
    /// pattern clips; the notes are written as well, so a build without
    /// patterns plays the clip as the notes it made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
}

/// A clip's groove as the file holds it: the swing, its grid in ticks and
/// the push in ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionGroove {
    pub swing: u8,
    pub step: i64,
    /// The push in milliseconds, late above zero.
    #[serde(default, skip_serializing_if = "no_push")]
    pub push_ms: i16,
    /// The push as ticks, as a build before the milliseconds wrote it.
    /// Still read — at 120 bpm, the tempo it was set at in every song made
    /// then — and never written.
    #[serde(default, skip_serializing)]
    pub shift: i32,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn no_push(v: &i16) -> bool {
    *v == 0
}

impl SessionGroove {
    #[must_use]
    pub fn of(g: &phosphor_core::groove::Groove) -> Option<Self> {
        (!g.is_off()).then_some(Self { swing: g.swing, step: g.step, push_ms: g.push_ms, shift: 0 })
    }

    /// The groove, when it is one this build could have written: a swing
    /// in range on a sixteenth or an eighth, a push inside the limit.
    #[must_use]
    pub fn to_groove(&self) -> Option<phosphor_core::groove::Groove> {
        use phosphor_core::groove::{Groove, MAX_SWING, MIN_SWING};
        use crate::state::groove::{MAX_PUSH_MS, SWING_GRIDS};
        let ticks_ms = (f64::from(self.shift) * 60_000.0 / (120.0 * phosphor_core::transport::Transport::PPQ as f64)).round() as i16;
        let push_ms = if self.push_ms != 0 { self.push_ms } else { ticks_ms };
        let on_grid = SWING_GRIDS.iter().any(|(_, t)| *t == self.step);
        (on_grid && push_ms.abs() <= MAX_PUSH_MS && (MIN_SWING..=MAX_SWING).contains(&self.swing))
            .then_some(Groove { swing: self.swing, step: self.step, push_ms })
            .filter(|g| !g.is_off())
    }
}

#[derive(Serialize, Deserialize)]
pub struct SessionNote {
    pub note: u8,
    pub velocity: u8,
    /// Ticks from the clip's start — the format every save writes now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_tick: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ticks: Option<i64>,
    /// The old fractional position. Never written any more; still read, so
    /// every session saved before the tick format loads exactly as it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_frac: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_frac: Option<f64>,
    /// Default keeps sessions saved before the flag existed loading clean.
    #[serde(default)]
    pub muted: bool,
    /// The percent chance the note plays. Written only when it is less than
    /// 100, so a song that leaves nothing to chance saves as it always did.
    #[serde(default = "crate::chance::always", skip_serializing_if = "crate::chance::is_always")]
    pub chance: u8,
    /// The key's own pressure as `(ticks from the note's start, value)`.
    /// Absent on every note never pressed, which is every note written
    /// before poly pressure was kept, so those save as they always did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pressure: Vec<(i64, u8)>,
    /// Where the note was played, as `[start, end]` ticks from where it
    /// is: what quantize works from. Absent on every note quantize never
    /// moved, which is every note written before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played: Option<[i32; 2]>,
}

// ── InstrumentType <-> String conversion ──

/// The stable on-disk spelling of an instrument type.
///
/// One source of truth: sessions store it per track, and the preset banks are
/// named after it, so a rename here has to move both together rather than
/// leaving one format reading files the other cannot write.
pub fn instrument_key(t: InstrumentType) -> Cow<'static, str> {
    Cow::Borrowed(match t {
        // `plugin` for an installed one, whose own block names it; an
        // unknown name as it was read.
        InstrumentType::Plugin(id) => return Cow::Owned(crate::plugins::session::foreign_key(id)),
        InstrumentType::Synth => "synth",
        InstrumentType::DrumRack => "drums",
        InstrumentType::DX7 => "dx7",
        InstrumentType::Jupiter8 => "jupiter8",
        InstrumentType::Odyssey => "odyssey",
        InstrumentType::Juno60 => "juno60",
        InstrumentType::Juno106 => "juno106",
        InstrumentType::Rhodes => "rhodes",
        InstrumentType::Sampler => "sampler",
        InstrumentType::LittlePhatty => "phatty",
        InstrumentType::Prophet6 => "prophet6",
        InstrumentType::Teo5 => "teo5",
        InstrumentType::B3 => "b3",
        InstrumentType::Cs80 => "cs80",
        InstrumentType::Wavetable => "wavetable",
        InstrumentType::Sequencer => "sequencer",
        InstrumentType::External => "external",
        InstrumentType::Dream => "dream",
    })
}

fn instrument_type_to_string(t: InstrumentType) -> String {
    instrument_key(t).into_owned()
}

/// The built-in instrument stored under `s`. Plugins and unknown names are
/// [`crate::plugins::session::instrument_from`]'s to resolve.
fn string_to_instrument_type(s: &str) -> Option<InstrumentType> {
    match s {
        "synth" => Some(InstrumentType::Synth),
        "drums" => Some(InstrumentType::DrumRack),
        "dx7" => Some(InstrumentType::DX7),
        "jupiter8" => Some(InstrumentType::Jupiter8),
        "odyssey" => Some(InstrumentType::Odyssey),
        "juno60" => Some(InstrumentType::Juno60),
        "juno106" => Some(InstrumentType::Juno106),
        "rhodes" => Some(InstrumentType::Rhodes),
        "sampler" => Some(InstrumentType::Sampler),
        "phatty" => Some(InstrumentType::LittlePhatty),
        "prophet6" => Some(InstrumentType::Prophet6),
        "teo5" => Some(InstrumentType::Teo5),
        "b3" => Some(InstrumentType::B3),
        "cs80" => Some(InstrumentType::Cs80),
        "wavetable" => Some(InstrumentType::Wavetable),
        "sequencer" => Some(InstrumentType::Sequencer),
        "external" => Some(InstrumentType::External),
        "dream" => Some(InstrumentType::Dream),
        _ => None,
    }
}

// ── Save ──

pub fn save(path: &Path, nav: &NavState, transport: &Transport) -> Result<()> {
    write(path, &snapshot(nav, transport))?;
    tracing::debug!("session saved: {}", path.display());
    Ok(())
}

/// The song as a file holds it, taken from the screen's state: owned, so
/// writing it can happen anywhere — a saved version is written on a thread
/// of its own (`crate::versions::writer`).
#[must_use]
pub fn snapshot(nav: &NavState, transport: &Transport) -> SessionFile {
    extract_session(nav, transport)
}

/// The text a session file holds.
pub fn to_json(session: &SessionFile) -> Result<String> {
    Ok(serde_json::to_string_pretty(session)?)
}

/// Write `session` to `path`, whole or not at all.
pub fn write(path: &Path, session: &SessionFile) -> Result<()> {
    write_bytes(path, to_json(session)?.as_bytes())
}

/// Write `bytes` to `path` whole or not at all ([`crate::safe_file`]): a
/// crash or a full disk leaves the old file exactly as it was.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    Ok(crate::safe_file::write(path, bytes)?)
}

fn extract_session(nav: &NavState, transport: &Transport) -> SessionFile {
    let mut tracks = Vec::new();
    // The buses and the groups are written below, as strips rather than
    // tracks; a sampler made for a chop not yet landed is not written at all.
    let written = |t: &&TrackState| !t.is_bus() && !t.is_group() && (t.mixer_id.is_none() || t.mixer_id != nav.unsaved_track);

    // A sidechain key names a track by the mixer id it has *this run*, and
    // the file has to name it by something that survives being closed. The
    // saved tracks are numbered in the order they are written, so that is the
    // identity: this maps one to the other.
    let mut position: Vec<(usize, usize)> = Vec::new();
    for track in nav.tracks.iter().filter(written) {
        if let Some(mixer_id) = track.mixer_id {
            position.push((mixer_id, position.len()));
        }
    }
    let position_of = |mixer_id: usize| -> Option<usize> {
        position.iter().find(|(id, _)| *id == mixer_id).map(|(_, at)| *at)
    };

    // Which clips are linked to another, counted once for the whole song.
    let links = crate::state::LinkCensus::of(&nav.tracks);
    for track in nav.tracks.iter().filter(written) {

        let clips: Vec<SessionClip> = track.clips.iter().map(|clip| {
            SessionClip {
                start_tick: clip.start_tick,
                length_ticks: clip.length_ticks,
                controls: clip
                    .controls
                    .iter()
                    .map(|e| (e.tick, e.status, e.data1, e.data2))
                    .collect(),
                notes: snapshots_to_session_notes(&clip.notes),
                hidden: snapshots_to_session_notes(&clip.hidden_notes),
                audio: clip.audio.as_ref().map(crate::audio_track::session::SessionAudio::from_clip),
                loop_ticks: clip.loop_ticks,
                link: links.live(clip),
                groove: clip.groove.as_ref().and_then(SessionGroove::of),
                pattern: clip.pattern_text().map(str::to_string),
            }
        }).collect();

        // The chords and key the frozen audio was rendered through, when
        // they are not the song's.
        let frozen_harmony = track
            .frozen
            .as_ref()
            .filter(|f| !f.chorded_by(&nav.chord_map))
            .and_then(|f| f.chords.as_ref())
            .map(|followed| &followed.names);

        let mut fx = chain_to_session(&track.fx_chain);
        keys::write(&mut fx, &track.fx_chain, position_of);
        let keyed_makeup_rests =
            fx.iter().any(|slot| slot.key_track.is_some()) && crate::sidechain::has_auto_makeup(&track.fx_chain);

        tracks.push(SessionTrack {
            name: track.name.clone(),
            instrument_type: track.instrument_type.map_or_else(
                || crate::audio_track::KEY.to_string(),
                instrument_type_to_string,
            ),
            // A Dream track's controls are worked out from its patch, which
            // is saved whole below: written once, not twice.
            synth_params: if track.dream_track().is_some() { Vec::new() } else { track.synth_params.clone() },
            discrete: track.instrument_type
                .map(|i| selectors_of(i, &track.synth_params))
                .unwrap_or_default(),
            plugin: track.instrument_type.and_then(InstrumentType::plugin).and_then(|id| {
                crate::plugins::session::SessionPlugin::from_slot(id, track.plugin.as_ref())
            }),
            muted: track.muted,
            soloed: track.soloed,
            armed: track.armed,
            volume: track.volume,
            color_index: track.color_index,
            clips,
            sequencer: track.sequencer.as_ref().map(|state| {
                crate::sequencer::SessionSequencer::from_state(
                    state,
                    track.instrument_type.unwrap_or(crate::sequencer::DEFAULT_CHILD),
                    &track.synth_params,
                )
            }),
            sampler: track
                .sampler
                .as_ref()
                .map(|s| crate::sampler::session::SessionSampler::from_state(s))
                // An untouched sampler writes nothing — the byte-stability
                // rule every optional block follows. "Untouched" is the
                // sampler's own answer, because a bed in keys mode has a
                // great deal to say with no pad occupied at all.
                .filter(|s| !s.is_untouched()),
            kit: track.user_kit().map(|kit| crate::kits::SessionKit::from_kit(kit)),
            preset: track.preset.clone(),
            lfo_curves: track.drawn_curves().map(|c| crate::wavetable::saved::SavedCurves::from_curves(c)),
            user_tables: crate::wavetable::saved::saved_tables(track),
            fx,
            midi_fx: midi_fx_to_session(&track.midi_fx),
            pan: track.pan,
            send_a: 0.0,
            send_b: 0.0,
            sends: returns::sends_to_session(track),
            // Each slot's key is on the slot now.
            key_track: None,
            key_pad: None,
            wingman_track: crate::wingman::sources::of_track(track).and_then(|s| position_of(s.id)),
            keyed_makeup_rests,
            // `/` between the parts on every host, like every sidecar path.
            frozen: track.frozen.as_ref().map(|f| crate::sampler::session::portable_path(&f.path)),
            frozen_map: track
                .frozen
                .as_ref()
                .filter(|f| !f.timed_by(&nav.tempo))
                .map(|f| SessionTempoMap::timing(&f.map)),
            frozen_chords: frozen_harmony.map(|names| names.to_session()),
            frozen_key: frozen_harmony.and_then(|names| names.key()).map(|key| key.to_session()),
            frozen_keys: track.frozen.as_ref().and_then(|f| f.keys),
            input: track.input.to_u8(),
            computer_app: match &track.computer {
                phosphor_core::computer_audio::Target::App(app) => Some(app.clone()),
                phosphor_core::computer_audio::Target::Everything => None,
            },
            monitor: track.monitor,
            follow: track.follow.to_u8(),
            lfos: crate::lfo::session::to_session(track),
            automation: crate::envelope::session::to_session(track),
            eq: channel_eq::to_session(track.eq),
            external: track.external_out().cloned(),
            dream: track.dream_track().cloned(),
        });
    }

    let buses = extract_buses(nav);
    let groups = SessionGroup::all(nav, position_of);

    SessionFile {
        version: FORMAT_VERSION,
        transport: SessionTransport {
            tempo_bpm: nav.tempo.base_bpm(),
            tempo_map: SessionTempoMap::from_map(&nav.tempo),
            sample_rate: nav.sample_rate,
            loop_enabled: nav.loop_editor.enabled,
            // In 4/4 bars whatever the song's signatures: these are for
            // builds older than the tick fields, which knew no others.
            loop_start_bar: (nav.loop_editor.start / (phosphor_core::transport::Transport::PPQ * 4)) as u32 + 1,
            loop_end_bar: (nav.loop_editor.end / (phosphor_core::transport::Transport::PPQ * 4)) as u32 + 1,
            loop_start_ticks: Some(nav.loop_editor.start),
            loop_end_ticks: Some(nav.loop_editor.end),
            metronome: transport.is_metronome_on(),
            count_in_bars: transport.count_in_bars(),
            record_replace: nav.record_replace,
            punch: nav.punch.pre_roll(),
            snap_off: !nav.clip_snap,
            lane_grid: nav.lane_grid.map(|g| g.label().to_string()),
            record_quantize: match nav.clip_view.piano_roll.record_quantize {
                None => 0,
                Some(GridResolution::ThirtySecond) => 1,
                Some(GridResolution::Sixteenth) => 2,
                _ => 3,
            },
        },
        tracks,
        // Always written: an absent section reads as a song from before the
        // insert layer and gets the default reverb and delay back, so a
        // player who emptied both returns would find them full again.
        buses: Some(buses),
        export: (nav.export.settings != crate::export::ExportSettings::default())
            .then(|| nav.export.settings.clone()),
        chords: nav.chords.to_session(),
        key: nav.chords.key().map(|key| key.to_session()),
        playground: nav.playground.to_session(position_of),
        groups,
    }
}

/// The returns and the master as they are written down: every return in
/// `returns`, the legacy fields of the first two left at their defaults
/// (and so out of the file).
fn extract_buses(nav: &NavState) -> SessionBuses {
    let master = nav.tracks.iter().find(|t| t.is_master());
    SessionBuses {
        master: master.map(|t| chain_to_session(&t.fx_chain)).unwrap_or_default(),
        master_level: master.map_or(1.0, |t| t.volume),
        master_muted: master.is_some_and(|t| t.muted),
        returns: Some(returns::returns_to_session(nav)),
        send_a: Vec::new(),
        send_b: Vec::new(),
        return_a: 1.0,
        return_b: 1.0,
        mute_a: false,
        mute_b: false,
    }
}

// ── Load ──

pub fn load(path: &Path) -> Result<SessionFile> {
    let json = std::fs::read_to_string(path)?;
    let session: SessionFile = serde_json::from_str(&json)?;
    tracing::debug!("session loaded: {} (v{}, {} tracks)",
        path.display(), session.version, session.tracks.len());
    Ok(session)
}

/// Get the InstrumentType from a session track string.
pub fn parse_instrument_type(s: &str) -> Option<InstrumentType> {
    string_to_instrument_type(s)
}

// ── Selectors ──

/// Every selector on `params`, as the position it is pointing at.
///
/// Which controls those are comes from the instrument's own `is_discrete`
/// rather than from a list here: a panel that gains a switch has to start
/// storing it without this file being edited, because the failure this guards
/// against is silent.
#[must_use]
pub fn selectors_of(instrument: InstrumentType, params: &[f32]) -> Vec<SessionSelector> {
    // A plugin's saved state already says where its switches are.
    if instrument.plugin().is_some() {
        return Vec::new();
    }
    (0..params.len())
        .filter(|&param| crate::discrete::is_discrete(instrument, param))
        .filter_map(|param| {
            crate::discrete::index_of(instrument, param, params[param])
                .map(|index| SessionSelector { param, index })
        })
        .collect()
}

/// Point the selectors in `params` at the positions the session stored.
///
/// Returns the entries that could not be restored exactly, as
/// `(parameter, wanted, given)` — a bank that has *shrunk* since the session
/// was written has nothing at the far end of it any more, and the nearest
/// thing to what the player chose is its last entry. Anything the instrument
/// does not call a selector is ignored rather than written blind.
pub fn apply_selectors(
    instrument: InstrumentType,
    params: &mut [f32],
    stored: &[SessionSelector],
) -> Vec<(usize, usize, usize)> {
    let mut clamped = Vec::new();
    for selector in stored {
        if selector.param >= params.len() {
            continue;
        }
        let Some(positions) = crate::discrete::positions(instrument, selector.param) else {
            continue;
        };
        let index = selector.index.min(positions.len().saturating_sub(1));
        let Some(&knob) = positions.get(index) else { continue };
        if index != selector.index {
            clamped.push((selector.param, selector.index, index));
        }
        // A knob that already selects the stored position is left exactly as
        // it was saved: it is what the instrument was playing, and moving it
        // to the middle of its step would make every open rewrite the file.
        // The save wrote the position with `index_of`, so asking the same
        // question here keeps the pair a fixed point.
        if crate::discrete::nearest(&positions, params[selector.param]) != index {
            params[selector.param] = knob;
        }
    }
    clamped
}

/// Get the notes for a clip as NoteSnapshots. Ticks pass straight through;
/// a note from an old fractional session is converted once, here, against
/// the clip length it was saved with — the last fraction-to-tick sum in the
/// application.
/// A clip's notes as the session writes them — ticks, never fractions.
/// The one way out, for the notes a clip shows and the ones it hides.
fn snapshots_to_session_notes(notes: &[phosphor_core::clip::NoteSnapshot]) -> Vec<SessionNote> {
    notes
        .iter()
        .map(|n| SessionNote {
            note: n.note,
            velocity: n.velocity,
            start_tick: Some(n.start_tick),
            duration_ticks: Some(n.duration_ticks),
            start_frac: None,
            duration_frac: None,
            muted: n.muted,
            chance: n.chance,
            pressure: n.pressure.points().to_vec(),
            played: (!n.played.is_none()).then_some([n.played.start, n.played.end]),
        })
        .collect()
}

pub fn session_notes_to_snapshots(
    notes: &[SessionNote],
    length_ticks: i64,
) -> Vec<phosphor_core::clip::NoteSnapshot> {
    notes.iter().map(|n| {
        let start_tick = n.start_tick.unwrap_or_else(|| {
            (n.start_frac.unwrap_or(0.0) * length_ticks as f64).round() as i64
        });
        let duration_ticks = n.duration_ticks.unwrap_or_else(|| {
            ((n.duration_frac.unwrap_or(0.0) * length_ticks as f64).round() as i64).max(1)
        });
        phosphor_core::clip::NoteSnapshot {
            note: n.note,
            velocity: n.velocity,
            start_tick,
            duration_ticks,
            muted: n.muted,
            chance: n.chance.clamp(phosphor_core::chance::MIN, phosphor_core::chance::ALWAYS),
            pressure: phosphor_core::note_pressure::NotePressure::from_points(n.pressure.clone()),
            played: n.played.map_or(phosphor_core::clip::Played::NONE, |[start, end]| phosphor_core::clip::Played { start, end }),
        }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FxType;

    /// A session saved before the tick format stores notes as fractions.
    /// It must load with every note on the same tick it always played on.
    #[test]
    fn fractional_notes_from_old_sessions_convert_once_and_exactly() {
        let json = r#"{"note":64,"velocity":90,"start_frac":0.5,"duration_frac":0.25,"muted":true}"#;
        let old: SessionNote = serde_json::from_str(json).expect("old note parses");
        let snaps = session_notes_to_snapshots(&[old], 3840);
        assert_eq!(snaps[0].start_tick, 1920);
        assert_eq!(snaps[0].duration_ticks, 960);
        assert!(snaps[0].muted, "the mute flag was dropped in conversion");

        // And a new-format note passes straight through, fractions ignored.
        let json = r#"{"note":60,"velocity":100,"start_tick":77,"duration_ticks":192}"#;
        let new: SessionNote = serde_json::from_str(json).expect("tick note parses");
        let snaps = session_notes_to_snapshots(&[new], 3840);
        assert_eq!(snaps[0].start_tick, 77);
        assert_eq!(snaps[0].duration_ticks, 192);
    }

    /// New saves write ticks and omit the legacy fraction keys entirely.
    #[test]
    fn new_saves_write_ticks_and_no_fractions() {
        let note = SessionNote {
            note: 60, velocity: 100,
            start_tick: Some(960), duration_ticks: Some(480),
            start_frac: None, duration_frac: None, muted: false, chance: 100, pressure: Vec::new(), played: None,
        };
        let json = serde_json::to_string(&note).expect("serializes");
        assert!(json.contains("start_tick"), "ticks missing from save: {json}");
        assert!(!json.contains("frac"), "legacy keys leaked into a new save: {json}");
    }

    /// Sessions saved before the mute flag existed have no `muted` key on
    /// their notes, and they must load with every note sounding.
    #[test]
    fn notes_without_a_mute_key_load_unmuted() {
        let json = r#"{"note":60,"velocity":100,"start_frac":0.0,"duration_frac":0.25}"#;
        let note: SessionNote = serde_json::from_str(json).expect("old note parses");
        assert!(!note.muted);
    }

    /// A note saved before chance existed has no `chance` key: it loads
    /// sure to play and saves back byte for byte as it was. One left to
    /// chance writes it and reads it back.
    #[test]
    fn chance_is_written_only_when_a_note_has_one() {
        let old = r#"{"note":60,"velocity":100,"start_tick":960,"duration_ticks":480,"muted":false}"#;
        let note: SessionNote = serde_json::from_str(old).expect("old note parses");
        assert_eq!(note.chance, 100);
        assert_eq!(serde_json::to_string(&note).unwrap(), old, "an old note saved differently");

        let snaps = session_notes_to_snapshots(&[SessionNote { chance: 25, ..note }], 3840);
        assert_eq!(snaps[0].chance, 25);
        let json = r#"{"note":60,"velocity":100,"start_tick":960,"duration_ticks":480,"muted":false,"chance":25}"#;
        let back: SessionNote = serde_json::from_str(json).unwrap();
        assert_eq!(back.chance, 25);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    /// A note saved before poly pressure was kept has no `pressure` key: it
    /// loads unpressed and saves back byte for byte. A pressed note writes
    /// its points and comes back with them, on the note.
    #[test]
    fn a_notes_pressure_is_written_only_when_it_has_some() {
        let old = r#"{"note":60,"velocity":100,"start_tick":960,"duration_ticks":480,"muted":false}"#;
        let note: SessionNote = serde_json::from_str(old).expect("old note parses");
        let snaps = session_notes_to_snapshots(&[note], 3840);
        assert!(snaps[0].pressure.is_empty());
        assert_eq!(serde_json::to_string(&snapshots_to_session_notes(&snaps)[0]).unwrap(), old, "an old note saved differently");

        let mut pressed = snaps[0].clone();
        pressed.pressure = phosphor_core::note_pressure::NotePressure::from_points(vec![(0, 12), (240, 99)]);
        let json = serde_json::to_string(&snapshots_to_session_notes(std::slice::from_ref(&pressed))).unwrap();
        assert!(json.contains(r#""pressure":[[0,12],[240,99]]"#), "{json}");
        let back: Vec<SessionNote> = serde_json::from_str(&json).unwrap();
        assert_eq!(session_notes_to_snapshots(&back, 3840), vec![pressed], "the pressure did not come back on its note");
    }


    #[test]
    fn round_trip_serialize() {
        let session = SessionFile {
            version: FORMAT_VERSION,
            transport: SessionTransport {
                tempo_bpm: 120.0,
                loop_enabled: true,
                loop_start_bar: 1,
                loop_end_bar: 5,
                loop_start_ticks: None,
                loop_end_ticks: None,
                metronome: true,
                count_in_bars: 0,
                record_quantize: 0,
                record_replace: false,
                punch: None,
                snap_off: false,
                lane_grid: None,
                tempo_map: None,
                sample_rate: DEFAULT_RATE,
            },
            buses: Some(SessionBuses {
                send_a: vec![SessionFx {
                    kind: "reverb".into(),
                    bypass: false,
                    params: vec![20.0, 1.8],
                    ..SessionFx::default()
                }],
                send_b: Vec::new(),
                master: vec![SessionFx { kind: "eq".into(), bypass: true, params: vec![0.0], ..SessionFx::default() }],
                return_a: 0.8,
                return_b: 1.0,
                master_level: 1.0,
                mute_a: false,
                mute_b: false,
                master_muted: false,
                // A file from before returns could be added.
                returns: None,
            }),
            export: None,
            chords: vec![
                crate::chords::SessionChord { tick: 0, chord: "Cm7".into() },
                crate::chords::SessionChord { tick: 1920, chord: "F7".into() },
            ],
            key: None,
            groups: Vec::new(),
            playground: None,
            tracks: vec![
                SessionTrack {
                    name: "synth".into(),
                    instrument_type: "dx7".into(),
                    synth_params: vec![0.0, 0.5, 0.7],
                    discrete: vec![SessionSelector { param: 0, index: 3 }],
                    muted: false,
                    soloed: false,
                    armed: true,
                    volume: 0.75,
                    color_index: 2,
                    sequencer: None,
                    sampler: None,
                    kit: None,
                    preset: None,
                    lfo_curves: None,
                    user_tables: Vec::new(),
                    midi_fx: Vec::new(),
                    fx: vec![
                        SessionFx {
                            kind: "eq".into(),
                            bypass: false,
                            params: vec![120.0, 3.0],
                            ..SessionFx::default()
                        },
                        SessionFx { kind: "comp".into(), bypass: true, params: vec![-18.0], ..SessionFx::default() },
                    ],
                    pan: -0.5,
                    send_a: 0.5,
                    send_b: 0.0,
                    sends: Vec::new(),
                    key_track: Some(1),
                    key_pad: Some([36, 36]),
                    wingman_track: None,
                    keyed_makeup_rests: true,
                    plugin: None,
                    frozen: None,
                    frozen_map: None,
                    frozen_chords: None,
                    frozen_key: None,
                    frozen_keys: None,
                    input: 0,
                    computer_app: None,
                    monitor: true,
                    follow: 2,
                    lfos: Vec::new(),
                    automation: Vec::new(),
                    eq: None,
                    external: None,
                    dream: None,
                    clips: vec![
                        SessionClip {
                            start_tick: 0,
                            length_ticks: 3840,
                            notes: vec![
                                SessionNote { note: 60, velocity: 100, start_tick: Some(0), duration_ticks: Some(960), start_frac: None, duration_frac: None, muted: false, chance: 100, pressure: Vec::new(), played: None },
                                SessionNote { note: 64, velocity: 80, start_tick: Some(960), duration_ticks: Some(960), start_frac: None, duration_frac: None, muted: false, chance: 100, pressure: vec![(0, 40), (480, 110)], played: None },
                            ],
                            controls: Vec::new(),
                            audio: None,
                            loop_ticks: None,
                            hidden: Vec::new(),
                            link: None,
                            groove: None,
                            pattern: None,
                        },
                    ],
                },
            ],
        };

        let json = serde_json::to_string_pretty(&session).unwrap();
        let loaded: SessionFile = serde_json::from_str(&json).unwrap();

        assert_eq!(loaded.version, FORMAT_VERSION);
        assert_eq!(loaded.transport.tempo_bpm, 120.0);
        assert!(loaded.transport.loop_enabled);
        assert_eq!(loaded.tracks.len(), 1);
        assert_eq!(loaded.tracks[0].name, "synth");
        assert_eq!(loaded.tracks[0].instrument_type, "dx7");
        assert_eq!(loaded.tracks[0].synth_params, vec![0.0, 0.5, 0.7]);
        assert_eq!(
            loaded.tracks[0].discrete,
            vec![SessionSelector { param: 0, index: 3 }]
        );
        assert_eq!(loaded.tracks[0].clips.len(), 1);
        assert_eq!(loaded.tracks[0].clips[0].notes.len(), 2);
        assert_eq!(loaded.tracks[0].clips[0].notes[0].note, 60);

        // The insert layer: chains by name, pan, sends and the key identity.
        assert_eq!(loaded.tracks[0].fx.len(), 2);
        assert_eq!(loaded.tracks[0].fx[0].kind, "eq");
        assert_eq!(loaded.tracks[0].fx[0].params, vec![120.0, 3.0]);
        assert!(loaded.tracks[0].fx[1].bypass);
        assert_eq!(loaded.tracks[0].pan, -0.5);
        assert_eq!(loaded.tracks[0].send_a, 0.5);
        assert_eq!(loaded.tracks[0].send_b, 0.0);
        assert_eq!(loaded.tracks[0].key_track, Some(1));
        assert_eq!(loaded.tracks[0].key_pad, Some([36, 36]));
        // The chord track by name, and the track's follow.
        assert_eq!(loaded.tracks[0].follow, 2);
        assert_eq!(loaded.chords.len(), 2);
        assert_eq!(loaded.chords[1].chord, "F7");

        let buses = loaded.buses.expect("the buses were written");
        assert_eq!(buses.send_a[0].kind, "reverb");
        assert!(buses.send_b.is_empty());
        assert_eq!(buses.master[0].kind, "eq");
        assert_eq!(buses.return_a, 0.8);
        assert_eq!(buses.return_b, 1.0);
    }

    /// A session with nothing in the insert layer is the file it was before
    /// the insert layer existed — byte for byte. Every field added here is
    /// absent at its default, which is what lets an old session load and
    /// re-save without moving.
    #[test]
    fn a_session_that_uses_no_effects_writes_no_effect_fields() {
        let session = SessionFile {
            version: FORMAT_VERSION,
            transport: SessionTransport {
                tempo_bpm: 120.0,
                loop_enabled: false,
                loop_start_bar: 1,
                loop_end_bar: 2,
                loop_start_ticks: None,
                loop_end_ticks: None,
                metronome: false,
                count_in_bars: 0,
                record_quantize: 0,
                record_replace: false,
                punch: None,
                snap_off: false,
                lane_grid: None,
                tempo_map: None,
                sample_rate: DEFAULT_RATE,
            },
            buses: None,
            export: None,
            chords: Vec::new(),
            key: None,
            groups: Vec::new(),
            playground: None,
            tracks: vec![SessionTrack {
                name: "synth".into(),
                instrument_type: "synth".into(),
                synth_params: vec![0.5],
                discrete: Vec::new(),
                muted: false,
                soloed: false,
                armed: false,
                volume: 0.75,
                color_index: 0,
                clips: Vec::new(),
                sequencer: None,
                sampler: None,
                kit: None,
                preset: None,
                lfo_curves: None,
                user_tables: Vec::new(),
                midi_fx: Vec::new(),
                fx: Vec::new(),
                pan: 0.0,
                send_a: 0.0,
                send_b: 0.0,
                sends: Vec::new(),
                key_track: None,
                key_pad: None,
                wingman_track: None,
                keyed_makeup_rests: false,
                plugin: None,
                frozen: None,
                frozen_map: None,
                    frozen_chords: None,
                    frozen_key: None,
                    frozen_keys: None,
                input: 0,
                computer_app: None,
                monitor: true,
                follow: 0,
                lfos: Vec::new(),
                automation: Vec::new(),
                eq: None,
                external: None,
                dream: None,
            }],
        };
        let json = serde_json::to_string_pretty(&session).unwrap();
        for absent in ["\"fx\"", "\"pan\"", "\"send_a\"", "\"send_b\"", "\"key_track\"", "\"key_pad\"", "\"wingman_track\"", "\"buses\"", "\"sampler\"", "\"kit\"", "\"input\"", "\"monitor\"", "\"audio\"", "\"follow\"", "\"chords\"", "\"external\"", "\"dream\""] {
            assert!(
                !json.contains(absent),
                "an unused {absent} was written into the file:\n{json}"
            );
        }
    }

    /// A file written before any of this existed still opens, with every new
    /// field at the value that means "not used".
    #[test]
    fn a_session_from_before_the_insert_layer_loads() {
        let json = r#"{
            "version": 2,
            "transport": {
                "tempo_bpm": 128.0,
                "loop_enabled": false,
                "loop_start_bar": 1,
                "loop_end_bar": 3,
                "metronome": false
            },
            "tracks": [{
                "name": "juno",
                "instrument_type": "juno60",
                "synth_params": [0.1, 0.2],
                "muted": false,
                "soloed": false,
                "armed": true,
                "volume": 0.75,
                "color_index": 1,
                "clips": []
            }]
        }"#;
        let loaded: SessionFile = serde_json::from_str(json).expect("an old session must load");
        assert_eq!(loaded.tracks.len(), 1);
        assert!(loaded.buses.is_none());
        assert!(loaded.tracks[0].fx.is_empty());
        assert_eq!(loaded.tracks[0].pan, 0.0);
        assert_eq!(loaded.tracks[0].send_a, 0.0);
        assert_eq!(loaded.tracks[0].send_b, 0.0);
        assert_eq!(loaded.tracks[0].key_track, None);
        assert!(loaded.tracks[0].kit.is_none(), "an old track came back playing a user kit");
    }

    /// The master fader is kept, and a file that never wrote it — every
    /// session from before the master fader was heard — opens at unity.
    #[test]
    fn the_bus_and_master_mutes_round_trip_and_default_to_heard() {
        let old: SessionBuses = serde_json::from_str("{}").unwrap();
        assert!(!old.mute_a && !old.mute_b && !old.master_muted, "an old session opened muted");
        let kept = SessionBuses { mute_b: true, master_muted: true, ..unity_buses() };
        let json = serde_json::to_string(&kept).unwrap();
        let back: SessionBuses = serde_json::from_str(&json).unwrap();
        assert!(!back.mute_a && back.mute_b && back.master_muted);
        assert!(!serde_json::to_string(&unity_buses()).unwrap().contains("mute"));
    }

    #[test]
    fn the_master_level_round_trips_and_defaults_to_unity() {
        let old: SessionBuses = serde_json::from_str(r#"{"return_a": 0.5}"#).unwrap();
        assert_eq!(old.master_level, 1.0);
        let kept = SessionBuses { master_level: 0.5, ..unity_buses() };
        let json = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<SessionBuses>(&json).unwrap().master_level, 0.5);
        assert!(!serde_json::to_string(&unity_buses()).unwrap().contains("master_level"));
    }

    fn unity_buses() -> SessionBuses {
        serde_json::from_str("{}").unwrap()
    }

    /// Chains are stored by name, so a build whose menu has grown or been
    /// reordered still loads the effect that was saved rather than the one
    /// that happens to sit in that position now.
    #[test]
    fn a_chain_round_trips_by_name() {
        let chain = vec![
            FxInstance::new(FxType::Eq, vec![120.0, 0.7]),
            FxInstance { bypass: true, ..FxInstance::new(FxType::Delay, vec![0.375, 0.3]) },
        ];
        let stored = chain_to_session(&chain);
        assert_eq!(stored[0].kind, "eq");
        assert_eq!(stored[1].kind, "delay");
        let (back, dropped) = chain_from_session(&stored);
        assert_eq!(dropped, 0);
        assert_eq!(back, chain);
    }

    /// An effect this build has never heard of keeps its slot, its settings
    /// and its place in the order — passing audio through — and is written
    /// back exactly as it was read. It used to be dropped, which lost it for
    /// good the next time the song was saved.
    #[test]
    fn an_unknown_effect_keeps_its_slot() {
        let stored = vec![
            SessionFx { kind: "eq".into(), ..SessionFx::default() },
            SessionFx { kind: "quantum-flanger".into(), ..SessionFx::default() },
            SessionFx { kind: "reverb".into(), ..SessionFx::default() },
        ];
        let (chain, unknown) = chain_from_session(&stored);
        assert_eq!(unknown, 1);
        assert_eq!(chain.len(), 3);
        assert_eq!(chain[0].fx_type, FxType::Eq);
        assert_eq!(chain[1].fx_type.key(), "quantum-flanger");
        assert_eq!(chain[2].fx_type, FxType::Reverb);
        assert_eq!(chain_to_session(&chain), stored, "saved back as it was read");
    }

    #[test]
    fn instrument_type_round_trip() {
        for inst in InstrumentType::ALL {
            let s = instrument_type_to_string(*inst);
            let back = string_to_instrument_type(&s);
            assert_eq!(back, Some(*inst), "Failed round-trip for {s}");
        }
    }
}
