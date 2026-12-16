//! Where things go on the timeline: bars, and the next place a new clip fits.
//!
//! Shared by everything that writes a clip it made itself — a sequencer
//! bounce, a chop's replay clip — and by the loop editor's grid, so there is
//! one bar length and one answer to "where does this go" in the crate.

use phosphor_core::project::TrackKind;
use phosphor_core::transport::Transport;

use crate::state::{Clip, TrackState};

/// One bar in ticks, 4/4 — the transport has no time signature to ask.
pub const TICKS_PER_BAR: i64 = Transport::PPQ * 4;

/// `ticks` rounded up to a whole number of bars.
///
/// Written out rather than `i64::div_ceil`, which is still unstable at this
/// project's minimum supported Rust version.
pub fn bars_covering(ticks: i64) -> i64 {
    (ticks + TICKS_PER_BAR - 1).div_euclid(TICKS_PER_BAR)
}

/// The first bar line at or after `tick`.
pub fn bar_at_or_after(tick: i64) -> i64 {
    bars_covering(tick.max(0)) * TICKS_PER_BAR
}

/// The first bar line at or after `playhead` where a clip `length` ticks long
/// fits between the clips already on the track.
///
/// Bar-aligned because a bounce is a bar of music and a player is going to
/// want it lined up with the rest of them; searched rather than assumed
/// because writing a clip on top of another one produces a track state
/// nothing else in the application knows how to draw or play.
#[must_use]
pub fn next_free_bar(clips: &[Clip], playhead: i64, length: i64) -> i64 {
    let length = length.max(1);
    let mut start = bar_at_or_after(playhead);

    // Bounded: each step past an occupied bar moves the candidate to the end
    // of the clip that blocked it, so the search visits each clip once at
    // most, and the `+1` guarantees forward progress even on a clip of no
    // length.
    for _ in 0..=clips.len() {
        let end = start + length;
        let blocker = clips
            .iter()
            .filter(|c| c.start_tick < end && c.start_tick + c.length_ticks.max(1) > start)
            .map(|c| c.start_tick + c.length_ticks.max(1))
            .max();
        match blocker {
            Some(after) => start = bar_at_or_after(after.max(start + 1)),
            None => return start,
        }
    }
    start
}

