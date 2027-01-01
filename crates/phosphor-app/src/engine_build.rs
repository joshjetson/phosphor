//! A song, told to a mixer: tracks in, [`MixerCommand`]s out.
//!
//! The one place the order of a mixer's build is written down. A session
//! load, an undo that brings a track back, a duplicated track and an export
//! all have to put the same song into a mixer, and they used to do it as
//! three hand-written sequences of sends that had already drifted apart. Now
//! each of them asks this module for the commands and sends them wherever
//! its mixer is: the live one's channel, or an offline mixer of its own (see
//! [`crate::render`]).
//!
//! Pure: nothing here sends anything, owns a channel or touches the screen.
//! What a frontend has to do *about* a build — attach the meters of the
//! effects it built, say that an effect is missing — comes back as a value.
//!
//! # The order
//!
//! Per instrument track: `AddTrack` → `SetInstrument` → the panel → clips →
//! insert chain → MIDI effects → pan, sends and key → the sequencer's eight
//! patterns → the sampler's child and pads → the LFOs. An audio track is the same with
//! nothing in its slot and recordings on its clips. Then, for the live load, the
//! sidechain keys once every track exists (see [`keys`]), and last the buses
//! and the master. The mixer applies commands strictly in
//! the order they were sent, so this order is also the order the audio
//! thread sees.

use std::sync::Arc;

use phosphor_core::fx::FxTarget;
use phosphor_core::mixer::{Compensation, MixerCommand};
use phosphor_dsp::fx::channel_eq::EqSettings;

use crate::plugins::latency;
use phosphor_core::project::{TrackHandle, TrackKind};
use phosphor_core::tempo_map::TempoMap;

use crate::plugins::PluginSlot;
use crate::sampler::{PadSource, SamplerState, NUM_PADS};
use crate::sequencer::SequencerState;
use crate::state::{Clip, FxInstance, FxType, InstrumentType, MidiFxInstance, TrackState};

/// Where the commands of a build are collected.
pub type Commands = Vec<MixerCommand>;

/// What putting a chain on a strip leaves for the mirror to do.
///
/// The effects are built here, so their gain-reduction meters come from
/// here: the panel has to watch the effect that is actually in the signal
/// path. A slot whose effect cannot be made — a plugin that is not
/// installed, a name a newer build wrote — keeps its place with a stand-in
/// that passes audio through, so the slots stay numbered as the mirror
/// numbers them, and is counted so the frontend can say so.
#[derive(Default)]
pub struct ChainBuilt {
    /// One per slot, in slot order.
    pub meters: Vec<crate::state::Meters>,
    /// One per slot: the key of a plugin's live half, for the mirror to
    /// read its state back from.
    pub keys: Vec<Option<u64>>,
    /// Slots standing in for an effect that could not be made.
    pub missing: usize,
}

/// A handle carrying the track's mute, solo, arm and fader — and nothing
/// else of the live one's.
///
/// An offline mixer must never share a live handle: its meters, its
/// sequencer playhead and every switch the player flips during an export
/// would leak between the two engines. The values are read from the mirror,
/// which is what the live handle is synced from (`TrackState::sync_to_audio`).
#[must_use]
pub fn fresh_handle(track: &TrackState, id: usize) -> Arc<TrackHandle> {
    let handle = Arc::new(TrackHandle::new(id, track.kind));
    track.write_switches(&handle);
    handle
}

/// A new track: the strip, of the kind its handle names, then the
/// instrument in its slot — none on an audio track, and a plugin built from
/// the state in `plugin`. A plugin that loaded answers with the key of its
/// live half, for the mirror to keep.
pub fn head(
    track_id: usize,
    handle: Arc<TrackHandle>,
    instrument: Option<InstrumentType>,
    plugin: Option<&PluginSlot>,
    out: &mut Commands,
) -> Option<u64> {
    out.push(MixerCommand::AddTrack { kind: handle.kind, handle });
    let instrument = instrument?;
    let (instrument, key) = match instrument.plugin() {
        Some(id) => {
            let built = crate::plugins::build::instrument(id, plugin);
            (built.engine, built.key)
        }
        None => (crate::instrument::build_plugin(instrument), None),
    };
    out.push(MixerCommand::SetInstrument { track_id, instrument });
    key
}

