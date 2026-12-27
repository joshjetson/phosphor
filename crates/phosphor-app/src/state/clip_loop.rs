//! Clip loop: a clip of notes that repeats its first stretch across its
//! span — `o` on a held clip, then `L` stretches the repeats.
//!
//! The clip keeps only what one time round holds: notes and controllers in
//! its first [`Clip::loop_ticks`]. Everything that plays or writes the clip
//! out — the engine's events, a render, a MIDI file, a printed rack, the
//! loop brace's scissors — reads it through [`Clip::tiled_notes`] and
//! [`Clip::tiled_controls`], so the repeats are in every one of them and
//! the audio thread never learns that a loop exists. Notes the loop does
//! not reach stay where a shrink puts them, in `hidden_notes`, and come
//! back whole when the loop is turned off.

use phosphor_core::clip::{ClipEvent, NoteSnapshot};

use super::Clip;

impl Clip {
    /// The stretch of the clip that holds its music and that the piano roll
    /// shows: one time round its loop, or the whole clip when it does not
    /// loop.
    #[must_use]
    pub fn content_ticks(&self) -> i64 {
        self.loop_ticks.unwrap_or(self.length_ticks)
    }

    /// Where `tick` in the song falls in the clip's content — inside its
    /// loop on a looped clip — or `None` outside the clip. What the roll's
    /// playhead follows, so it goes round with the repeats.
    #[must_use]
    pub fn content_position(&self, tick: i64) -> Option<i64> {
        let from_start = tick - self.start_tick;
        (0..self.length_ticks).contains(&from_start).then(|| from_start % self.content_ticks().max(1))
    }

    /// The pitches the clip is sounding at song tick `tick`, a bit a note:
    /// its unmuted notes under that place, round the loop on a looped clip.
    /// One pass over the notes, asked once a frame — the roll's lit keys
    /// and the transport's sounding notes read the same answer.
    #[must_use]
    pub fn sounding_at(&self, tick: i64) -> u128 {
        let Some(at) = self.content_position(tick) else { return 0 };
        self.notes
            .iter()
            .filter(|n| !n.muted && (n.start_tick..n.start_tick + n.duration_ticks).contains(&at))
            .fold(0, |bits, n| bits | 1u128 << (n.note & 0x7F))
    }

