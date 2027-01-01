//! A `.phos` file turned back into tracks — the half of opening a session
//! that needs no engine and no screen.
//!
//! Two callers. The application's open (`do_load` in the terminal front
//! end) lays each of these over a fresh live track and tells its engine;
//! the headless export (`phosphor --export`) numbers them itself and hands
//! the whole song to [`crate::render`]. One reading of the file for both,
//! so a song exported from the command line is the song the screen opens.
//!
//! Everything a file can disagree with this build about is handled here,
//! the way it always has been: a selector the bank no longer reaches lands
//! on its nearest entry, an effect this build does not have costs its own
//! slot, and a sample that resolves nowhere keeps its pad with no sound
//! behind it. The counts come back in [`Restored`] so the caller can say so.

use std::path::{Path, PathBuf};

use phosphor_core::project::TrackKind;
use phosphor_plugin::pad_tap::PadRange;

use crate::session::{self, SessionBuses, SessionFile, SessionTrack};
use crate::state::{Clip, FxInstance, TrackState};

/// What a session file restores to, before any engine has heard of it.
pub struct Restored {
    /// Every saved track in the file's own order. Positions matter:
    /// sidechain keys are stored as a position in this list.
    pub tracks: Vec<TrackState>,
    /// Layers whose sample file resolved nowhere. Their pads are kept.
    pub missing_samples: usize,
    /// Wavetable oscillators' own tables found neither beside the song nor
    /// in the library. They keep their places, playing Basic Shapes.
    pub missing_tables: usize,
    /// Instruments and effects this build does not have. They keep their
    /// places, silent or passing audio through, and save back as they were.
    pub unknown: usize,
    /// Selectors that pointed past the end of a bank that has shrunk.
    pub clamped_selectors: usize,
    /// The retired drum kits the file named, each once, in the order met:
    /// those tracks now play LinnDrum — see [`crate::discrete::retire`].
    pub retired_kits: Vec<&'static str>,
    /// The file stores its selectors as knob fractions only — see
    /// [`crate::session::FORMAT_VERSION`].
    pub legacy_selectors: bool,
    /// Frozen tracks whose audio was not found: they play live.
    pub missing_frozen: usize,
    /// The sound files that end before their headers say — a recording a
    /// crash cut off — by name, each once: they play what was there.
    pub cut_short: Vec<String>,
}

impl Restored {
    /// What the open says about the files cut short, in a line that fits a
    /// 60-column bar: `audio-3.wav is cut short · it plays what was there`,
    /// or `2 recordings are cut short · they play what was there`. `None`
    /// when none is.
    #[must_use]
    pub fn cut_short_words(&self) -> Option<String> {
        const ONE: &str = " is cut short \u{b7} it plays what was there";
        match self.cut_short.as_slice() {
            [] => None,
            [one] => Some(format!("{}{ONE}", crate::state::elide_right(one, 60 - ONE.chars().count()))),
            many => Some(format!("{} recordings are cut short \u{b7} they play what was there", many.len())),
        }
    }
}

#[cfg(test)]
mod cut_short_tests {
    use super::*;

    fn restored(names: &[&str]) -> Restored {
        Restored {
            tracks: Vec::new(),
            missing_samples: 0,
            missing_tables: 0,
            unknown: 0,
            clamped_selectors: 0,
            retired_kits: Vec::new(),
            legacy_selectors: false,
            missing_frozen: 0,
            cut_short: names.iter().map(|n| (*n).to_string()).collect(),
        }
    }

    #[test]
    fn the_words_for_files_cut_short_fit_sixty_columns() {
        assert_eq!(restored(&[]).cut_short_words(), None);
        assert_eq!(restored(&["audio-3.wav"]).cut_short_words().unwrap(), "audio-3.wav is cut short \u{b7} it plays what was there");
        assert_eq!(restored(&["a.wav", "b.wav"]).cut_short_words().unwrap(), "2 recordings are cut short \u{b7} they play what was there");
        let long = restored(&["a very long recording name from a crashed session.wav"]).cut_short_words().unwrap();
        assert!(long.chars().count() <= 60 && long.ends_with("it plays what was there"), "{long}");
    }
}

