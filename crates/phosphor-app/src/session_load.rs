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

use phosphor_core::fx::SendSlot;
use phosphor_core::project::TrackKind;

use crate::session::{self, SessionBuses, SessionFile, SessionTrack};
use crate::state::{Clip, FxInstance, TrackState};

/// What a session file restores to, before any engine has heard of it.
pub struct Restored {
    /// Every saved track in the file's own order. Positions matter:
    /// sidechain keys are stored as a position in this list.
    pub tracks: Vec<TrackState>,
    /// Layers whose sample file resolved nowhere. Their pads are kept.
    pub missing_samples: usize,
    /// Instruments and effects this build does not have. They keep their
    /// places, silent or passing audio through, and save back as they were.
    pub unknown: usize,
    /// Selectors that pointed past the end of a bank that has shrunk.
    pub clamped_selectors: usize,
    /// The file stores its selectors as knob fractions only — see
    /// [`crate::session::FORMAT_VERSION`].
    pub legacy_selectors: bool,
    /// Frozen tracks whose audio was not found: they play live.
    pub missing_frozen: usize,
}

/// Read every track out of `file`. Sample paths are resolved against
/// `session_dir` first — a take lives beside its session — and then the
/// usual chain.
#[must_use]
pub fn restore(file: &SessionFile, session_dir: &Path) -> Restored {
    let mut restored = Restored {
        tracks: Vec::with_capacity(file.tracks.len()),
        missing_samples: 0,
        unknown: 0,
        clamped_selectors: 0,
        legacy_selectors: file.version < session::FORMAT_VERSION,
        missing_frozen: 0,
    };
    let map = std::sync::Arc::new(file.transport.tempo_map());
    let chords = crate::freeze::Followed::of(crate::chords::ChordTrack::from_saved(&file.chords, file.key.as_ref()));
    // One decode per file for the whole open, shared across tracks: a break
    // chopped over the bed, or used by two samplers, comes back as the one
    // buffer it was saved as.
    let mut wavs = crate::sampler::wav::WavCache::new();
    for st in &file.tracks {
        let mut track = restore_track(st, session_dir, &mut wavs, &mut restored);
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
            let frozen = crate::freeze::load(session_dir, Path::new(stored), (rendered_in.as_ref().unwrap_or(&map), followed), &mut wavs);
            if frozen.pcm.is_none() {
                tracing::warn!("track '{}': its frozen audio {stored} was not found — it plays live", st.name);
                restored.missing_frozen += 1;
            }
            track.frozen = Some(frozen);
        }
        restored.tracks.push(track);
    }
    crate::state::clip_link::verify(&mut restored.tracks);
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
    track.monitor = st.monitor;
    track.follow = phosphor_core::midi_fx::Follow::from_u8(st.follow);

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
                notes,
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
            }
        })
        .collect();

    // Pan and the sends are plain values; the chains are lists of effects to
    // build. All are absent from a session written before the insert layer
    // existed, and absent means the defaults.
    track.pan = st.pan;
    track.sends = [st.send_a, st.send_b];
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
    if instrument.plugin().is_some() {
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
    track
}

/// Each keyed track and the track its key names, as the identities `ids`
/// gave the file's tracks — `ids[position]`, `None` where a track was not
/// created.
///
/// Resolved in a pass of its own, after every track exists: a key names
/// another track, and until every track exists there is nothing to name. A
/// key whose track did not load falls back to internal rather than pointing
/// at the wrong track.
#[must_use]
pub fn resolve_keys(file: &SessionFile, ids: &[Option<usize>]) -> Vec<(usize, usize)> {
    let mut keys = Vec::new();
    for (position, st) in file.tracks.iter().enumerate() {
        let (Some(Some(track_id)), Some(key_position)) = (ids.get(position), st.key_track) else {
            continue;
        };
        match ids.get(key_position).copied().flatten() {
            Some(key_id) => keys.push((*track_id, key_id)),
            None => tracing::warn!("track '{}': its sidechain key track did not load", st.name),
        }
    }
    keys
}

/// What a bus strip of `kind` holds after opening a file with `buses` in it:
/// its chain and its level — a send's return, or the master's fader.
///
/// A file with a bus section is the whole truth about these strips, empty
/// chains included. A file with none is a session from before the insert
/// layer, and its buses go back to what a new session starts with — so that
/// opening an old file does not leave the previous session's reverb sitting
/// on the send.
#[must_use]
pub fn bus_strip(buses: Option<&SessionBuses>, kind: TrackKind) -> Option<(Vec<FxInstance>, f32, bool)> {
    let slot = match kind {
        TrackKind::SendA => Some(SendSlot::A),
        TrackKind::SendB => Some(SendSlot::B),
        TrackKind::Master => None,
        TrackKind::Instrument | TrackKind::Audio | TrackKind::Group => return None,
    };
    let (stored, level, muted) = match (buses, slot) {
        (Some(buses), Some(slot)) => {
            let muted = match slot {
                SendSlot::A => buses.mute_a,
                SendSlot::B => buses.mute_b,
            };
            (buses.send(slot).to_vec(), buses.return_level(slot), muted)
        }
        (Some(buses), None) => (buses.master.clone(), buses.master_level, buses.master_muted),
        (None, Some(slot)) => (session::chain_to_session(&crate::fx::bus_default_chain(slot)), 1.0, false),
        // A session from before the bus section: the master at unity and
        // heard, so it plays as loud as it always did.
        (None, None) => (Vec::new(), 1.0, false),
    };
    let (chain, unknown) = session::chain_from_session(&stored);
    if unknown > 0 {
        tracing::warn!("{unknown} bus effect(s) are not in this build \u{2014} kept, passing audio through");
    }
    Some((chain, level, muted))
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
    for (track_id, key_id) in resolve_keys(file, &ids) {
        tracks[track_id].key_source = Some(key_id);
    }
    for (mut group, held) in groups(file, &ids) {
        let id = tracks.len();
        group.mixer_id = Some(id);
        for &member in &held {
            tracks[member].group = Some(id);
        }
        tracks.push(group);
    }
    for mut bus in crate::state::initial_tracks() {
        if let Some((chain, level, muted)) = bus_strip(file.buses.as_ref(), bus.kind) {
            bus.fx_chain = chain;
            bus.volume = level;
            bus.muted = muted;
        }
        tracks.push(bus);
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