/// Whether a slot is told its panel control by control. A built-in always
/// is. A plugin built from saved state of its own is not — that state holds
/// every control and is the truth, so the panel is read back from the
/// plugin instead, and a plugin with thousands of controls is not told each
/// one again. A plugin with no saved state (never captured, or one that
/// saves none) is told its panel like a built-in; a name with no plugin
/// behind it (no slot at all) has nothing to tell.
fn takes_panel(plugin: Option<crate::plugins::PluginId>, slot: Option<&PluginSlot>) -> bool {
    plugin.is_none() || slot.is_some_and(|s| s.state.is_empty())
}

/// A whole panel into a track's plugin slot, one control at a time — see
/// [`takes_panel`] for when.
pub fn params(track_id: usize, params: &[f32], out: &mut Commands) {
    out.extend(params.iter().enumerate().map(|(param_index, &value)| {
        MixerCommand::SetParameter { track_id, param_index, value }
    }));
}

/// Every clip, created and then filled, in the mirror's order — the order
/// the mixer's clip indices follow.
pub fn clips(track_id: usize, clips: &[Clip], map: &TempoMap, out: &mut Commands) {
    for (clip_index, clip) in clips.iter().enumerate() {
        new_clip(track_id, clip_index, clip, map, out);
    }
}

/// One clip, new at the end of a track's list: created, then filled —
/// its groove swung on `map`, the song's.
pub fn new_clip(track_id: usize, clip_index: usize, clip: &Clip, map: &TempoMap, out: &mut Commands) {
    out.push(MixerCommand::CreateClip {
        track_id,
        start_tick: clip.start_tick,
        length_ticks: clip.length_ticks,
    });
    out.push(MixerCommand::UpdateClip { track_id, clip_index, events: clip.events_for_audio(map) });
    clip_audio(track_id, clip_index, clip, out);
}

/// The runs of razor pieces among a track's clips, told to clips the engine
/// has just made — which know none — so the audio thread reads each run's
/// ends rather than walking its pieces. Clips alone need no word.
pub fn clip_runs(track_id: usize, clips: &[Clip], map: &phosphor_core::tempo_map::TempoMap, out: &mut Commands) {
    for (clip_index, run) in crate::state::audio_fade::runs(clips, map).into_iter().enumerate() {
        if run.is_some() {
            out.push(MixerCommand::SetClipRun { track_id, clip_index, run });
        }
    }
}

/// What an audio clip plays, when this clip is one. A take whose file is
/// missing sends nothing to play, so the clip keeps its place in silence.
pub fn clip_audio(track_id: usize, clip_index: usize, clip: &Clip, out: &mut Commands) {
    if let Some(audio) = &clip.audio {
        out.push(MixerCommand::SetClipAudio { track_id, clip_index, audio: audio.engine() });
    }
}

/// A whole insert chain onto a strip.
///
/// Built here, on whatever thread asks, and handed over whole — nothing is
/// ever built on the audio thread. A plugin is built from its saved state,
/// which holds its controls; a built-in is told each of its own.
pub fn chain(target: FxTarget, chain: &[FxInstance], out: &mut Commands) -> ChainBuilt {
    let mut built = ChainBuilt::default();
    for instance in chain {
        let mut key = None;
        let effect = match instance.fx_type {
            FxType::Plugin(id) => {
                let mut plugin = crate::plugins::build::effect(id, instance.plugin.as_ref());
                built.missing += usize::from(plugin.key.is_none());
                key = plugin.key;
                if takes_panel(Some(id), instance.plugin.as_ref()) {
                    for (index, &value) in instance.params.iter().enumerate() {
                        plugin.engine.set_parameter(index, value);
                    }
                }
                plugin.engine
            }
            _ => match builtin_effect(instance) {
                Some(effect) => effect,
                None => {
                    built.missing += 1;
                    Box::new(crate::plugins::missing::MissingEffect)
                }
            },
        };
        let slot = built.meters.len();
        built.meters.push(crate::state::Meters::of(effect.as_ref()));
        built.keys.push(key);
        out.push(MixerCommand::AddFx { target, slot, effect });
        if instance.bypass {
            out.push(MixerCommand::SetFxBypass { target, slot, bypass: true });
        }
        // A slot's sidechain key goes with it: only a track's slots take one.
        if let (FxTarget::Track(track_id), Some(_)) = (target, instance.key.source) {
            sidechain_key(track_id, slot, &instance.key, out);
        }
    }
    built
}