/// Read every track out of `file`. Sample paths are resolved against
/// `session_dir` first — a take lives beside its session — and then the
/// usual chain.
#[must_use]
pub fn restore(file: &SessionFile, session_dir: &Path) -> Restored {
    let mut restored = Restored {
        tracks: Vec::with_capacity(file.tracks.len()),
        missing_samples: 0,
        missing_tables: 0,
        unknown: 0,
        clamped_selectors: 0,
        retired_kits: Vec::new(),
        legacy_selectors: file.version < session::FORMAT_VERSION,
        missing_frozen: 0,
        cut_short: Vec::new(),
    };
    let map = std::sync::Arc::new(file.transport.tempo_map());
    let chords = crate::freeze::Followed::of(crate::chords::ChordTrack::from_saved(&file.chords, file.key.as_ref()));
    // One decode per file for the whole open, shared across tracks: a break
    // chopped over the bed, or used by two samplers, comes back as the one
    // buffer it was saved as.
    let mut wavs = crate::sampler::wav::WavCache::new();
    for st in &file.tracks {
        let mut track = restore_track(st, session_dir, &mut wavs, &mut restored);
        if session::keys::any(st) && !st.keyed_makeup_rests {
            crate::sidechain::keep_old_keyed_makeup(&mut track.fx_chain, |slot| session::keys::stored(st, slot).is_some());
        }
        if let Some(stored) = st.frozen.as_deref() {
            // Rendered through other tempos than the song's: it stays out
            // of date, and plays live, as it did when it was saved.
            let rendered_in = st
                .frozen_map
                .as_ref()
                .map(|saved| std::sync::Arc::new(session::SessionTempoMap::to_map(Some(saved), file.transport.tempo_bpm)));
            // The chords it followed, when it hears the chord track: the
            // ones saved with it when they were not the song's, else the
            // song's own.
            let followed = track.hears_chords().then(|| {
                st.frozen_chords
                    .as_ref()
                    .map_or_else(
                        || chords.clone(),
                        |saved| crate::freeze::Followed::of(crate::chords::ChordTrack::from_saved(saved, st.frozen_key.as_ref())),
                    )
                    .hearing_key(track.hears_key())
            });
            let frozen = crate::freeze::load(session_dir, Path::new(stored), (rendered_in.as_ref().unwrap_or(&map), followed), &mut wavs)
                .keyed(st.frozen_keys);
            if frozen.pcm.is_none() {
                tracing::warn!("track '{}': its frozen audio {stored} was not found — it plays live", st.name);
                restored.missing_frozen += 1;
            }
            track.frozen = Some(frozen);
        }
        restored.tracks.push(track);
    }
    crate::state::clip_link::verify(&mut restored.tracks);
    restored.cut_short = wavs.cut_short;
    restored
}

