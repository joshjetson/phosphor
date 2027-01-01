//! How late each path through the mix is, for the engine's delay
//! compensation (`phosphor_core::mixer::compensation`).
//!
//! A path's latency is the latency of the live plugins on it — the
//! instrument, and every plugin insert that is not bypassed (a bypassed
//! plugin is not run, so its delay is not on the path), read from the
//! plugins' homes by their keys, the same lookup the panel draws from —
//! and of the built-ins that delay their sound (`crate::fx::delays`): the
//! pitch shifter, the limiter, the gate looking ahead, the saturator and
//! the vintage sampler. Their delay is worked out from their settings
//! (`crate::fx::latency_of`) and counted bypassed or not, because each takes
//! its own bypass and keeps its delay while off, so a bypass never moves a
//! track in time.

use phosphor_core::mixer::{Latencies, TrackLatency};
use phosphor_core::project::TrackKind;
use phosphor_core::chord_map::ChordMap;
use phosphor_core::tempo_map::TempoMap;

use super::{host, PluginSlot};
use crate::state::{FxInstance, FxType, TrackState};

/// Samples of delay on one path at `rate`: the plugin instrument behind
/// `instrument`, then each slot of `chain` with the live key beside it.
#[must_use]
pub fn path(instrument: Option<u64>, chain: &[FxInstance], keys: impl IntoIterator<Item = Option<u64>>, rate: u32) -> usize {
    of_key(instrument) as usize + chain.iter().zip(keys).map(|(slot, key)| of_instance(slot, key, rate)).sum::<usize>()
}

/// Samples of delay one slot puts on its path at `rate`, with the live
/// plugin behind `key` when it holds one: a plugin its own report, or none
/// while bypassed (it is not run); a built-in what its settings say,
/// bypassed or not.
#[must_use]
pub fn of_instance(slot: &FxInstance, key: Option<u64>, rate: u32) -> usize {
    match slot.fx_type {
        FxType::Plugin(_) if slot.bypass => 0,
        FxType::Plugin(_) => of_key(key) as usize,
        built_in => crate::fx::latency_of(built_in, &slot.params, rate),
    }
}

/// Samples of delay the live plugin behind `key` reported: zero for no
/// plugin, or one not loaded on this thread.
#[must_use]
pub fn of_key(key: Option<u64>) -> u32 {
    key.and_then(host::live::latency).unwrap_or(0)
}

/// The same for the plugin in a slot.
#[must_use]
pub fn of_slot(slot: Option<&PluginSlot>) -> u32 {
    of_key(slot.and_then(|s| s.live))
}

/// What `samples` of a plugin's or a built-in's delay are in the
/// player's words at `rate`: `1.5 ms delay`. The rest of the mix is held
/// back to match, so it is a fact about the effect, not a fault. Short, to
/// fit the bottom bar of a small terminal. `None` when there is none.
#[must_use]
pub fn words(samples: u32, rate: u32) -> Option<String> {
    (samples > 0 && rate > 0).then(|| format!("{:.1} ms delay", f64::from(samples) * 1000.0 / f64::from(rate)))
}

/// Gathers the paths of a mix into what the planner reads, a strip at a
/// time, in whatever order they are built.
///
/// A track in a group reaches the master through the group's inserts as
/// well, so its path is its own latency and its group's. The track, not
/// the group, is held back for it: the group's children then arrive at
/// the group together and the group's output lands with every other path.
/// (A child's sends leave before its group's inserts, so with a late
/// group they reach the buses that much early.)
pub struct Gather<'a> {
    /// The song's tempos and chords, which decide whether a frozen track
    /// plays its audio or, out of date, plays live.
    map: &'a TempoMap,
    chords: &'a ChordMap,
    /// The rate the song plays at, which the built-ins' delays are worked
    /// out at.
    rate: u32,
    latencies: Latencies,
    /// Each track's own latency, the latest a control could make it, and
    /// the group it plays into, until the groups' are known.
    tracks: Vec<(usize, Late, Option<usize>)>,
    /// Each group's own inserts' latency and reach, by its mixer id.
    groups: Vec<(usize, Late)>,
    /// Whether any strip playing live has a built-in whose controls move
    /// its delay. Without one nothing can move and the mix keeps no room.
    movable: bool,
}