/// A built-in effect at a slot's settings, or `None` for a plugin or an
/// effect this build cannot make — every chain's built-ins are made here,
/// a track's and a circle's alike.
#[must_use]
pub fn builtin_effect(instance: &FxInstance) -> Option<Box<dyn phosphor_core::fx::Effect>> {
    let mut effect = crate::fx::build(instance.fx_type)?;
    for (index, &value) in instance.params.iter().enumerate() {
        effect.set_parameter(index, value);
    }
    Some(effect)
}

/// A slot of a chain that plays beside a strip's — a circle's, a Dream
/// layer's — as its effect, not yet started, and the meters that effect
/// publishes to. A slot this build cannot make passes the sound through,
/// so the slots stay numbered as the mirror numbers them.
#[must_use]
pub fn slot_effect(instance: &FxInstance) -> (Box<dyn phosphor_core::fx::Effect>, crate::state::Meters) {
    let effect = builtin_effect(instance).unwrap_or_else(|| Box::new(crate::plugins::missing::MissingEffect));
    let meters = crate::state::Meters::of(effect.as_ref());
    (effect, meters)
}

/// One MIDI effect, with its progression and its bypass switch.
pub fn midi_fx_slot(track_id: usize, slot: usize, instance: &MidiFxInstance, out: &mut Commands) {
    let Some(mut fx) = phosphor_core::midi_fx::build_midi_fx(instance.fx_type.key()) else {
        return;
    };
    for (index, &value) in instance.params.iter().enumerate() {
        fx.set_parameter(index, value);
    }
    out.push(MixerCommand::AddMidiFx { track_id, slot, fx });
    if !instance.custom_chords.is_empty() {
        out.push(MixerCommand::SetMidiFxProgression {
            track_id,
            slot,
            chords: instance.custom_chords.clone(),
        });
    }
    if instance.bypass {
        out.push(MixerCommand::SetMidiFxBypass { track_id, slot, bypassed: true });
    }
}

/// A return's own routing: its pan, and whether it takes its sends from
/// before the tracks' faders.
#[must_use]
pub fn return_routing(slot: phosphor_core::fx::ReturnSlot, track: &TrackState) -> MixerCommand {
    MixerCommand::SetReturn { slot, pan: track.pan, pre_fader: track.pre_fader }
}

/// Strip `track`'s channel EQ told to the engine: built and installed the
/// first time the strip needs one, its controls after — a knob turned, a
/// switch thrown, an undo. A flat strip that has none needs none, so a song
/// nobody turned an EQ on sends what it always sent. The master has none.
pub fn channel_eq(track: &TrackState, out: &mut Commands) {
    use crate::fx::channel_eq::{settings_param, ChannelEqFx, PARAM_COUNT};
    let (Some(target), Some(handle)) = (track.fx_target().filter(|_| !track.is_master()), track.handle.as_deref()) else {
        return;
    };
    if handle.channel.load(std::sync::atomic::Ordering::Relaxed) {
        for param in 0..PARAM_COUNT {
            out.push(MixerCommand::SetChannelParam { target, param, value: settings_param(&track.eq, param) });
        }
    } else if track.eq != EqSettings::FLAT {
        handle.channel.store(true, std::sync::atomic::Ordering::Relaxed);
        out.push(MixerCommand::AddChannel { target, effect: Box::new(ChannelEqFx::new(track.eq)) });
    }
}