fn restore_track(
    st: &SessionTrack,
    session_dir: &Path,
    wavs: &mut crate::sampler::wav::WavCache,
    restored: &mut Restored,
) -> TrackState {
    let mut track = if st.instrument_type == crate::audio_track::KEY {
        TrackState::new(&st.name, st.color_index, st.armed, TrackKind::Audio, Vec::new())
    } else {
        restore_instrument(st, session_dir, wavs, restored)
    };
    track.muted = st.muted;
    track.soloed = st.soloed;
    track.volume = st.volume;
    track.input = phosphor_core::audio_input::InputChoice::from_u8(st.input);
    track.computer = st
        .computer_app
        .clone()
        .map_or(phosphor_core::computer_audio::Target::Everything, phosphor_core::computer_audio::Target::App);
    track.monitor = st.monitor;
    track.follow = phosphor_core::midi_fx::Follow::from_u8(st.follow);
    track.eq = crate::session::channel_eq::from_session(st.eq.as_ref());
    // An external synth always has its settings, even one saved before it
    // had a port picked.
    if track.instrument_type == Some(crate::state::InstrumentType::External) {
        track.external = Some(st.external.clone().unwrap_or_default());
    }

    // A recording that resolves nowhere keeps its take and its clip with no
    // audio behind it — silent, drawn red, counted with the missing samples.
    let mut decode = |path: &Path| {
        let pcm = decode(wavs, session_dir, path, crate::audio_track::MAX_FRAMES, &st.name);
        restored.missing_samples += usize::from(pcm.is_none());
        pcm
    };
    track.clips = st
        .clips
        .iter()
        .enumerate()
        .map(|(index, sc)| {
            let notes = session::session_notes_to_snapshots(&sc.notes, sc.length_ticks);
            Clip {
                number: index + 1,
                width: 4, // recalculated by the renderer
                has_content: !notes.is_empty() || sc.audio.is_some(),
                start_tick: sc.start_tick,
                length_ticks: sc.length_ticks,
                hidden_notes: session::session_notes_to_snapshots(&sc.hidden, sc.length_ticks),
                controls: sc
                    .controls
                    .iter()
                    .map(|&(tick, status, data1, data2)| phosphor_core::clip::ClipEvent::new(tick, status, data1, data2))
                    .collect(),
                audio: sc.audio.as_ref().map(|a| a.to_clip(&mut decode)),
                // A loop longer than its clip, or shorter than the finest
                // grid, is not one a build of this app could have written:
                // the clip plays straight rather than guessing.
                loop_ticks: sc.loop_ticks.filter(|&period| {
                    let shortest = phosphor_core::transport::Transport::PPQ / 8;
                    sc.audio.is_none() && (shortest..=sc.length_ticks).contains(&period)
                }),
                link: sc.link,
                // An audio clip has no notes to swing.
                groove: sc.groove.as_ref().filter(|_| sc.audio.is_none()).and_then(session::SessionGroove::to_groove),
                // The notes on file are the ones the text made — it was
                // written only while they were — so the text is stamped
                // with them as they load.
                pattern: sc
                    .pattern
                    .as_deref()
                    .filter(|_| sc.audio.is_none())
                    .map(|text| crate::pattern_clip::PatternSource::of(text, &notes)),
                notes,
            }
        })
        .collect();

    // Pan and the sends are plain values; the chains are lists of effects to
    // build. All are absent from a session written before the insert layer
    // existed, and absent means the defaults.
    track.pan = st.pan;
    track.sends = session::returns::sends_from_session([st.send_a, st.send_b], &st.sends);
    let (chain, unknown_fx) = session::chain_from_session(&st.fx);
    track.fx_chain = chain;
    let (rack, midi_dropped) = session::midi_fx_from_session(&st.midi_fx);
    track.midi_fx = rack;
    if unknown_fx > 0 {
        tracing::warn!("track '{}': {unknown_fx} effect(s) are not in this build \u{2014} kept, passing audio through", st.name);
    }
    if midi_dropped > 0 {
        tracing::warn!("track '{}': {midi_dropped} MIDI effect(s) in the session are not in this build", st.name);
    }
    restored.unknown += unknown_fx;
    // Last: an LFO's control has to be on the track before its setting can
    // be put back on it.
    let lfos_dropped = crate::lfo::session::from_session(&mut track, &st.lfos);
    if lfos_dropped > 0 {
        tracing::warn!("track '{}': {lfos_dropped} LFO(s) this build does not know, left out", st.name);
    }
    let lanes_dropped = crate::envelope::session::from_session(&mut track, &st.automation);
    if lanes_dropped > 0 {
        tracing::warn!("track '{}': {lanes_dropped} automation lane(s) this build does not know, left out", st.name);
    }
    track
}

/// The audio a session names at `path`: found beside the session first,
/// then the usual chain, decoded once per open however many name it. `None`
/// — and a line in the log — when it is not there to be had.
fn decode(
    wavs: &mut crate::sampler::wav::WavCache,
    session_dir: &Path,
    path: &Path,
    max_frames: u32,
    track: &str,
) -> Option<std::sync::Arc<phosphor_plugin::sample::SamplePcm>> {
    let resolved = crate::sampler::sidecar::find_layer_file(session_dir, path);
    let pcm = wavs
        .load_up_to(&resolved, max_frames)
        .map_err(|message| tracing::warn!("track '{track}': sound not loaded — {message}"))
        .ok()?;
    // Every file read is known by its sound, so a save can tell it from
    // another recording given its name — a sampler's take or a track's.
    crate::audio_track::files::note(&resolved, &pcm);
    Some(pcm)
}

