//! Where an imported audio file lands, the clip it becomes, and what the
//! bottom bar says about it. The reading is `crate::audio_track::import`'s;
//! the undo step, the engine and the new track are the front end's.
//!
//! The rules, settled with what a musician's hands expect:
//!
//! - The clip starts on the grid at or before the playhead (the paste's
//!   place — exactly the playhead with snap off), worked out by the caller.
//! - It goes on the cursor's track when that is an audio track, not
//!   frozen, with nothing on the bars the clip will cover. Anything else
//!   is a new audio track: an import is new material, and it never cuts a
//!   clip that is already there.
//! - Only what is plainly a loop starts synced (`stretch::guess::auto_sync`):
//!   a name that says its tempo, or a whole-bar length whose hits are a
//!   beat on the grid — by `beats` for a beat, `smooth` for held, tonal
//!   material — and it lasts its bars at the song's tempo. A pad or a vocal
//!   that happens to be whole bars long plays as it is, as long as it
//!   lasts in time, the guessed tempo kept so that `w` syncs it from the
//!   right one.

use phosphor_core::tempo_map::TempoMap;

use super::{tick_after_frames, AudioClip, Clip, NavState};
use crate::audio_track::import::Imported;
use crate::stretch::{guess, SyncMode};

/// Where an import goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportTarget {
    /// The cursor's own audio track, at this row.
    Track(usize),
    /// A new audio track, just below the one asked from — which shows on
    /// the screen why: it is not an audio track, it is frozen, or its clip
    /// is in the way.
    NewTrack,
}

impl NavState {
    /// Where an imported clip covering `start..end` goes, asked for with the
    /// cursor on the track at row `asked` (if it is still there).
    #[must_use]
    pub fn import_target(&self, asked: Option<usize>, start: i64, end: i64) -> ImportTarget {
        match asked.and_then(|row| Some((row, self.tracks.get(row)?))) {
            Some((row, track))
                if track.is_audio() && track.frozen.is_none() && !track.clips.iter().any(|c| c.meets(start, end)) =>
            {
                ImportTarget::Track(row)
            }
            _ => ImportTarget::NewTrack,
        }
    }
}

/// The clip `imported` becomes, from song tick `start`, and the bars it
/// lasts when it is a synced loop.
#[must_use]
pub fn imported_clip(imported: &Imported, start: i64, map: &TempoMap) -> (Clip, Option<u32>) {
    let mut audio = AudioClip::of_take(imported.take.clone());
    audio.bpm = imported.guess.map(|g| crate::stretch::clamp_source_bpm(g.bpm));
    let bar = map.signature_at(start).bar_ticks();
    let quarters = bar as f64 / phosphor_core::transport::Transport::PPQ as f64;
    let sync = imported.guess.as_ref().map_or(SyncMode::Off, guess::auto_sync);
    let (length, bars) = match audio.bpm {
        Some(bpm) if sync != SyncMode::Off => {
            audio.sync = sync;
            let bars = guess::bars_at(bpm, imported.seconds(), quarters).round().max(1.0) as u32;
            (bar * i64::from(bars), Some(bars))
        }
        _ => {
            let (frames, rate) = imported.take.pcm.as_ref().map_or((0, 48_000.0), |p| (p.frames() as i64, p.sample_rate));
            ((tick_after_frames(map, start, frames, rate) - start).max(1), None)
        }
    };
    (Clip::of_audio(start, length, audio), bars)
}