    /// Every note the clip plays: on a looped clip the loop's notes laid end
    /// to end across the span, a note that crosses the loop's end cut there
    /// and the last time round cut at the clip's end. A clip that does not loop
    /// yields its notes exactly as they are.
    ///
    /// The one tiling every reader shares. Allocates nothing, so the
    /// timeline can draw from it every frame.
    pub fn tiled_notes(&self) -> impl Iterator<Item = NoteSnapshot> + '_ {
        let (len, period, rounds) = self.rounds();
        let looped = self.loop_ticks.is_some();
        (0..rounds).flat_map(move |round| {
            self.notes.iter().filter_map(move |n| {
                if !looped {
                    return Some(n.clone());
                }
                if !(0..period).contains(&n.start_tick) {
                    return None;
                }
                let start = n.start_tick + round * period;
                (start < len).then(|| {
                    let duration = n.duration_ticks.min(period - n.start_tick).min(len - start).max(1);
                    NoteSnapshot { start_tick: start, duration_ticks: duration, ..n.clone() }
                })
            })
        })
    }

    /// The recorded controllers the clip plays, tiled as
    /// [`Self::tiled_notes`] tiles the notes. On a clip that does not loop,
    /// the ones from its start to its end, as they always were.
    pub fn tiled_controls(&self) -> impl Iterator<Item = ClipEvent> + '_ {
        let (len, period, rounds) = self.rounds();
        let looped = self.loop_ticks.is_some();
        (0..rounds).flat_map(move |round| {
            self.controls.iter().filter_map(move |e| {
                if !looped {
                    return (0..=len).contains(&e.tick).then_some(*e);
                }
                // One on the loop's last tick is heard where the span ends
                // on a loop end, as it is at a plain clip's end — so turning
                // the loop on changes nothing.
                let tick = e.tick + round * period;
                let inside = (0..period).contains(&e.tick) && tick <= len;
                let at_the_end = e.tick == period && tick == len;
                (inside || at_the_end).then_some(ClipEvent { tick, ..*e })
            })
        })
    }

    /// The span, the loop's length, and how many times round the span
    /// holds (the last one perhaps cut short) — once for a clip that does
    /// not loop.
    fn rounds(&self) -> (i64, i64, i64) {
        let len = self.length_ticks;
        let period = self.content_ticks().max(1);
        let rounds = if self.loop_ticks.is_some() { (len + period - 1) / period } else { 1 };
        (len, period, rounds)
    }

    /// Turn the loop on, one time round as long as the clip is now — nothing
    /// changes in what plays until the clip is stretched — or off, when the
    /// span stays and the first time round plays once, with every note a
    /// shrink had hidden inside the span back in view. Returns whether the
    /// clip loops now.
    pub fn toggle_loop(&mut self) -> bool {
        if self.loop_ticks.take().is_none() {
            self.loop_ticks = Some(self.length_ticks.max(1));
            return true;
        }
        self.resplit(self.length_ticks);
        false
    }

    /// Give the clip a new length from its start. A clip that does not loop
    /// shows what the new length holds; a looped one repeats further, its
    /// notes untouched — unless it is made shorter than one time round,
    /// when the loop shortens with it.
    pub fn set_length(&mut self, length: i64) {
        self.length_ticks = length;
        match self.loop_ticks {
            Some(period) if length < period => {
                self.loop_ticks = Some(length);
                self.resplit(length);
            }
            Some(_) => {}
            None => self.resplit(length),
        }
    }

    /// Lay a looped clip's repeats out as real notes and controllers, and
    /// stop it looping — what the loop brace's scissors do to a clip they
    /// cut through, and what a print or a take that reaches past it does.
    /// It plays exactly as before. Hidden notes inside the span are the
    /// ones the repeats played over, so they go; ones outside it stay
    /// hidden, as on any clip.
    pub fn unroll(&mut self) {
        if self.loop_ticks.is_none() {
            return;
        }
        let len = self.length_ticks;
        let notes = self.tiled_notes().collect();
        // A controller on the clip's last tick plays, as `tiled_controls`
        // plays it; a note starting there is past the clip.
        let controls = self
            .controls
            .iter()
            .filter(|e| !(0..=len).contains(&e.tick))
            .copied()
            .chain(self.tiled_controls())
            .collect();
        self.notes = notes;
        self.controls = controls;
        self.hidden_notes.retain(|n| !(0..len).contains(&n.start_tick));
        self.loop_ticks = None;
    }

    /// Fold a take's notes and controllers, in ticks from the clip's start,
    /// into one time round: a note played in the third repeat lands where
    /// the third repeat plays it from, cut at the loop's end — one played a
    /// moment before the clip's start is the loop's last beat — and two
    /// strikes that land together keep the harder: the overdub of a loop in
    /// any DAW. On a clip that does not loop they go in as they are.
    pub fn fold_in(&mut self, notes: Vec<NoteSnapshot>, controls: Vec<ClipEvent>) {
        let Some(period) = self.loop_ticks.filter(|&p| p > 0) else {
            self.notes.extend(notes);
            self.controls.extend(controls);
            return;
        };
        self.notes.extend(notes.into_iter().map(|mut n| {
            n.start_tick = n.start_tick.rem_euclid(period);
            n.duration_ticks = n.duration_ticks.min(period - n.start_tick).max(1);
            n
        }));
        Self::dedup_strikes(&mut self.notes);
        self.controls.extend(controls.into_iter().map(|e| ClipEvent { tick: e.tick.rem_euclid(period), ..e }));
    }

    /// The span of a looped clip as times round its loop: "×4", or "×2.5"
    /// when the last one is cut short.
    #[must_use]
    pub fn repeats_words(&self) -> String {
        let period = self.content_ticks().max(1);
        if self.length_ticks % period == 0 {
            format!("\u{00d7}{}", self.length_ticks / period)
        } else {
            format!("\u{00d7}{:.1}", self.length_ticks as f64 / period as f64)
        }
    }
}

#[cfg(test)]
#[path = "clip_loop_tests.rs"]
mod tests;