/// What only an instrument track has: the instrument, its panel, its
/// sequencer and its sampler or kit.
fn restore_instrument(
    st: &SessionTrack,
    session_dir: &Path,
    wavs: &mut crate::sampler::wav::WavCache,
    restored: &mut Restored,
) -> TrackState {
    // An instrument this build does not have, or a plugin, comes back as a
    // plugin entry: it keeps the track's place, silent if it cannot be
    // built, and saves back exactly as it was read.
    let (instrument, plugin) = crate::plugins::session::instrument_from(&st.instrument_type, st.plugin.as_ref());
    if instrument.plugin().is_some() && plugin.is_none() {
        tracing::warn!("track '{}': {} is not in this build \u{2014} kept, silent", st.name, st.instrument_type);
        restored.unknown += 1;
    }
    // A sequencer is a track carrying a child, not an instrument of its own;
    // a file naming one outright gets the default child under it.
    let (instrument, default_sequencer) = if instrument.is_sequencer() {
        let child = crate::sequencer::DEFAULT_CHILD;
        (child, Some(crate::sequencer::SequencerState::new(child)))
    } else {
        (instrument, None)
    };

    let mut track = TrackState::new(&st.name, st.color_index, st.armed, TrackKind::Instrument, Vec::new());
    track.instrument_type = Some(instrument);
    track.plugin = plugin;

    // The block is positional, so a saved block of a different length is a
    // different panel — the Juno's grew from 16 controls to 25 when its
    // front panel was finished, and the Jupiter's from 16 to 32 — and
    // copying it in slot by slot would load every value into the wrong
    // control. A mismatch keeps the instrument's defaults instead.
    //
    // A plugin's block is kept as it was: its panel is whatever the plugin
    // says when it is built — read back from its saved state, which is the
    // truth — and until then these are the values to draw and to save.
    track.synth_params = crate::preset::defaults(instrument);
    if instrument == crate::state::InstrumentType::Dream {
        // The song's copy of its patch is the truth; the controls the
        // engine is told are worked out from it, and never saved apart.
        let dream = st.dream.clone().unwrap_or_default();
        // Its sends wait for the song's returns (see `retell`).
        track.synth_params = dream.params(&[]);
        track.dream = Some(Box::new(dream));
    } else if instrument.plugin().is_some() {
        track.synth_params.clone_from(&st.synth_params);
    } else if st.synth_params.len() == track.synth_params.len() {
        track.synth_params.copy_from_slice(&st.synth_params);
        // ...then the selectors go where the session said, rather than where
        // their fractions land against today's bank.
        for (param, wanted, given) in
            session::apply_selectors(instrument, &mut track.synth_params, &st.discrete)
        {
            restored.clamped_selectors += 1;
            tracing::warn!(
                "track '{}': control {param} was at position {wanted}, \
                 which this build no longer has — loading {given}",
                st.name
            );
        }
        if let Some(kit) = crate::discrete::retire(instrument, &mut track.synth_params) {
            tracing::warn!("track '{}': the {kit} kit is retired — loading LinnDrum", st.name);
            // A version 1 file stored the kit as a fraction of a shorter
            // list that ended at the CR-78, so a fraction landing on a
            // retired slot is drift, not the player's choice: the older
            // format's own note is the true one there.
            if !restored.legacy_selectors && !restored.retired_kits.contains(&kit) {
                restored.retired_kits.push(kit);
            }
        }
    } else {
        tracing::warn!(
            "track '{}': saved {} parameters, instrument has {} — loading its defaults",
            st.name,
            st.synth_params.len(),
            track.synth_params.len()
        );
    }

    track.sequencer = st
        .sequencer
        .as_ref()
        .map(crate::sequencer::SessionSequencer::to_state)
        .or(default_sequencer)
        .map(Box::new);

    // The sampler's pads: decode every layer's file. A path that resolves
    // nowhere keeps its layer with no PCM behind it — the pad stays, with
    // its settings, and the count reaches the status bar. Dropping it would
    // punish the player for moving a folder. A Drum Rack's own kit is read
    // by the same rule, because its sounds were copied into the same
    // sidecar.
    let mut decode =
        |path: &Path| decode(wavs, session_dir, path, crate::sampler::wav::MAX_FRAMES, &st.name);
    if let Some(stored) = &st.sampler {
        let state = stored.into_state(&mut decode);
        restored.missing_samples += state.missing_layers();
        track.sampler = Some(Box::new(state));
    } else if instrument == crate::state::InstrumentType::Sampler {
        track.sampler = Some(Box::new(crate::sampler::SamplerState::new()));
    }
    if let Some(stored) = &st.kit {
        let state = stored.sampler.into_state(&mut decode);
        restored.missing_samples += state.missing_layers();
        track.kit = Some(std::sync::Arc::new(crate::kits::UserKit::new(stored.name.clone(), state)));
    }
    track.preset = st.preset.clone();
    track.lfo_curves = st.lfo_curves.as_ref().map(crate::wavetable::saved::SavedCurves::to_curves);
    track.user_tables = crate::wavetable::saved::restore_tables(&st.user_tables, session_dir);
    restored.missing_tables += track.user_tables.iter().flatten().filter(|t| t.found.is_none()).count();
    track
}

