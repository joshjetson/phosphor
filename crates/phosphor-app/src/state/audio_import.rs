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
//! - A loop — a whole number of bars at the tempo it was guessed at —
//!   starts synced by `beats`, as a loop loaded into the sampler or the
//!   playground does, and lasts its bars at the song's tempo. Anything
//!   else plays as it is, as long as it lasts in time, the guessed tempo
//!   kept so that `w` syncs it from the right one.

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
    let (length, bars) = match (imported.guess, audio.bpm) {
        (Some(g), Some(bpm)) if g.is_loop => {
            audio.sync = SyncMode::Beats;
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
/// columns: `imported loop · 2 bars, 92 bpm, synced · w`, `imported vox
/// · 1:42 · plays as is · w syncs it`, with ` · on a new track` when it
/// went on one. What matters is kept and the rest let go, last first —
/// the channels left out, then the key — and then the name is shortened.
#[must_use]
pub fn import_words(imported: &Imported, clip: &Clip, bars: Option<u32>, target: ImportTarget, width: usize) -> String {
    let (what, key) = match (bars, clip.audio.as_ref().and_then(|a| a.bpm)) {
        (Some(bars), Some(bpm)) => {
            let unit = if bars == 1 { "bar" } else { "bars" };
            (format!("{bars} {unit}, {} bpm, synced", crate::stretch::bpm_label(bpm)), " \u{b7} w")
        }
        _ => {
            let seconds = imported.seconds().round() as u64;
            (format!("{}:{:02} \u{b7} plays as is", seconds / 60, seconds % 60), " \u{b7} w syncs it")
        }
    };
    let place = match target {
        ImportTarget::Track(_) => "",
        ImportTarget::NewTrack => " \u{b7} on a new track",
    };
    let left_out = if imported.channels_left_out > 0 { " \u{b7} its first 2 channels" } else { "" };
    // Each a version of the line with one more thing let go.
    let lines = [format!("{key}{place}{left_out}"), format!("{key}{place}"), place.to_string()];
    let name = imported.name.chars().count().min(12);
    let rest = lines
        .iter()
        .map(|tail| format!(" \u{b7} {what}{tail}"))
        .find(|rest| "imported ".len() + name + rest.chars().count() <= width)
        .unwrap_or_else(|| format!(" \u{b7} {what}{place}"));
    let room = width.saturating_sub("imported ".len() + rest.chars().count()).max(4);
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
        }
    }

    fn nav_with(track: TrackState) -> NavState {
        let mut nav = NavState::new(vec![track]);
        nav.track_cursor = 0;
        nav
    }

    #[test]
    fn a_loop_lands_synced_for_its_bars_and_a_long_file_plays_as_is() {
        // Two bars at 92 bpm, in a 120 song: two bars long on the lanes.
        let loop_guess = Some(Guess { bpm: 92.0, is_loop: true, source: Source::Bars });
        let (clip, bars) = imported_clip(&imported(2.0 * 4.0 * 60.0 / 92.0, loop_guess), BAR, &TempoMap::default());
        assert_eq!((clip.start_tick, clip.length_ticks, bars), (BAR, 2 * BAR, Some(2)));
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!((audio.sync, audio.bpm), (SyncMode::Beats, Some(92.0)));

        // Three seconds at 120 bpm is a bar and a half, unsynced, its
        // guessed tempo kept for `w`.
        let beat = Some(Guess { bpm: 100.0, is_loop: false, source: Source::Beat });
        let (clip, bars) = imported_clip(&imported(3.0, beat), 0, &TempoMap::default());
        assert_eq!((clip.length_ticks, bars), (BAR * 3 / 2, None));
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!((audio.sync, audio.bpm), (SyncMode::Off, Some(100.0)));
        assert_eq!(audio.engine().unwrap().source_start, 0);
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
        });
        assert_eq!(nav.import_target(Some(0), BAR * 4, BAR * 5), ImportTarget::NewTrack, "a frozen track was landed on");
    }

    /// Every flash fits a 60-column terminal, the name shortened to make
    /// room.
    #[test]
    fn the_words_fit_sixty_columns() {
        let loop_guess = Some(Guess { bpm: 92.5, is_loop: true, source: Source::Name });
        for (file, target) in [
            (imported(2.0 * 4.0 * 60.0 / 92.5, loop_guess), ImportTarget::NewTrack),
            (imported(102.0, None), ImportTarget::Track(0)),
            (Imported { channels_left_out: 4, ..imported(3_599.0, None) }, ImportTarget::NewTrack),
        ] {
            let (clip, bars) = imported_clip(&file, 0, &TempoMap::default());
            let words = import_words(&file, &clip, bars, target, 60);
            assert!(words.chars().count() <= 60, "{words}");
            assert!(words.starts_with("imported a_"), "{words}");
        }
        let (clip, bars) = imported_clip(&imported(102.0, None), 0, &TempoMap::default());
        assert_eq!(
            import_words(&imported(102.0, None), &clip, bars, ImportTarget::Track(0), 80),
            "imported a_very_long_drum_loop_name \u{b7} 1:42 \u{b7} plays as is \u{b7} w syncs it"
        );
    }
}
