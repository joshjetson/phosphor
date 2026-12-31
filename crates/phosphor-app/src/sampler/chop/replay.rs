//! The replay clip: the notes that play a chop back the way it was
//! recorded.
//!
//! One note per slice, on the slice's key, at the time the slice began in
//! the recording and as long as the slice lasts. Played as it lands, the
//! clip *is* the recording again; then every note is a hit that can be
//! moved, dropped, doubled or swapped for another key — the reason players
//! chop a break in the first place.
//!
//! # Time
//!
//! Seconds become ticks at the tempo the slices play at: the song's now,
//! for a break that plays at its own speed, or the break's own when it is
//! synced and the sampler stretches it onto the song's. Either way this is
//! the one placement under which the replay sounds exactly like the
//! recording. An unsynced break at another tempo still plays right; it only
//! lines up with the song's bars when the song is at its tempo, which is
//! what [`Replay::bars_exact`] is for telling the player.
//!
//! The first slice is time zero, not the recording's first frame: the clip
//! starts on a bar line, and the first hit belongs on it rather than after
//! whatever lead-in the recording had.
//!
//! # Velocity
//!
//! Every note strikes at full velocity. A slice already carries its own
//! loudness — a ghost note's slice is a quiet one — and the sampler scales
//! a voice by its velocity, so a velocity read from the slice's loudness
//! would play a quiet hit quieter again: the replay would not be the
//! recording. At full velocity it is, and turning a note down is turning
//! that hit down, as a player expects.

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;
use phosphor_plugin::sample::SamplePcm;

use crate::sampler::SamplerState;
use crate::state::Clip;
use crate::timeline::place_in_bars;
use phosphor_core::tempo_map::TempoMap;

/// What every replayed note strikes at.
const FULL: u8 = 127;

#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    /// Where on the timeline the clip goes: the first bar at or after the
    /// playhead with room for it.
    pub start_tick: i64,
    /// That bar as a player would call it, counting from one.
    pub bar: i64,
    /// Whole bars, long enough for the last slice to finish.
    pub length_ticks: i64,
    pub notes: Vec<NoteSnapshot>,
    /// How many bars the chop spans at this tempo, unrounded — `1.0` when a
    /// one-bar break is at the song's tempo, `1.33` when it is a 90 BPM bar
    /// in a 120 BPM song: slower playing lasts longer.
    pub bars_exact: f64,
}

impl Replay {
    /// The clip, ready to be placed.
    pub fn clip(&self) -> Clip {
        Clip::of_notes(self.start_tick, self.length_ticks, self.notes.clone())
    }
}

/// The replay of `slices` of `pcm`, landed from pad `first`, at `bpm`, for
/// a track holding `clips` with the playhead at `playhead`, in the bars of
/// `map`. `None` when there is nothing to replay.
pub fn replay(
    pcm: &SamplePcm,
    slices: &[(u64, u64)],
    first: usize,
    bpm: f64,
    playhead: i64,
    clips: &[Clip],
    map: &TempoMap,
) -> Option<Replay> {
    let keys: Vec<usize> = (0..slices.len()).collect();
    let origin = slices.first()?.0;
    let ticks_per_frame =
        bpm.clamp(1.0, 1_000.0) / 60.0 * Transport::PPQ as f64 / f64::from(pcm.sample_rate.max(1.0));
    let to_ticks = |frames: u64| (frames as f64 * ticks_per_frame).round() as i64;
    let notes = notes(slices, &keys, first, |start| to_ticks(start - origin), |(start, end)| to_ticks(end - start));
    let span = notes.iter().map(|n| n.start_tick + n.duration_ticks).max()?;
    let (start_tick, length_ticks) = place_in_bars(clips, playhead, span, map);
    Some(Replay {
        start_tick,
        bar: map.bar_at(start_tick) + 1,
        length_ticks,
        notes,
        bars_exact: span as f64 / map.signature_at(start_tick).bar_ticks() as f64,
    })
}

/// Where a replay of a clip on the timeline goes: over the clip itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Over {
    /// The clip's start and length, in ticks.
    pub start_tick: i64,
    pub length_ticks: i64,
    /// The buffer frame the clip's start is heard at.
    pub origin: u64,
}

/// The replay of `slices` of `pcm` for the clip they were cut from, `over`
/// it: each slice's key from `first` as `keys` has it, each note where its
/// slice was heard in the song — through the tempo map, so a song that
/// changes tempo under the clip replays it exactly too. The slices play at
/// the speed they were recorded, unsynced, as the clip played them.
#[must_use]
pub fn replay_over(pcm: &SamplePcm, slices: &[(u64, u64)], keys: &[usize], first: usize, over: Over, map: &TempoMap) -> Option<Replay> {
    let rate = pcm.sample_rate;
    let at = |frame: u64| crate::state::tick_after_frames(map, over.start_tick, frame.saturating_sub(over.origin) as i64, rate);
    let notes = notes(slices, keys, first, |start| at(start) - over.start_tick, |(start, end)| at(end) - at(start));
    if notes.is_empty() {
        return None;
    }
    let bar_ticks = map.signature_at(over.start_tick).bar_ticks() as f64;
    Some(Replay {
        start_tick: over.start_tick,
        bar: map.bar_at(over.start_tick) + 1,
        length_ticks: over.length_ticks,
        notes,
        bars_exact: over.length_ticks as f64 / bar_ticks,
    })
}