/// One slot's key as a loaded song gives it: the keyed track's and the key
/// track's identities, the slot, and the pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadedKey {
    pub track_id: usize,
    pub slot: usize,
    pub key_id: usize,
    pub pad: Option<PadRange>,
}

/// Each keyed slot and the track its key names, as the identities `ids`
/// gave the file's tracks — `ids[position]`, `None` where a track was not
/// created.
///
/// Resolved in a pass of its own, after every track exists: a key names
/// another track, and until every track exists there is nothing to name. A
/// key whose track did not load falls back to internal rather than pointing
/// at the wrong track. The pad the key names, when it names one, comes with
/// it. A song saved while a track had one key gives it to each of its
/// slots that listens to one ([`session::keys::stored`]).
#[must_use]
pub fn resolve_keys(file: &SessionFile, ids: &[Option<usize>]) -> Vec<LoadedKey> {
    let mut out = Vec::new();
    for (position, st) in file.tracks.iter().enumerate() {
        let Some(Some(track_id)) = ids.get(position).copied() else { continue };
        for slot in 0..st.fx.len() {
            let Some((other, pad)) = session::keys::stored(st, slot) else { continue };
            if let Some(key_id) = live_id(ids, other, st, "sidechain key") {
                out.push(LoadedKey { track_id, slot, key_id, pad });
            }
        }
    }
    out
}

/// Each track with a wingman and the track it lights, as identities —
/// resolved after every track exists, as the keys are.
#[must_use]
pub fn resolve_wingmen(file: &SessionFile, ids: &[Option<usize>]) -> Vec<(usize, usize)> {
    file.tracks
        .iter()
        .enumerate()
        .filter_map(|(position, st)| {
            let (Some(Some(track_id)), Some(other)) = (ids.get(position), st.wingman_track) else { return None };
            Some((*track_id, live_id(ids, other, st, "wingman source")?))
        })
        .collect()
}

/// The identity of the track at place `other` in the file, which `st`
/// names: the one road from a file's positions to the live ids. A named
/// track that did not load is said in the log and left out, never pointed
/// at the wrong one.
fn live_id(ids: &[Option<usize>], other: usize, st: &SessionTrack, what: &str) -> Option<usize> {
    let id = ids.get(other).copied().flatten();
    if id.is_none() {
        tracing::warn!("track '{}': its {what} track did not load", st.name);
    }
    id
}

/// What the master holds after opening a file with `buses` in it: its
/// chain, its fader and its mute. A session from before the bus section
/// has the master at unity and heard, so it plays as loud as it always did.
/// The returns are [`session::returns::returns_from_session`]'s.
#[must_use]
pub fn master_strip(buses: Option<&SessionBuses>) -> (Vec<FxInstance>, f32, bool) {
    let Some(buses) = buses else { return (Vec::new(), 1.0, false) };
    let (chain, unknown) = session::chain_from_session(&buses.master);
    if unknown > 0 {
        tracing::warn!("{unknown} master effect(s) are not in this build \u{2014} kept, passing audio through");
    }
    (chain, buses.master_level, buses.master_muted)
}

