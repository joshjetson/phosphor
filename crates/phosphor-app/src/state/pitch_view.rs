//! The take editor's view, `-- PITCH --`: which clip's take it shows, the
//! notes picked, a cut being placed, the correct card while it is up, and
//! what was copied.
//!
//! What the notes are is the clip's (see [`crate::retune`]); this is only
//! where the player is among them, so nothing here is saved or undone.

use std::ops::Range;
use std::sync::Arc;

use phosphor_dsp::retune::Analysis;

use super::note_card::Row;
use crate::retune::correct::{Aim, Correction};
use crate::retune::{PitchNote, TakeNotes};

/// The view, open or not, and what it keeps for the run.
#[derive(Debug, Clone, Default)]
pub struct PitchView {
    pub open: Option<PitchOpen>,
    /// The correct card's settings, the next card's start.
    pub correction: Correction,
    /// A note's treatment, copied with `y`.
    pub copied: Option<PitchNote>,
}

/// The view while it is open.
#[derive(Debug, Clone, PartialEq)]
pub struct PitchOpen {
    /// The clip whose take it shows.
    pub track: usize,
    pub clip: usize,
    /// The note under the cursor, and the far end of the notes picked.
    pub cursor: usize,
    pub anchor: usize,
    /// The rows folded to the song's notes: `j`/`k` step through them.
    pub fold: bool,
    /// A cut being placed: the frame of the take it is at.
    pub cut: Option<u64>,
    /// The correct card, while it is up.
    pub card: Option<CorrectCard>,
}

/// The correct card while it is up: its row, whether it acts on the whole
/// take or the notes picked, and the clip's notes as they were when it
/// opened — what every preview starts again from and Esc puts back.
#[derive(Debug, Clone, PartialEq)]
pub struct CorrectCard {
    pub row: usize,
    pub whole: bool,
    pub before: Vec<TakeNotes>,
}

/// The card's rows, in order.
pub const CARD_ROWS: usize = 5;
pub const ROW_APPLY: usize = 4;

impl PitchOpen {
    #[must_use]
    pub fn new(track: usize, clip: usize) -> Self {
        Self { track, clip, cursor: 0, anchor: 0, fold: false, cut: None, card: None }
    }

    /// The notes picked: from the cursor to the anchor.
    #[must_use]
    pub fn picked(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor) + 1
    }

    /// The cursor onto note `to` of `count`: on its own, or with `widen`
    /// the picked run stretched to it — coming back narrows it, as a run
    /// of clips is picked on the tracks pane.
    pub fn go(&mut self, to: usize, count: usize, widen: bool) {
        self.cursor = to.min(count.saturating_sub(1));
        if !widen {
            self.anchor = self.cursor;
        }
    }

    /// The mode tag for what is up.
    #[must_use]
    pub fn tag(&self) -> &'static str {
        if self.card.is_some() {
            "-- CORRECT --"
        } else if self.cut.is_some() {
            "-- SPLIT --"
        } else {
            "-- PITCH --"
        }
    }
}

/// Where the view's take sits in the song.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TakePlace {
    /// The clip's first tick, the take's frame heard there, how many of its
    /// frames the clip plays, and its rate.
    pub start_tick: i64,
    pub first_frame: i64,
    pub frames: i64,
    pub rate: f32,
}

impl TakePlace {
    /// The song tick frame `frame` of the take is heard at.
    #[must_use]
    pub fn tick_of(&self, map: &phosphor_core::tempo_map::TempoMap, frame: u64) -> i64 {
        super::tick_after_frames(map, self.start_tick, frame as i64 - self.first_frame, self.rate)
    }
}

impl super::NavState {
    /// Where the view's take sits in the song.
    #[must_use]
    pub fn pitch_place(&self) -> Option<TakePlace> {
        let (clip, audio) = self.pitch_clip()?;
        let take = audio.active_take()?;
        let rate = audio.rate();
        Some(TakePlace {
            start_tick: clip.start_tick,
            first_frame: take.skip + audio.trim,
            frames: super::frames_between(&self.tempo, clip.start_tick, clip.end_tick(), rate),
            rate,
        })
    }