/// What the bottom bar says once a file has landed, in at most `width`
/// columns: `imported loop · 2 bars at 92, synced · w`, `imported vox
/// · 1:42, plays as is · w syncs`, with ` · on a new track` when it went
/// on one, a warning when the file was cut short and a note when it had
/// more channels than two. The warning and the key are kept; the new
/// track (which is on the screen) is let go first, then the note, then
/// the name is shortened.
#[must_use]
pub fn import_words(imported: &Imported, clip: &Clip, bars: Option<u32>, target: ImportTarget, width: usize) -> String {
    let (what, key) = match (bars, clip.audio.as_ref().and_then(|a| a.bpm)) {
        (Some(bars), Some(bpm)) => {
            let unit = if bars == 1 { "bar" } else { "bars" };
            (format!("{bars} {unit} at {}, synced", crate::stretch::bpm_label(bpm)), " \u{b7} w")
        }
        _ => {
            let seconds = imported.seconds().round() as u64;
            (format!("{}:{:02}, plays as is", seconds / 60, seconds % 60), " \u{b7} w syncs")
        }
    };
    let place = match target {
        ImportTarget::Track(_) => "",
        ImportTarget::NewTrack => " \u{b7} on a new track",
    };
    // What was lost is said before anything; that channels were left out is
    // only worth the room left over.
    let lost = if imported.cut_short { " \u{b7} the file was cut short" } else { "" };
    let note = if imported.channels_left_out > 0 { " \u{b7} its first 2 channels" } else { "" };
    // Each a version of the line with one more thing let go.
    let lines = [
        format!("{lost}{key}{note}{place}"),
        format!("{lost}{key}{note}"),
        format!("{lost}{key}"),
        lost.to_string(),
        key.to_string(),
    ];
    // The new track is only said beside a name that is not cut much; the
    // rest go with as little as three letters of it.
    let name = imported.name.chars().count();
    let rest = lines
        .iter()
        .map(|tail| (tail.ends_with(place) && !place.is_empty(), format!(" \u{b7} {what}{tail}")))
        .find(|(placed, rest)| "imported ".len() + name.min(if *placed { 12 } else { 3 }) + rest.chars().count() <= width)
        .map_or_else(|| format!(" \u{b7} {what}"), |(_, rest)| rest);
    let room = width.saturating_sub("imported ".len() + rest.chars().count()).max(3);
    format!("imported {}{rest}", super::elide_right(&imported.name, room))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AudioTake, TrackState};
    use crate::stretch::guess::{Guess, Source};
    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;
    use phosphor_plugin::sample::SamplePcm;
    use std::sync::Arc;

    const BAR: i64 = Transport::PPQ * 4;

    fn imported(seconds: f64, guess: Option<Guess>) -> Imported {
        let frames = (seconds * 48_000.0) as usize;
        Imported {
            source: "/music/loop.wav".into(),
            name: "a_very_long_drum_loop_name".into(),
            take: AudioTake {
                path: "audio-1.wav".into(),
                pcm: Some(Arc::new(SamplePcm { data: vec![0.0; frames * 2], channels: 2, sample_rate: 48_000.0 })),
                skip: 0,
            },
            guess,
            converted_from: None,
            channels_left_out: 0,
            cut_short: false,
        }
    }

    fn guessed(bpm: f64, is_loop: bool, source: Source, percussive: bool) -> Option<Guess> {
        Some(Guess { bpm, is_loop, source, percussive })
    }

    fn nav_with(track: TrackState) -> NavState {
        let mut nav = NavState::new(vec![track]);
        nav.track_cursor = 0;
        nav
    }

    #[test]
    fn a_loop_lands_synced_for_its_bars_and_a_long_file_plays_as_is() {
        // Two bars of a beat at 92 bpm, in a 120 song: two bars long on the
        // lanes, synced by beats.
        let loop_guess = guessed(92.0, true, Source::Bars, true);
        let (clip, bars) = imported_clip(&imported(2.0 * 4.0 * 60.0 / 92.0, loop_guess), BAR, &TempoMap::default());
        assert_eq!((clip.start_tick, clip.length_ticks, bars), (BAR, 2 * BAR, Some(2)));
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!((audio.sync, audio.bpm), (SyncMode::Beats, Some(92.0)));

        // Three seconds at 120 bpm is a bar and a half, unsynced, its
        // guessed tempo kept for `w`.
        let beat = guessed(100.0, false, Source::Beat, true);
        let (clip, bars) = imported_clip(&imported(3.0, beat), 0, &TempoMap::default());
        assert_eq!((clip.length_ticks, bars), (BAR * 3 / 2, None));
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!((audio.sync, audio.bpm), (SyncMode::Off, Some(100.0)));
        assert_eq!(audio.engine().unwrap().source_start, 0);
    }

    /// An eight-second pad is four bars at 120 to the frame — and still a
    /// pad: with no beat in it, a whole-bar length is not a loop, and it
    /// plays as it is. A held sound whose name says its tempo follows, by
    /// `smooth`, which keeps it whole.
    #[test]
    fn only_plain_loops_sync_and_held_sounds_are_never_sliced() {
        let pad = guessed(120.0, true, Source::Bars, false);
        let (clip, bars) = imported_clip(&imported(8.0, pad), 0, &TempoMap::default());
        assert_eq!((clip.audio.as_ref().unwrap().sync, bars), (SyncMode::Off, None));
        assert_eq!(clip.length_ticks, 4 * BAR, "an unsynced pad lasts its time");
        let keys = guessed(92.0, true, Source::Name, false);
        let (clip, _) = imported_clip(&imported(2.0 * 4.0 * 60.0 / 92.0, keys), 0, &TempoMap::default());
        assert_eq!(clip.audio.as_ref().unwrap().sync, SyncMode::Smooth);
        let named_beat = guessed(92.0, true, Source::Name, true);
        let (clip, _) = imported_clip(&imported(2.0 * 4.0 * 60.0 / 92.0, named_beat), 0, &TempoMap::default());
        assert_eq!(clip.audio.as_ref().unwrap().sync, SyncMode::Beats);
    }

    #[test]
    fn an_import_never_cuts_a_clip_and_never_lands_on_a_frozen_or_midi_track() {
        let audio = TrackState::new("vox", 0, false, TrackKind::Audio, Vec::new());
        let mut nav = nav_with(audio);
        assert_eq!(nav.import_target(Some(0), 0, BAR), ImportTarget::Track(0));
        let (clip, _) = imported_clip(&imported(2.0, None), 0, &TempoMap::default());
        nav.tracks[0].clips.push(clip);
        assert_eq!(nav.import_target(Some(0), BAR / 2, BAR * 2), ImportTarget::NewTrack, "a clip was in the way");
        assert_eq!(nav.import_target(Some(0), BAR, BAR * 2), ImportTarget::Track(0), "the clip's end is where this starts");
        assert_eq!(nav.import_target(Some(5), 0, BAR), ImportTarget::NewTrack, "a track that has gone");
        let synth = TrackState::new("keys", 0, false, TrackKind::Instrument, Vec::new());
        assert_eq!(nav_with(synth).import_target(Some(0), 0, BAR), ImportTarget::NewTrack);
        nav.tracks[0].frozen = Some(crate::freeze::Frozen {
            path: "song.samples/freeze/vox.wav".into(),
            pcm: None,
            map: Arc::new(TempoMap::default()),
            chords: None,
            sounds_until: 0.0,
            keys: None,
            keys_changed: false,
        });
        assert_eq!(nav.import_target(Some(0), BAR * 4, BAR * 5), ImportTarget::NewTrack, "a frozen track was landed on");
    }

    /// Every flash fits the room a 60-column terminal leaves beside its mode
    /// tag — 43 columns — with the `w` that changes the sync still in it,
    /// and a cut-short file's warning kept before anything else.
    #[test]
    fn the_words_fit_a_small_terminal_and_keep_the_key() {
        let loop_guess = guessed(92.5, true, Source::Name, true);
        for (file, target) in [
            (imported(2.0 * 4.0 * 60.0 / 92.5, loop_guess), ImportTarget::NewTrack),
            (imported(102.0, None), ImportTarget::Track(0)),
            (Imported { channels_left_out: 4, ..imported(3_599.0, None) }, ImportTarget::NewTrack),
        ] {
            let (clip, bars) = imported_clip(&file, 0, &TempoMap::default());
            for width in [43, 60] {
                let words = import_words(&file, &clip, bars, target, width);
                assert!(words.chars().count() <= width, "{words}");
                assert!(words.starts_with("imported a_"), "{words}");
                assert!(words.contains(" \u{b7} w"), "the key was cut: {words}");
            }
        }
        let (clip, bars) = imported_clip(&imported(102.0, None), 0, &TempoMap::default());
        assert_eq!(
            import_words(&imported(102.0, None), &clip, bars, ImportTarget::Track(0), 80),
            "imported a_very_long_drum_loop_name \u{b7} 1:42, plays as is \u{b7} w syncs"
        );
        let short = Imported { cut_short: true, ..imported(102.0, None) };
        let words = import_words(&short, &clip, bars, ImportTarget::NewTrack, 60);
        assert!(words.contains("the file was cut short"), "{words}");
        assert!(words.chars().count() <= 60, "{words}");
    }
}