/// Each group in `file` with the rows of its tracks, as the identities
/// `ids` gave the file's tracks: the group's strip (no id yet), and the
/// ids of the tracks it holds. A track that did not load is left out; a
/// group none of whose tracks loaded is too.
#[must_use]
pub fn groups(file: &SessionFile, ids: &[Option<usize>]) -> Vec<(TrackState, Vec<usize>)> {
    file.groups
        .iter()
        .map(|g| {
            let held = (g.first..g.first + g.count).filter_map(|p| ids.get(p).copied().flatten()).collect();
            (g.strip(), held)
        })
        .filter(|(_, held): &(TrackState, Vec<usize>)| !held.is_empty())
        .collect()
}

/// A whole song from a file, numbered for a mixer of its own: instrument
/// tracks take ids from zero in file order, the keys are resolved against
/// those, the groups follow with the next ids, and the bus strips with
/// their chains and return levels.
///
/// What the headless export renders. A track whose instrument this build
/// cannot make is there and silent, exactly as opening the file on the
/// screen leaves it.
#[must_use]
pub fn song_tracks(file: &SessionFile, restored: Restored) -> Vec<TrackState> {
    let mut tracks = restored.tracks;
    let mut ids = Vec::with_capacity(tracks.len());
    for (id, track) in tracks.iter_mut().enumerate() {
        track.mixer_id = Some(id);
        ids.push(track.mixer_id);
    }
    for key in resolve_keys(file, &ids) {
        crate::sidechain::put_key(&mut tracks, key.track_id, key.slot, key.key_id, key.pad);
    }
    for (mut group, held) in groups(file, &ids) {
        let id = tracks.len();
        group.mixer_id = Some(id);
        for &member in &held {
            tracks[member].group = Some(id);
        }
        tracks.push(group);
    }
    tracks.extend(session::returns::returns_from_session(file.buses.as_ref()));
    // A Dream layer's sends are by the return's letter: told now, with
    // the returns in place.
    crate::dream::snapshot::retell(&mut tracks);
    let mut master = crate::state::initial_tracks().into_iter().find(TrackState::is_master).expect("a new song has a master");
    (master.fx_chain, master.volume, master.muted) = master_strip(file.buses.as_ref());
    tracks.push(master);
    // Keys put back, a frozen track whose key tracks sound otherwise than
    // when it was frozen plays live here as it does on the screen.
    let chords = crate::chords::ChordTrack::from_saved(&file.chords, file.key.as_ref()).to_engine();
    crate::freeze::keys::refresh(&mut tracks, (&file.transport.tempo_map(), &chords));
    tracks
}

/// [`song_tracks`]' rows as the screen stands them: each group's strip
/// above the first of its tracks, as opening the song puts it. What reads
/// the rows by their order — the stems' plan, which finds a group's
/// tracks right under it — reads these; the render takes the song as it
/// is, by its mixer ids.
#[must_use]
pub fn screen_rows(mut tracks: Vec<TrackState>) -> Vec<TrackState> {
    let groups: Vec<usize> = tracks.iter().filter(|t| t.is_group()).filter_map(|t| t.mixer_id).collect();
    for id in groups {
        let (Some(at), Some(first)) = (
            tracks.iter().position(|t| t.is_group() && t.mixer_id == Some(id)),
            tracks.iter().position(|t| t.group == Some(id)),
        ) else {
            continue;
        };
        let strip = tracks.remove(at);
        let first = if at < first { first - 1 } else { first };
        tracks.insert(first, strip);
    }
    tracks
}