    /// The song's notes a note of the view's take starting at `frame` may
    /// land on, aiming at `aim`: see [`crate::retune::correct`].
    #[must_use]
    pub fn pitch_notes_at(&self, aim: Aim, frame: u64) -> phosphor_dsp::fx::tune::Notes {
        let tick = self.pitch_place().map_or(0, |p| p.tick_of(&self.tempo, frame));
        crate::retune::correct::notes_at(aim, &self.chord_map, self.chords.key().map(|k| k.mask()), tick)
    }

    /// Whether the view is open on the clip the clip view shows: it is
    /// drawn there, in place of the clip's panel.
    #[must_use]
    pub fn pitch_is_shown(&self) -> bool {
        self.pitch.open.as_ref().is_some_and(|o| self.clip_view_is_audio() && self.clip_view_target == Some((o.track, o.clip)))
    }

    /// Whether the view has the keys: shown, with the keys on it — what the
    /// mode tag and the hint bar say.
    #[must_use]
    pub fn pitch_has_keys(&self) -> bool {
        self.pitch_is_shown() && self.focused_pane == super::Pane::ClipView && self.clip_view.focus == super::ClipViewFocus::PianoRoll
    }

    /// The clip the view shows, while it is still an audio clip with its
    /// take's audio there.
    #[must_use]
    pub fn pitch_clip(&self) -> Option<(&super::Clip, &super::AudioClip)> {
        let open = self.pitch.open.as_ref()?;
        let clip = self.tracks.get(open.track)?.clips.get(open.clip)?;
        let audio = clip.audio.as_ref().filter(|a| !a.is_missing())?;
        Some((clip, audio))
    }

    /// What the view's take was heard as, once it has been.
    #[must_use]
    pub fn pitch_heard(&self) -> Option<Arc<Analysis>> {
        let (_, audio) = self.pitch_clip()?;
        crate::retune::analyses::known(audio.active_take()?.pcm.as_ref()?)
    }

    /// The notes the view shows: the clip's own for its take once any was
    /// edited, else the take's as heard.
    #[must_use]
    pub fn pitch_notes(&self) -> Option<TakeNotes> {
        let (_, audio) = self.pitch_clip()?;
        if let Some(notes) = audio.take_notes() {
            return Some(notes.clone());
        }
        let pcm = audio.active_take()?.pcm.as_ref()?;
        let heard = crate::retune::analyses::known(pcm)?;
        Some(TakeNotes::found(audio.active, &heard, pcm.frames()))
    }
}

impl Correction {
    /// The card's rows as it shows them, acting on `picked` notes or the
    /// `whole` take.
    #[must_use]
    pub fn rows(&self, whole: bool, picked: usize) -> [Row; CARD_ROWS] {
        let on = if whole { "whole take".to_string() } else { format!("{picked} note{}", if picked == 1 { "" } else { "s" }) };
        [
            Row { label: "aim", value: self.aim.word().to_string(), live: true },
            Row { label: "amount", value: format!("{} %", self.amount), live: true },
            Row { label: "drift", value: format!("{} %", self.drift), live: true },
            Row { label: "on", value: on, live: picked > 1 },
            Row { label: "apply", value: String::new(), live: true },
        ]
    }

    /// Row `row` stepped by `steps` — 5 % a step, 25 with `far` — and the
    /// card's `whole` with it for the "on" row. Answers whether anything
    /// changed.
    pub fn step(&mut self, row: usize, steps: i32, far: bool, whole: &mut bool) -> bool {
        let before = (*self, *whole);
        let by = |v: u8| (i32::from(v) + steps * if far { 25 } else { 5 }).clamp(0, 100) as u8;
        match row {
            0 => self.aim = self.aim.step(steps),
            1 => self.amount = by(self.amount),
            2 => self.drift = by(self.drift),
            3 => *whole = !*whole,
            _ => {}
        }
        (*self, *whole) != before
    }

    /// The settings a card opens with in a song with `chords` and a key or
    /// not: the last card's, except that aiming at chords in a song with
    /// none aims at what it has instead.
    #[must_use]
    pub fn opening(self, chords: &phosphor_core::chord_map::ChordMap, key: Option<u16>) -> Self {
        match self.aim {
            Aim::Chords => Self { aim: Aim::for_song(chords, key), ..self },
            _ => self,
        }
    }
}