/// A strip being built: a new engine strip has no channel EQ, so it gets
/// one only where its EQ is turned. A render built from the live song's
/// strips marks their handles the same way; at worst a flat strip's next
/// turn installs a fresh EQ over a sleeping one, which sounds the same.
fn fresh_eq(track: &TrackState, out: &mut Commands) {
    if let Some(handle) = track.handle.as_deref() {
        handle.channel.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    channel_eq(track, out);
}

/// Pan, every send and the group it plays into. The sidechain keys are
/// the slots', and go with the chain ([`chain`]).
pub fn routing(track_id: usize, track: &TrackState, out: &mut Commands) {
    out.push(MixerCommand::SetPan { track_id, pan: track.pan });
    out.push(MixerCommand::SetSends { track_id, gains: track.sends });
    // A fresh strip plays to the master, so only a membership is news.
    if let Some(group) = track.group {
        out.push(MixerCommand::SetGroup { track_id, group: Some(group) });
    }
}

/// Where a frozen track's music ends — its last clip's end — past which a
/// stop lets its frozen audio ring out. Never, for a track whose patterns
/// run: live, they would go on playing.
fn ring_from(track: &TrackState) -> i64 {
    let patterns = track.sequencer.as_deref().is_some_and(crate::sequencer::SequencerState::is_playing);
    let end = track.clips.iter().filter(|c| c.sounds()).map(|c| c.start_tick + c.length_ticks).max();
    end.filter(|_| !patterns).unwrap_or(i64::MAX)
}

/// Which audio the engine plays for which frozen track: (track id, the
/// audio's address). What [`frozen`] last told it.
pub type FrozenHeld = Vec<(usize, usize)>;

/// Every frozen track's audio for a song of `map` — or, where it is
/// missing or out of date, none, and the track plays live — told to an
/// engine that already plays `held`: only what differs is sent, so a tempo
/// nudge or a track rebuilt does not restart audio that is playing on.
/// A fresh engine holds nothing. Returns what the engine holds after.
pub fn frozen(
    tracks: &[TrackState],
    map: &phosphor_core::tempo_map::TempoMap,
    chords: &phosphor_core::chord_map::ChordMap,
    held: &[(usize, usize)],
    out: &mut Commands,
) -> FrozenHeld {
    let mut now = FrozenHeld::new();
    for track in tracks {
        let Some(track_id) = track.mixer_id else { continue };
        let region = track.frozen.as_ref().and_then(|f| f.region_for(map, chords).ok());
        let address = region.as_ref().and_then(|r| r.audio.as_ref()).map(|a| Arc::as_ptr(&a.pcm) as usize);
        let had = held.iter().find(|(id, _)| *id == track_id).map(|&(_, a)| a);
        if address != had {
            out.push(MixerCommand::SetFrozen { track_id, region, ring_from: ring_from(track) });
        }
        if let Some(address) = address {
            now.push((track_id, address));
        }
    }
    now
}

/// A group's strip: the strip with nothing in its slot, its inserts, its
/// pan and sends. Its tracks name it in their own routing.
pub fn group(track: &TrackState, out: &mut Commands) -> ChainBuilt {
    let (Some(track_id), Some(handle), Some(target)) = (track.mixer_id, track.handle.clone(), track.fx_target()) else {
        return ChainBuilt::default();
    };
    head(track_id, handle, None, None, out);
    let built = chain(target, &track.fx_chain, out);
    routing(track_id, track, out);
    fresh_eq(track, out);
    crate::lfo::commands(track, out);
    crate::envelope::commands(track, out);
    built
}

/// All eight of a sequencer's patterns.
pub fn patterns(track_id: usize, state: &SequencerState, out: &mut Commands) {
    out.extend(
        crate::sequencer::pattern_syncs(track_id, state, crate::sequencer::ops::SeqEffect::all_slots())
            .map(crate::sequencer::PatternSync::command),
    );
}

/// The sampler's one child instrument with its whole panel, or none. A
/// wavetable child is built holding its tables, there being no road to
/// hand them to it once it is inside the sampler.
pub fn sampler_child(track_id: usize, child: Option<&PadSource>, out: &mut Commands) {
    out.push(MixerCommand::SetSamplerChild {
        track_id,
        child: child.map(|c| {
            let mut plugin = crate::instrument::build_plugin(c.instrument);
            if c.instrument == InstrumentType::Wavetable {
                crate::wavetable::equip(plugin.as_mut(), &c.params);
            }
            plugin
        }),
    });
    for (param_index, &value) in child.iter().flat_map(|c| c.params.iter()).enumerate() {
        out.push(MixerCommand::SetSamplerChildParam { track_id, param_index, value });
    }
}

/// `pads` exactly as `state` has them. Every pad is a key on the bed
/// (`< NUM_PADS`); one that is not has nothing to send and is skipped.
///
/// One pad on its own pair of commands — the commonest edit there is, every
/// knob turn in pads mode — and two or more as one range, which the mixer
/// charges for what it carries.
pub fn sampler_pads(track_id: usize, state: &SamplerState, pads: &[usize], out: &mut Commands) {
    debug_assert!(pads.iter().all(|&pad| pad < NUM_PADS), "a pad off the bed: {pads:?}");
    match *pads {
        [] => {}
        [pad] => {
            let Some(engine) = state.engine_pad(pad) else { return };
            out.push(MixerCommand::SetSamplerPad {
                track_id,
                pad: pad as u8,
                config: engine.config,
                layers: engine.layers,
            });
            out.push(MixerCommand::SetSamplerPhrases { track_id, pad: pad as u8, phrases: engine.phrases });
        }
        _ => {
            let carried = pads
                .iter()
                .filter_map(|&pad| {
                    let engine = state.engine_pad(pad)?;
                    Some((pad as u8, engine.config, engine.layers, engine.phrases))
                })
                .collect();
            out.push(MixerCommand::SetSamplerRange { track_id, pads: carried });
        }
    }
}

/// Everything a fresh sampler engine could be sounding: the child first —
/// a fresh sampler has none, and a phrase with no child is silently inert —
/// then every pad either mode plays.
pub fn sampler(track_id: usize, state: &SamplerState, out: &mut Commands) {
    sampler_child(track_id, state.child.as_ref(), out);
    sampler_pads(track_id, state, &state.sounding_pads(), out);
}

/// Everything an instrument track carries after its `head`, in the order
/// this module's header gives.
///
/// The slots' sidechain keys go out with the chain. That is all an
/// offline build needs ([`song`]); the live load sets its tracks' keys only
/// after building them, so it sends them in a pass of its own — [`keys`].
pub fn body(track: &TrackState, map: &TempoMap, out: &mut Commands) -> ChainBuilt {
    let (Some(track_id), Some(target)) = (track.mixer_id, track.fx_target()) else {
        return ChainBuilt::default();
    };
    if takes_panel(track.instrument_type.and_then(InstrumentType::plugin), track.plugin.as_ref()) {
        params(track_id, &track.synth_params, out);
    }
    // A wavetable synth plays the tables it is handed, never the ones its
    // panel names on its own.
    if track.instrument_type == Some(InstrumentType::Wavetable) {
        crate::wavetable::deliver(track_id, track, out);
    }
    clips(track_id, &track.clips, map, out);
    let built = chain(target, &track.fx_chain, out);
    for (slot, instance) in track.midi_fx.iter().enumerate() {
        midi_fx_slot(track_id, slot, instance, out);
    }
    routing(track_id, track, out);
    fresh_eq(track, out);
    if let Some(state) = track.sequencer.as_deref() {
        patterns(track_id, state, out);
    }
    if let Some(state) = track.engine_sampler() {
        sampler(track_id, state, out);
    }
    // A Dream track's patch, into the host its head built empty. No ports
    // here: the front end hands a hardware layer its port once it is open.
    if let Some(dream) = track.dream_track() {
        out.push(crate::dream::build::command(track_id, dream, &crate::dream::build::no_routes).0);
    }
    // Last, once every control an LFO or a lane can be on exists.
    crate::lfo::commands(track, out);
    crate::envelope::commands(track, out);
    built
}

/// Every slot's sidechain key, once every track it could name exists.
pub fn keys(tracks: &[TrackState], out: &mut Commands) {
    for track in tracks {
        let Some(track_id) = track.mixer_id else { continue };
        for (slot, key) in crate::sidechain::keys_of(track).filter(|(_, key)| key.source.is_some()) {
            sidechain_key(track_id, slot, key, out);
        }
    }
}

/// One slot's sidechain key: the track it names, then the pad of that
/// track's instrument when it names one. The pad's buffers are built with
/// the command (`TrackShape::built`), off the audio thread.
pub fn sidechain_key(track_id: usize, slot: usize, key: &crate::sidechain::SlotKey, out: &mut Commands) {
    out.push(MixerCommand::SetKeySource { track_id, slot, source: key.source });
    if let Some(pad) = key.pad.filter(|_| key.source.is_some()) {
        out.push(MixerCommand::SetKeyPad { track_id, slot, pad: Some(pad), taps: None });
    }
}

/// A whole song into an empty mixer: every instrument and audio track and
/// every group,
/// then the buses and the master with their chains.
///
/// No pass of [`keys`]: each track's routing already carries its key, and
/// the mixer resolves a key to a track every block, so a key naming a
/// track built a moment later is no different. The live load needs the
/// pass only because its tracks get their keys after they are built.
///
/// The tracks are taken as they are — ids, handles and all — so the caller
/// decides whose handles these are. [`crate::render`] gives every track a
/// [`fresh_handle`] first. `map` and `chords` are the song's, which
/// decide whether a frozen track's plugins are on its path; `rate` is the
/// mixer's, which a built-in's delay is counted in.
pub fn song(
    tracks: &[TrackState],
    map: &phosphor_core::tempo_map::TempoMap,
    chords: &phosphor_core::chord_map::ChordMap,
    rate: u32,
) -> Commands {
    let mut out = Commands::new();
    // In the order the live engine made them — mixer ids are handed out
    // in turn — so the groups go into the master in the same order a song
    // played live sums them.
    let mut late = latency::Gather::new(map, chords, rate);
    let mut groups: Vec<&TrackState> = tracks.iter().filter(|t| t.is_group()).collect();
    groups.sort_by_key(|t| t.mixer_id);
    for track in groups {
        let built = group(track, &mut out);
        late.strip(track, latency::path(None, &track.fx_chain, built.keys, rate));
    }
    for track in tracks.iter().filter(|t| !t.is_bus() && !t.is_group()) {
        let (Some(track_id), Some(handle)) = (track.mixer_id, track.handle.clone()) else {
            continue;
        };
        // An instrument track with nothing in its slot is one this build
        // could not make; an audio track has nothing there by design.
        if track.kind == TrackKind::Instrument && track.instrument_type.is_none() {
            continue;
        }
        let instrument = head(track_id, handle, track.instrument_type, track.plugin.as_ref(), &mut out);
        let built = body(track, map, &mut out);
        if track.is_audio() {
            clip_runs(track_id, &track.clips, map, &mut out);
        }
        late.strip(track, latency::path(instrument, &track.fx_chain, built.keys, rate));
    }
    for bus in tracks.iter().filter(|t| t.is_bus()) {
        let (Some(handle), Some(target)) = (bus.handle.clone(), bus.fx_target()) else { continue };
        out.push(MixerCommand::AddTrack { kind: bus.kind, handle });
        // A return panned or taking its sends before the faders says so; one
        // that does neither is what a new slot already is.
        if let Some(slot) = bus.return_slot().filter(|_| bus.pan != 0.0 || bus.pre_fader) {
            out.push(return_routing(slot, bus));
        }
        fresh_eq(bus, &mut out);
        let built = chain(target, &bus.fx_chain, &mut out);
        late.strip(bus, latency::path(None, &bus.fx_chain, built.keys, rate));
    }
    // Read from the plugins just built, on this thread — their home — so a
    // render compensates for exactly what it plays.
    // A mix with no latency asks for no compensation, and is the same
    // commands it always was.
    let mut late = late.finish();
    late.feeds = latency::feeds(tracks);
    if late.is_late() {
        out.push(MixerCommand::SetCompensation(Box::new(Compensation::plan(&late))));
    }
    out
}