/// Where a session's own files are found from: the folder it is in — or,
/// for a saved version in a song's `.versions` folder, the song's folder,
/// since a version shares the song's audio and names it the way the song
/// does (see `crate::versions`).
#[must_use]
pub fn session_dir(path: &Path) -> PathBuf {
    let folder = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    if crate::versions::is_song_version(path) {
        return folder.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    }
    folder
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::drum_rack::{self, kit_knob, P_KIT};

    /// A song with one drum track whose kit knob is at `knob`, with `index`
    /// as its stored position — `None` for a version 1 file, which stored
    /// the fraction alone — and, when `sequenced`, a step sequencer over it.
    fn song(version: u32, knob: f32, index: Option<usize>, sequenced: bool) -> SessionFile {
        let mut params = drum_rack::PARAM_DEFAULTS.to_vec();
        params[P_KIT] = knob;
        let discrete: Vec<_> =
            index.map(|index| serde_json::json!({ "param": P_KIT, "index": index })).into_iter().collect();
        let mut track = serde_json::json!({
            "name": "Drums", "instrument_type": "drums", "synth_params": params, "discrete": discrete,
            "muted": false, "soloed": false, "armed": false, "volume": 0.75, "color_index": 0, "clips": [],
        });
        if sequenced {
            let drums = crate::state::InstrumentType::DrumRack;
            let state = crate::sequencer::SequencerState::new(drums);
            let stored = crate::sequencer::SessionSequencer::from_state(&state, drums, &params);
            track["sequencer"] = serde_json::to_value(stored).unwrap();
        }
        serde_json::from_value(serde_json::json!({
            "version": version,
            "transport": { "tempo_bpm": 120.0, "loop_enabled": false, "loop_start_bar": 1,
                           "loop_end_bar": 3, "metronome": false },
            "tracks": [track],
        }))
        .unwrap()
    }

    /// An old song on each retired kit — stored by position, by a version 1
    /// fraction, and under a step sequencer — opens on LinnDrum and saves as
    /// LinnDrum. Only a stored position names the kit: a version 1 fraction
    /// predates the three, so that file says it is an older format instead.
    #[test]
    fn a_song_on_a_retired_kit_opens_and_saves_on_linndrum() {
        let linn = drum_rack::STAND_IN.index();
        for (slot, name) in [(15, "jazz"), (16, "funk"), (17, "studio")] {
            for (version, index, sequenced) in [(2, Some(slot), false), (1, None, false), (2, Some(slot), true)] {
                let file = song(version, kit_knob(slot), index, sequenced);
                let restored = restore(&file, Path::new("."));
                let track = &restored.tracks[0];
                let case = format!("{name}, version {version}, sequenced {sequenced}");
                assert_eq!(track.drum_kit(), Some(drum_rack::STAND_IN), "{case}");
                if version == 1 {
                    assert!(restored.legacy_selectors && restored.retired_kits.is_empty(), "{case}");
                } else {
                    assert_eq!(restored.retired_kits, [name], "{case}");
                }
                assert_eq!(restored.clamped_selectors, 0, "{case}: a retired kit is not a shrunk bank");
                // What a save writes: the panel, and its kit by position.
                assert_eq!(track.synth_params[P_KIT], kit_knob(linn), "{case}");
                let stored = session::selectors_of(crate::state::InstrumentType::DrumRack, &track.synth_params);
                assert!(stored.iter().any(|s| s.param == P_KIT && s.index == linn), "{case}: {stored:?}");
            }
        }
    }

    /// The kits on either side of the retired slots open where they were,
    /// with nothing said: the slots were kept so that nothing moved.
    #[test]
    fn the_kits_beside_the_retired_ones_open_unmoved() {
        for (slot, name) in [(14, "cr-78"), (18, "basement"), (21, "lofi")] {
            let restored = restore(&song(2, kit_knob(slot), Some(slot), false), Path::new("."));
            let kit = restored.tracks[0].synth_params[P_KIT];
            assert_eq!(drum_rack::discrete_label(P_KIT, kit), Some(name));
            assert!(restored.retired_kits.is_empty());
        }
    }

    /// One line, each retired kit named once, inside a 60-column terminal.
    #[test]
    fn the_retired_note_fits_the_smallest_terminal() {
        use crate::discrete::retired_note;
        assert_eq!(retired_note(&[]), None);
        assert_eq!(retired_note(&["jazz"]).unwrap(), "jazz kit retired \u{b7} LinnDrum plays its part");
        let all = retired_note(&["jazz", "funk", "studio"]).unwrap();
        assert_eq!(all, "jazz, funk, studio kits retired \u{b7} LinnDrum plays their parts");
        assert!(all.chars().count() <= 60, "{} columns", all.chars().count());
        // Two tracks on the same retired kit name it once.
        let mut twice = song(2, kit_knob(15), Some(15), false);
        let copy = serde_json::from_value(serde_json::to_value(&twice.tracks[0]).unwrap()).unwrap();
        twice.tracks.push(copy);
        assert_eq!(restore(&twice, Path::new(".")).retired_kits, ["jazz"]);
    }
}