/// One strip's own latency, and the latest a turn of a control could make
/// it.
#[derive(Clone, Copy, Default)]
struct Late {
    frames: usize,
    reach: usize,
}

impl std::ops::Add for Late {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self { frames: self.frames + other.frames, reach: self.reach + other.reach }
    }
}

impl<'a> Gather<'a> {
    /// Nothing gathered yet, for a song of `map` and `chords` at `rate`.
    #[must_use]
    pub fn new(map: &'a TempoMap, chords: &'a ChordMap, rate: u32) -> Self {
        Self { map, chords, rate, latencies: Latencies::default(), tracks: Vec::new(), groups: Vec::new(), movable: false }
    }

    /// One strip — a track, a group, a bus or the master — and how late its
    /// own instrument and inserts make it.
    pub fn strip(&mut self, track: &TrackState, frames: usize) {
        // A frozen track playing its frozen audio, rendered already in
        // time, rests its instrument and inserts: nothing on its path is
        // late. One whose audio is missing or out of date plays live.
        let plays_frozen = track.frozen.as_ref().is_some_and(|f| f.audio_for(self.map, self.chords).is_ok());
        let late = if plays_frozen { Late::default() } else { Late { frames, reach: frames + self.headroom(&track.fx_chain) } };
        self.movable |= !plays_frozen && track.fx_chain.iter().any(|slot| crate::fx::delays(slot.fx_type));
        match track.kind {
            TrackKind::Return(slot) => self.latencies.buses[slot.index()] = Some(late.frames),
            TrackKind::Master => self.latencies.master = late.frames,
            TrackKind::Group => self.groups.extend(track.mixer_id.map(|id| (id, late))),
            TrackKind::Instrument | TrackKind::Audio => {
                self.tracks.extend(track.mixer_id.map(|id| (id, late, track.group)));
            }
        }
        if let TrackKind::Return(_) = track.kind {
            self.latencies.reach = self.latencies.reach.max(late.reach);
        }
    }

    /// How much later than now a chain's built-ins could make its path by
    /// a turn of their controls.
    fn headroom(&self, chain: &[FxInstance]) -> usize {
        chain
            .iter()
            .filter(|slot| crate::fx::delays(slot.fx_type))
            .map(|slot| crate::fx::reach_of(slot.fx_type, self.rate) - crate::fx::latency_of(slot.fx_type, &slot.params, self.rate))
            .sum()
    }

    /// What was gathered: each track's whole path to the master, and —
    /// where a control can move a delay — the latest any path could become.
    #[must_use]
    pub fn finish(mut self) -> Latencies {
        let group_of = |id: Option<usize>| id.and_then(|id| self.groups.iter().find(|(g, _)| *g == id)).map_or(Late::default(), |(_, l)| *l);
        let paths: Vec<(usize, Late)> = self.tracks.iter().map(|&(track_id, own, group)| (track_id, own + group_of(group))).collect();
        let reach = paths.iter().map(|(_, late)| late.reach).fold(self.latencies.reach, usize::max);
        self.latencies.reach = if self.movable { reach } else { 0 };
        self.latencies.tracks = paths.into_iter().map(|(track_id, late)| TrackLatency { track_id, frames: late.frames }).collect();
        self.latencies
    }
}