/// Where the song ends: the tick the last sounding clip ends on.
///
/// A clip sounds when it has a note that is not muted, or a take whose
/// audio is there; an empty clip, one holding only controller moves, or a
/// recording whose file is missing, is not music to wait for. A song of
/// patterns alone — sequencers running, no clips — ends after one pass of
/// the longest of them, chain and repeats included. A song with nothing in
/// it has no end, and the caller says so rather than writing silence.
///
/// One answer for everything that needs the length of the song, so that an
/// export, a freeze and a brace around "the whole song" cannot disagree
/// about where it stops.
#[must_use]
pub fn song_end(tracks: &[TrackState]) -> Option<i64> {
    let instruments = || tracks.iter().filter(|t| t.kind == TrackKind::Instrument);
    let clips = tracks
        .iter()
        .filter(|t| !t.is_bus())
        .flat_map(|t| t.clips.iter())
        .filter(|c| c.sounds())
        .map(|c| c.start_tick + c.length_ticks)
        .max();
    clips.or_else(|| {
        instruments()
            .filter_map(|t| t.sequencer.as_deref())
            .filter(|s| s.is_playing())
            .map(crate::sequencer::SequencerState::pass_ticks)
            .max()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(start_tick: i64, length_ticks: i64) -> Clip {
        Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick,
            length_ticks,
            notes: Vec::new(),
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
        }
    }

    #[test]
    fn a_new_clip_lands_on_a_bar_line_at_or_after_the_playhead() {
        assert_eq!(next_free_bar(&[], 0, 3840), 0);
        assert_eq!(next_free_bar(&[], 1, 3840), 3840);
        assert_eq!(next_free_bar(&[], 3840, 3840), 3840);
        assert_eq!(next_free_bar(&[], 3841, 3840), 7680);
        assert_eq!(next_free_bar(&[], -500, 3840), 0);
    }

    /// Never on top of a clip that is already there: two overlapping clips on
    /// one track is a position the rest of the application has no meaning
    /// for.
    #[test]
    fn a_new_clip_never_lands_on_a_clip_that_is_already_there() {
        let occupied = [clip(0, 3840), clip(3840, 3840)];
        assert_eq!(next_free_bar(&occupied, 0, 3840), 7680);

        // A gap that is big enough gets used.
        let gap = [clip(0, 3840), clip(7680, 3840)];
        assert_eq!(next_free_bar(&gap, 0, 3840), 3840);

        // A gap that is not big enough does not.
        assert_eq!(next_free_bar(&gap, 0, 3840 * 2), 11_520);
    }

    /// The search terminates whatever it is given, including clips of no
    /// length and clips out of order.
    #[test]
    fn the_search_for_a_free_bar_terminates() {
        let awkward = [clip(7680, 0), clip(0, 1), clip(3840, 100_000), clip(0, 3840)];
        let found = next_free_bar(&awkward, 0, 3840);
        assert_eq!(found % TICKS_PER_BAR, 0);
        assert!(found >= 103_840);
    }

    // ── Where the song ends ──

    fn note(start_tick: i64, muted: bool) -> phosphor_core::clip::NoteSnapshot {
        phosphor_core::clip::NoteSnapshot { note: 60, velocity: 100, start_tick, duration_ticks: 480, muted }
    }

    fn track_with(clips: Vec<Clip>) -> TrackState {
        TrackState::new("t", 0, false, TrackKind::Instrument, clips)
    }

    fn drum_sequencer() -> TrackState {
        let mut track = track_with(Vec::new());
        track.instrument_type = Some(crate::state::InstrumentType::DrumRack);
        track.sequencer = Some(Box::new(crate::sequencer::SequencerState::new(
            crate::state::InstrumentType::DrumRack,
        )));
        track
    }

    /// The end of the last clip with a note that sounds — not the last note,
    /// and not an empty or all-muted clip further on.
    #[test]
    fn the_song_ends_where_its_last_sounding_clip_ends() {
        let mut sounding = clip(3840, 7680);
        sounding.notes = vec![note(0, false)];
        let mut silent = clip(30_000, 3840);
        silent.notes = vec![note(0, true)];
        let empty = clip(50_000, 3840);
        let mut early = clip(0, 3840);
        early.notes = vec![note(100, false)];
        let tracks = vec![track_with(vec![early]), track_with(vec![sounding, silent, empty])];
        assert_eq!(song_end(&tracks), Some(3840 + 7680));
    }

    /// Patterns alone: one time through the longest, its chain and repeats
    /// included, and only sequencers that are running.
    #[test]
    fn a_song_of_patterns_ends_after_one_pass() {
        use crate::sequencer::ops::{dispatch, SeqOp};
        let mut chained = drum_sequencer();
        dispatch(&mut chained, SeqOp::PushChainEntry { slot: 0, repeats: 2 });
        dispatch(&mut chained, SeqOp::PushChainEntry { slot: 1, repeats: 1 });
        let plain = drum_sequencer();
        assert_eq!(song_end(std::slice::from_ref(&plain)), Some(TICKS_PER_BAR));
        assert_eq!(song_end(&[plain.clone(), chained.clone()]), Some(TICKS_PER_BAR * 3));

        let mut stopped = chained;
        dispatch(&mut stopped, SeqOp::SetPlaying(false));
        assert_eq!(song_end(&[plain, stopped]), Some(TICKS_PER_BAR));
    }

    /// A recording is music to wait for; a recording whose file is missing
    /// is not.
    #[test]
    fn an_audio_clip_counts_unless_its_take_is_missing() {
        use crate::state::{AudioClip, AudioTake};
        let take = |pcm: bool| AudioTake {
            path: std::path::PathBuf::from("a.wav"),
            pcm: pcm.then(|| {
                std::sync::Arc::new(phosphor_plugin::sample::SamplePcm {
                    data: vec![0.1; 8],
                    channels: 1,
                    sample_rate: 48_000.0,
                })
            }),
            latency: 0,
        };
        let mut early = clip(0, 3840);
        early.notes = vec![note(0, false)];
        let mut voice = TrackState::new("v", 0, false, TrackKind::Audio, Vec::new());
        voice.clips = vec![
            Clip::of_audio(3840, 7680, AudioClip::of_take(take(true))),
            Clip::of_audio(40_000, 3840, AudioClip::of_take(take(false))),
        ];
        assert_eq!(song_end(&[track_with(vec![early]), voice]), Some(3840 + 7680));
    }

    /// Nothing to play is no song, and the bus strips are not tracks.
    #[test]
    fn an_empty_song_has_no_end() {
        assert_eq!(song_end(&[]), None);
        assert_eq!(song_end(&crate::state::initial_tracks()), None);
        assert_eq!(song_end(&[track_with(vec![clip(0, 3840)])]), None);
    }
}