/// One note a slice, on its key, at the time and for the length `start`
/// and `length` give it in ticks, at full velocity.
fn notes(
    slices: &[(u64, u64)],
    keys: &[usize],
    first: usize,
    start: impl Fn(u64) -> i64,
    length: impl Fn((u64, u64)) -> i64,
) -> Vec<NoteSnapshot> {
    slices
        .iter()
        .zip(keys)
        .map(|(&slice, &key)| {
            NoteSnapshot::new(SamplerState::note_of_pad(first + key), FULL, start(slice.0), length(slice).max(1))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::TICKS_PER_BAR;

    const RATE: f32 = 48_000.0;

    /// Two seconds of a steady tone, then silence: loud where asked.
    fn pcm(loud: &[(usize, usize, f32)]) -> SamplePcm {
        let mut data = vec![0.0f32; RATE as usize * 4];
        for &(from, to, gain) in loud {
            for (i, s) in data[from..to].iter_mut().enumerate() {
                *s = gain * (std::f32::consts::TAU * 440.0 * i as f32 / RATE).sin();
            }
        }
        SamplePcm { data, channels: 1, sample_rate: RATE }
    }

    fn c2() -> usize {
        SamplerState::pad_of_note(36).unwrap()
    }

    /// At 120 BPM a beat is half a second: 24,000 frames. Slices a beat
    /// apart replay a beat apart, on keys upward from C2.
    #[test]
    fn each_slice_replays_on_its_key_at_its_own_time() {
        let source = pcm(&[(0, RATE as usize * 2, 0.5)]);
        let slices = [(1_000, 25_000), (25_000, 49_000), (49_000, 97_000)];
        let r = replay(&source, &slices, c2(), 120.0, 0, &[], &TempoMap::default()).unwrap();
        let beat = Transport::PPQ;
        assert_eq!(r.notes.iter().map(|n| n.note).collect::<Vec<_>>(), vec![36, 37, 38]);
        assert_eq!(r.notes.iter().map(|n| n.start_tick).collect::<Vec<_>>(), vec![0, beat, 2 * beat]);
        assert_eq!(r.notes.iter().map(|n| n.duration_ticks).collect::<Vec<_>>(), vec![beat, beat, 2 * beat]);
        assert_eq!(r.length_ticks, TICKS_PER_BAR, "four beats round to one bar");
        assert!((r.bars_exact - 1.0).abs() < 1e-9);
        assert_eq!(r.bar, 1);
    }

    /// A 90 BPM bar lasts 2.67 s, which in a 120 BPM song is a bar and a
    /// third — said, and the clip rounds up to whole bars so it loops on the
    /// bar line.
    #[test]
    fn a_break_at_another_tempo_is_measured_honestly() {
        let source = pcm(&[(0, RATE as usize * 3, 0.5)]);
        let bar_at_90 = (RATE * 60.0 / 90.0 * 4.0) as u64; // 128,000 frames
        let r = replay(&source, &[(0, bar_at_90)], c2(), 120.0, 0, &[], &TempoMap::default()).unwrap();
        assert!((r.bars_exact - 4.0 / 3.0).abs() < 1e-3, "{}", r.bars_exact);
        assert_eq!(r.length_ticks, 2 * TICKS_PER_BAR);
    }

    /// A quiet slice is already quiet: every note strikes at full velocity,
    /// so the sampler plays each slice as loud as it was recorded — a
    /// velocity from its loudness would turn it down twice.
    #[test]
    fn every_slice_replays_at_full_velocity() {
        let source = pcm(&[(0, 24_000, 0.8), (24_000, 48_000, 0.08), (48_000, 72_000, 0.0)]);
        let slices = [(0, 24_000), (24_000, 48_000), (48_000, 72_000)];
        let r = replay(&source, &slices, c2(), 120.0, 0, &[], &TempoMap::default()).unwrap();
        assert!(r.notes.iter().all(|n| n.velocity == FULL), "{:?}", r.notes);
    }

    /// Over its clip: the clip's own place and length, and each note where
    /// its slice was heard through the song's tempo — here a bar at 120 and
    /// a beat in.
    #[test]
    fn a_replay_over_a_clip_lies_where_the_clip_is() {
        let source = pcm(&[(0, RATE as usize * 2, 0.5)]);
        let over = Over { start_tick: TICKS_PER_BAR, length_ticks: TICKS_PER_BAR, origin: 1_000 };
        let slices = [(1_000, 25_000), (25_000, 49_000)];
        let r = replay_over(&source, &slices, &[0, 0], c2(), over, &TempoMap::default()).unwrap();
        assert_eq!((r.start_tick, r.length_ticks, r.bar), (TICKS_PER_BAR, TICKS_PER_BAR, 2));
        assert_eq!(r.notes.iter().map(|n| (n.note, n.start_tick)).collect::<Vec<_>>(), vec![(36, 0), (36, Transport::PPQ)]);
    }

    /// The clip never lands on one already there, and starts on a bar line
    /// at or after the playhead.
    #[test]
    fn it_lands_on_the_next_free_bar() {
        let source = pcm(&[(0, 24_000, 0.5)]);
        let taken = Clip::of_notes(0, TICKS_PER_BAR, Vec::new());
        let r = replay(&source, &[(0, 24_000)], c2(), 120.0, 10, &[taken], &TempoMap::default()).unwrap();
        assert_eq!(r.start_tick, TICKS_PER_BAR);
        assert_eq!(r.bar, 2);
    }

    #[test]
    fn nothing_to_replay_is_none() {
        assert!(replay(&pcm(&[]), &[], c2(), 120.0, 0, &[], &TempoMap::default()).is_none());
    }

    #[test]
    fn the_clip_carries_the_notes() {
        let source = pcm(&[(0, 24_000, 0.5)]);
        let r = replay(&source, &[(0, 24_000)], c2(), 120.0, 0, &[], &TempoMap::default()).unwrap();
        let clip = r.clip();
        assert_eq!((clip.start_tick, clip.length_ticks), (r.start_tick, r.length_ticks));
        assert_eq!(clip.notes, r.notes);
        assert!(clip.has_content);
    }
}