/// Every path of the mix the mirror describes, read through the keys its
/// slots hold — the live plugins on this thread — in a song of `map` and
/// `chords` playing at `rate`.
#[must_use]
pub fn of_mirror(tracks: &[TrackState], map: &TempoMap, chords: &ChordMap, rate: u32) -> Latencies {
    let mut gather = Gather::new(map, chords, rate);
    for track in tracks {
        let instrument = track.plugin.as_ref().and_then(|p| p.live);
        let keys = track.fx_chain.iter().map(|slot| slot.plugin.as_ref().and_then(|p| p.live));
        // A hardware synth that sounds late is a late path like a plugin's,
        // so the rest of the mix waits for it. Only here, for the live mix:
        // a render has no synth on the end of a cable to wait for.
        let hardware = track.external_out().map_or(0, |e| e.hold_back(rate));
        gather.strip(track, path(instrument, &track.fx_chain, keys, rate) + hardware);
    }
    let mut late = gather.finish();
    late.feeds = feeds(tracks);
    late
}

/// The tracks whose instrument feeds the returns itself — a Dream patch
/// whose layers send — and the return slots each feeds, as the engine's
/// controls say: each is held back as its dry sound is.
#[must_use]
pub fn feeds(tracks: &[TrackState]) -> Vec<(usize, u8)> {
    use phosphor_core::dream::{send, MAX_LAYERS};
    use phosphor_core::fx::MAX_RETURNS;
    tracks
        .iter()
        .filter(|t| t.dream_track().is_some())
        .filter_map(|t| {
            let sent = |slot| (0..MAX_LAYERS).any(|layer| t.synth_params.get(send(layer, slot)).is_some_and(|&g| g > 0.0));
            let fed = (0..MAX_RETURNS).filter(|&slot| sent(slot)).fold(0u8, |mask, slot| mask | 1 << slot);
            let id = t.mixer_id?;
            (fed != 0).then_some((id, fed))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(kind: TrackKind, id: usize, group: Option<usize>) -> TrackState {
        let mut track = TrackState::new("t", 0, false, kind, Vec::new());
        track.mixer_id = Some(id);
        track.group = group;
        track
    }

    /// A track in a late group carries the group's latency on its path; the
    /// group itself is held back by nobody.
    #[test]
    fn a_tracks_path_runs_through_its_group() {
        let map = TempoMap::constant(12_000);
        let chords = ChordMap::EMPTY;
        let mut gather = Gather::new(&map, &chords, 48_000);
        gather.strip(&strip(TrackKind::Instrument, 1, Some(9)), 10);
        gather.strip(&strip(TrackKind::Group, 9, None), 30);
        gather.strip(&strip(TrackKind::Audio, 2, None), 5);
        gather.strip(&strip(TrackKind::Return(phosphor_core::fx::ReturnSlot::at(0)), 3, None), 7);
        let late = gather.finish();
        let paths: Vec<_> = late.tracks.iter().map(|t| (t.track_id, t.frames)).collect();
        assert_eq!(paths, [(1, 40), (2, 5)], "the group's own strip has no line of its own");
        assert_eq!(late.buses[..2], [Some(7), None], "a slot no return holds is not a path");
    }

    /// A pitch shifter is on its path at its mode's delay, bypassed or not:
    /// it keeps its delay while off. Every other built-in but the limiter
    /// adds nothing, so a song with neither plans exactly as it always did.
    #[test]
    fn a_pitch_shifter_is_on_its_path_bypassed_or_not() {
        use crate::state::FxType;
        let slot = |fx_type: FxType| FxInstance::new(fx_type, crate::fx::default_params(fx_type));
        let mut chain = vec![slot(FxType::Eq), slot(FxType::PitchShifter), slot(FxType::Delay)];
        let late = crate::fx::latency_of(FxType::PitchShifter, &chain[1].params, 48_000);
        assert!(late > 0);
        assert_eq!(path(None, &chain, [None; 3], 48_000), late);
        chain[1].bypass = true;
        assert_eq!(path(None, &chain, [None; 3], 48_000), late, "bypassed, it keeps its delay");
        let plain: Vec<FxInstance> = FxType::ALL.iter().filter(|&&t| !crate::fx::delays(t)).map(|&t| slot(t)).collect();
        assert_eq!(path(None, &plain, vec![None; plain.len()], 48_000), 0, "every other built-in is zero");
    }

    /// A limiter is on its path at its one delay, bypassed or not, and the
    /// mix keeps no more room for it than that: nothing it has can move it.
    #[test]
    fn a_limiter_is_on_its_path_and_never_moves() {
        use crate::state::FxType;
        let late = crate::fx::latency_of(FxType::Limiter, &[], 48_000);
        assert_eq!(late, 309);
        let mut lim = FxInstance::new(FxType::Limiter, crate::fx::default_params(FxType::Limiter));
        assert_eq!(path(None, std::slice::from_ref(&lim), [None], 48_000), late);
        lim.bypass = true;
        assert_eq!(path(None, std::slice::from_ref(&lim), [None], 48_000), late, "bypassed, it keeps its delay");
        let (map, chords) = (TempoMap::constant(12_000), ChordMap::EMPTY);
        let mut track = strip(TrackKind::Instrument, 1, None);
        track.fx_chain.push(lim);
        let mut gather = Gather::new(&map, &chords, 48_000);
        gather.strip(&track, late);
        let planned = gather.finish();
        assert_eq!(planned.reach, late, "the room kept is the delay it has");
    }

    /// A pitch shifter in tape mode makes its path late by tape's delay,
    /// and could make it as late as clean's: the mix keeps room for that,
    /// so a turn of the mode re-times the mix with sound already there. The
    /// shifter crosses between its modes in the very time a line crosses
    /// between its delays, so the two move as one.
    #[test]
    fn a_pitch_shifter_s_path_keeps_room_for_its_slowest_mode() {
        use crate::state::FxType;
        let map = TempoMap::constant(12_000);
        let chords = ChordMap::EMPTY;
        let mut track = strip(TrackKind::Instrument, 1, None);
        track.fx_chain.push(FxInstance::new(FxType::PitchShifter, crate::fx::default_params(FxType::PitchShifter)));
        let tape = crate::fx::latency_of(FxType::PitchShifter, &track.fx_chain[0].params, 48_000);
        let mut gather = Gather::new(&map, &chords, 48_000);
        gather.strip(&track, tape);
        gather.strip(&strip(TrackKind::Audio, 2, None), 0);
        let late = gather.finish();
        assert_eq!(late.tracks[0].frames, tape);
        assert_eq!(late.reach, phosphor_dsp::fx::pitch::most_latency(48_000.0));
        assert!(late.reach > tape);
        assert_eq!(phosphor_dsp::fx::pitch::MODE_SECONDS, phosphor_core::mixer::RETIME_SECONDS);
    }

    /// A frozen track playing its audio has nothing late on its path; one
    /// whose audio is out of date plays live, plugins and all.
    #[test]
    fn a_frozen_track_is_late_only_when_it_plays_live() {
        use std::sync::Arc;
        let rendered = Arc::new(TempoMap::constant(12_000));
        let pcm = phosphor_plugin::sample::SamplePcm { data: vec![0.0; 8], channels: 2, sample_rate: 44_100.0 };
        let mut track = strip(TrackKind::Instrument, 1, None);
        track.frozen = Some(crate::freeze::Frozen::new(
            "song.samples/freeze/t.wav".into(),
            Some(Arc::new(pcm)),
            Arc::clone(&rendered),
            None,
        ));
        let chords = ChordMap::EMPTY;
        let late = |map: &TempoMap| {
            let mut gather = Gather::new(map, &chords, 48_000);
            gather.strip(&track, 64);
            gather.finish().tracks[0].frames
        };
        assert_eq!(late(&rendered), 0, "frozen, nothing on the path is late");
        assert_eq!(late(&TempoMap::constant(9_000)), 64, "out of date, it plays live");
    }
}
