//! Where things go on the timeline: bars, grids, and the next place a new
//! clip fits.
//!
//! Every question here is asked of the song's [`TempoMap`], which is the one
//! place that knows where the bars are: a song in 7/8, or one that changes
//! signature at bar 17, has bars of more than one length. Shared by
//! everything that writes a clip it made itself — a sequencer bounce, a
//! chop's replay clip — and by the loop editor's grid, so there is one
//! answer to "where is the next bar" and "where does this go" in the crate.

use phosphor_core::project::TrackKind;
use phosphor_core::tempo_map::TempoMap;

use crate::state::{Clip, TrackState};

/// One bar of 4/4: what the tests measure plain songs in. Test-only on
/// purpose — anything that places music on bars asks the song's
/// [`TempoMap`], and a constant bar length is how 4/4 crept in everywhere.
#[cfg(test)]
pub(crate) const TICKS_PER_BAR: i64 = phosphor_core::transport::Transport::PPQ * 4;

/// How many bars `start..start + len` reaches into, counting a bar it only
/// touches part of: what a player calls "a 3-bar clip". One at the least.
#[must_use]
pub fn bars_spanned(map: &TempoMap, start: i64, len: i64) -> i64 {
    let end = map.bar_at_or_after(start + len.max(1));
    (map.bar_at(end) - map.bar_at(start)).max(1)
}

/// The grid point after `tick`: the next bar line when `step` is `None`,
/// else the next multiple of `step` counted from the bar line before it —
/// never past the next bar line, so a grid of beats in 7/8 lands on every
/// eighth and on every downbeat, whatever the bars before it held.
#[must_use]
pub fn grid_after(map: &TempoMap, tick: i64, step: Option<i64>) -> i64 {
    let next_bar = map.next_bar_line(tick);
    match step.filter(|&s| s > 0) {
        None => next_bar,
        Some(step) => {
            let bar = map.bar_start(map.bar_at(tick));
            (bar + ((tick - bar).div_euclid(step) + 1) * step).min(next_bar)
        }
    }
}

/// The grid point before `tick` — [`grid_after`]'s mirror.
#[must_use]
pub fn grid_before(map: &TempoMap, tick: i64, step: Option<i64>) -> i64 {
    match step.filter(|&s| s > 0) {
        None => map.prev_bar_line(tick),
        Some(step) => {
            let bar = map.bar_start(map.bar_at(tick - 1));
            bar + (tick - 1 - bar).div_euclid(step) * step
        }
    }
}

/// The first bar line at or after `playhead` where a clip `length` ticks long
/// fits between the clips already on the track.
///
/// Bar-aligned because a bounce is a bar of music and a player is going to
/// want it lined up with the rest of them; searched rather than assumed
/// because writing a clip on top of another one produces a track state
/// nothing else in the application knows how to draw or play.
#[must_use]
pub fn next_free_bar(clips: &[Clip], playhead: i64, length: i64, map: &TempoMap) -> i64 {
    let bar_at_or_after = |tick: i64| map.bar_at_or_after(tick.max(0));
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

/// How many whole bars from the bar holding `tick`, up to `bars`, are clear
/// of the clips already on a track: how long a new clip started on that bar
/// can be before it meets the next one. Zero where a clip is already there.
#[must_use]
pub fn free_bars(clips: &[Clip], tick: i64, bars: i64, map: &TempoMap) -> i64 {
    let first = map.bar_at(tick);
    let clear = |bar: i64| {
        let (a, b) = (map.bar_start(bar), map.bar_start(bar + 1));
        !clips.iter().any(|c| c.start_tick < b && a < c.start_tick + c.length_ticks.max(1))
    };
    (0..bars.max(0)).take_while(|&i| clear(first + i)).count() as i64
}

/// Where a clip of music `span` ticks long goes, widened to whole bars:
/// the first free bar line at or after `playhead` and the bar lines that
/// cover the music from there. Measured where it lands, because bars are
/// not all one length: re-searched until the place and the length agree,
/// which a few rounds settle (each round moves the start forward past a
/// clip, and there are only so many clips).
#[must_use]
pub fn place_in_bars(clips: &[Clip], playhead: i64, span: i64, map: &TempoMap) -> (i64, i64) {
    let span = span.max(1);
    let covering = |start: i64| map.bar_at_or_after(start + span) - start;
    let mut start = map.bar_at_or_after(playhead.max(0));
    for _ in 0..=clips.len() + 1 {
        let found = next_free_bar(clips, start, covering(start), map);
        if found == start {
            break;
        }
        start = found;
    }
    (start, covering(start))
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
/// Everything that needs the length of the song asks [`arranged_end`],
/// which puts the player's own end mark first.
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

/// Where the song ends as arranged: the `end` the player marked on the
/// ruler's sections row, else where its music ends ([`song_end`]).
///
/// One answer for everything that needs the length of the song, so that an
/// export, a freeze and a brace around "the whole song" cannot disagree
/// about where it stops.
#[must_use]
pub fn arranged_end(tracks: &[TrackState], map: &TempoMap) -> Option<i64> {
    map.end().or_else(|| song_end(tracks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};

    fn plain() -> TempoMap {
        TempoMap::default()
    }

    /// 4/4 for two bars, then 7/8.
    fn into_seven_eight() -> TempoMap {
        TempoMap::new(
            vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }],
            vec![
                MeterPoint { tick: 0, sig: Signature::COMMON },
                MeterPoint { tick: 2 * TICKS_PER_BAR, sig: Signature::new(7, 8).unwrap() },
            ],
        )
    }

    /// Grids count from the bar line: in 7/8 a beat is an eighth and every
    /// downbeat is on the grid, whatever came before.
    #[test]
    fn grids_count_from_the_bar_line() {
        let map = into_seven_eight();
        let seven = 2 * TICKS_PER_BAR;
        assert_eq!(grid_after(&map, seven, None), seven + 3360);
        assert_eq!(grid_before(&map, seven + 3360, None), seven);
        assert_eq!(grid_after(&map, seven + 3000, Some(480)), seven + 3360, "the grid stops at the bar line");
        assert_eq!(grid_before(&map, seven + 3360, Some(960)), seven + 2880);
        assert_eq!(grid_before(&map, seven, Some(960)), seven - 960);
        assert_eq!(grid_after(&map, 100, Some(960)), 960);
        assert_eq!(grid_before(&map, 100, Some(960)), 0);
    }

    /// Music placed in whole bars is measured in the bars where it lands.
    #[test]
    fn whole_bars_are_the_bars_where_it_lands() {
        let map = into_seven_eight();
        let seven = 2 * TICKS_PER_BAR;
        // Five quarters from the top: two bars of 4/4.
        assert_eq!(place_in_bars(&[], 0, 4800, &map), (0, 2 * TICKS_PER_BAR));
        // The same from the 7/8: two bars of 7/8.
        assert_eq!(place_in_bars(&[], seven, 4800, &map), (seven, 2 * 3360));
        // Pushed along by a clip in the way, and re-measured there.
        let taken = [clip(0, 2 * TICKS_PER_BAR)];
        assert_eq!(place_in_bars(&taken, 0, 4800, &map), (seven, 2 * 3360));
        assert_eq!(bars_spanned(&map, seven, 3361), 2);
        assert_eq!(bars_spanned(&map, 0, 1), 1);
    }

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
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
        }
    }

    #[test]
    fn a_new_clip_lands_on_a_bar_line_at_or_after_the_playhead() {
        assert_eq!(next_free_bar(&[], 0, 3840, &plain()), 0);
        assert_eq!(next_free_bar(&[], 1, 3840, &plain()), 3840);
        assert_eq!(next_free_bar(&[], 3840, 3840, &plain()), 3840);
        assert_eq!(next_free_bar(&[], 3841, 3840, &plain()), 7680);
        assert_eq!(next_free_bar(&[], -500, 3840, &plain()), 0);
    }

    /// Never on top of a clip that is already there: two overlapping clips on
    /// one track is a position the rest of the application has no meaning
    /// for.
    #[test]
    fn a_new_clip_never_lands_on_a_clip_that_is_already_there() {
        let occupied = [clip(0, 3840), clip(3840, 3840)];
        assert_eq!(next_free_bar(&occupied, 0, 3840, &plain()), 7680);

        // A gap that is big enough gets used.
        let gap = [clip(0, 3840), clip(7680, 3840)];
        assert_eq!(next_free_bar(&gap, 0, 3840, &plain()), 3840);

        // A gap that is not big enough does not.
        assert_eq!(next_free_bar(&gap, 0, 3840 * 2, &plain()), 11_520);
    }

    /// A clip made on a bar runs on until the next clip, in whole bars, and
    /// counts the bars where it lands — none where a clip already is.
    #[test]
    fn free_bars_stop_at_the_next_clip() {
        assert_eq!(free_bars(&[], 100, 4, &plain()), 4);
        let later = [clip(2 * 3840 + 960, 3840)];
        assert_eq!(free_bars(&later, 0, 4, &plain()), 2, "the bar the clip starts in is taken");
        assert_eq!(free_bars(&later, 2 * 3840, 4, &plain()), 0);
        let map = into_seven_eight();
        assert_eq!(free_bars(&[clip(2 * TICKS_PER_BAR + 3360, 3360)], 0, 4, &map), 3, "a 7/8 bar is a bar");
    }

    /// The search terminates whatever it is given, including clips of no
    /// length and clips out of order.
    #[test]
    fn the_search_for_a_free_bar_terminates() {
        let awkward = [clip(7680, 0), clip(0, 1), clip(3840, 100_000), clip(0, 3840)];
        let found = next_free_bar(&awkward, 0, 3840, &plain());
        assert_eq!(found % TICKS_PER_BAR, 0);
        assert!(found >= 103_840);
    }

    // ── Where the song ends ──

    fn note(start_tick: i64, muted: bool) -> phosphor_core::clip::NoteSnapshot {
        phosphor_core::clip::NoteSnapshot { muted, ..phosphor_core::clip::NoteSnapshot::new(60, 100, start_tick, 480) }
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
            skip: 0,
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
