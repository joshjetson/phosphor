//! The punch, as the front end keeps it: on or off, the bars of pre-roll R
//! plays before it, and what it does to a take of notes.
//!
//! The range is the loop brace — the song's one range tool — so nothing
//! here holds one. The audio thread keeps recording to the brace (see
//! `phosphor_core::transport::punch_window`); a take of notes it hands
//! back carries a block of slack either side, and is kept to the brace
//! exactly here, as it lands. A recording keeps its handles: its clip is
//! comped over the brace when it lands (see [`super::audio_landing`]).

use phosphor_core::clip::ClipSnapshot;

use super::NavState;

/// The punch switch and its pre-roll, as the transport's `punch` cell
/// steps through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Punch {
    #[default]
    Off,
    /// On, R starting the song this many bars before the punch-in.
    On { pre_roll: u8 },
}

impl Punch {
    /// The cell's steps, in the order Enter goes: a bar of pre-roll first,
    /// as Pro Tools and Logic start — then two, then none, then off.
    pub const STEPS: [Punch; 4] =
        [Punch::Off, Punch::On { pre_roll: 1 }, Punch::On { pre_roll: 2 }, Punch::On { pre_roll: 0 }];

    #[must_use]
    pub fn is_on(self) -> bool {
        self != Self::Off
    }

    /// The bars of pre-roll, while on.
    #[must_use]
    pub fn pre_roll(self) -> Option<u8> {
        match self {
            Self::Off => None,
            Self::On { pre_roll } => Some(pre_roll),
        }
    }

    /// The next step on (or back), round at the ends.
    #[must_use]
    pub fn step(self, forward: bool) -> Self {
        let n = Self::STEPS.len();
        let at = Self::STEPS.iter().position(|&p| p == self).unwrap_or(0);
        Self::STEPS[if forward { (at + 1) % n } else { (at + n - 1) % n }]
    }

    /// The cell's word: `punch` off, `punch:1` with a bar of pre-roll.
    #[must_use]
    pub fn cell(self) -> String {
        match self {
            Self::Off => "punch".to_string(),
            Self::On { pre_roll } => format!("punch:{pre_roll}"),
        }
    }

    /// What the bar says when it is set.
    #[must_use]
    pub fn words(self) -> String {
        match self {
            Self::Off => "punch off \u{b7} R records wherever it plays".to_string(),
            Self::On { pre_roll: 0 } => "punch on \u{b7} records inside the brace \u{b7} no pre-roll".to_string(),
            Self::On { pre_roll: 1 } => "punch on \u{b7} records inside the brace \u{b7} 1 bar before".to_string(),
            Self::On { pre_roll } => format!("punch on \u{b7} records inside the brace \u{b7} {pre_roll} bars before"),
        }
    }

    /// From the session's word — the bars of pre-roll, absent when off,
    /// as [`Self::pre_roll`] gives it to be stored. A pre-roll this build
    /// does not offer is the nearest it does, at most two bars.
    #[must_use]
    pub fn from_stored(stored: Option<u8>) -> Self {
        stored.map_or(Self::Off, |bars| Self::On { pre_roll: bars.min(2) })
    }
}

/// A take's notes and controllers kept to `range`, in song ticks: only
/// those that start inside it, and a note held past its end cut there.
/// Notes are in ticks from the take's start.
pub fn keep_to(snap: &mut ClipSnapshot, (from, to): (i64, i64)) {
    let at = snap.start_tick;
    snap.notes.retain(|n| (from..to).contains(&(at + n.start_tick)));
    for n in &mut snap.notes {
        n.duration_ticks = n.duration_ticks.min(to - at - n.start_tick).max(1);
    }
    snap.controls.retain(|e| (from..to).contains(&(at + e.tick)));
}

impl NavState {
    /// The punch's in and out — the brace — while the punch is on.
    #[must_use]
    pub fn punch_range(&self) -> Option<(i64, i64)> {
        self.punch.is_on().then(|| (self.loop_editor.start_ticks(), self.loop_editor.end_ticks()))
    }

    /// A recording starts: the punch it starts under is the one its takes
    /// land against, whatever happens to the brace before they land.
    pub fn note_recording_starts(&mut self) {
        self.punch_recorded = self.punch_range();
    }

    /// The range a take landing now is kept to: the punch it was recorded
    /// under — reaching to the brace as it is now too, should it have moved
    /// mid-take, when the punch is still on: what the audio thread recorded
    /// under either is never thrown away. `None` for a take recorded with
    /// the punch off.
    #[must_use]
    pub fn landing_punch(&self) -> Option<(i64, i64)> {
        let then = self.punch_recorded?;
        Some(match self.punch_range() {
            Some(now) => (then.0.min(now.0), then.1.max(now.1)),
            None => then,
        })
    }

    /// Where R starts the song with the punch on: the pre-roll's bars
    /// before the punch-in, in the signature there, never before the top.
    #[must_use]
    pub fn punch_start(&self) -> Option<i64> {
        let bars = i64::from(self.punch.pre_roll()?);
        let at = self.loop_editor.start_ticks();
        Some((at - bars * self.tempo.signature_at(at).bar_ticks()).max(0))
    }

    /// Re-record inside the punch: on track `track_idx`, every note that
    /// starts inside `from..to` goes, a note ringing into it from before
    /// ends at its start, and recorded controllers inside it go — the rest
    /// of every clip stays. Recordings are left alone: a take punched in
    /// replaces what it covers by comping, keeping the old one. A looped
    /// clip is laid out first, and an edited linked copy becomes a clip of
    /// its own. Answers how many clips changed.
    pub fn clear_punch_notes(&mut self, track_idx: usize, (from, to): (i64, i64)) -> usize {
        let Some(track) = self.tracks.get_mut(track_idx) else { return 0 };
        let mut changed = 0;
        for clip in &mut track.clips {
            if clip.audio.is_some() || clip.start_tick >= to || clip.end_tick() <= from {
                continue;
            }
            let before = clip.clone();
            clip.unroll();
            let at = clip.start_tick;
            clip.notes.retain(|n| !(from..to).contains(&(at + n.start_tick)));
            for n in &mut clip.notes {
                let start = at + n.start_tick;
                if start < from && start + n.duration_ticks > from {
                    n.duration_ticks = (from - start).max(1);
                }
            }
            clip.controls.retain(|e| !(from..to).contains(&(at + e.tick)));
            clip.has_content = !clip.notes.is_empty();
            if *clip != before {
                clip.link = None;
                changed += 1;
            } else {
                *clip = before;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Clip, TrackState};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;

    const BAR: i64 = Transport::PPQ * 4;

    fn note(start_tick: i64, duration_ticks: i64) -> NoteSnapshot {
        NoteSnapshot::new(60, 100, start_tick, duration_ticks)
    }

    #[test]
    fn the_cell_steps_through_a_bar_two_none_and_off() {
        let mut p = Punch::Off;
        let mut seen = Vec::new();
        for _ in 0..4 {
            p = p.step(true);
            seen.push(p.cell());
        }
        assert_eq!(seen, ["punch:1", "punch:2", "punch:0", "punch"]);
        assert_eq!(Punch::Off.step(false), Punch::On { pre_roll: 0 });
        assert_eq!(Punch::from_stored(Punch::On { pre_roll: 2 }.pre_roll()), Punch::On { pre_roll: 2 });
        assert_eq!(Punch::from_stored(None), Punch::Off);
        assert_eq!(Punch::from_stored(Some(9)), Punch::On { pre_roll: 2 });
        for step in Punch::STEPS {
            assert!(step.words().chars().count() <= 60, "{}", step.words());
        }
    }

    #[test]
    fn a_take_keeps_only_the_notes_struck_inside_the_punch() {
        // A take from bar 2, the punch bar 3; a note a block early, one on
        // the punch-in held past the out, one after.
        let mut snap = ClipSnapshot {
            track_id: 0,
            clip_index: 0,
            start_tick: BAR,
            length_ticks: BAR * 3,
            event_count: 6,
            notes: vec![note(BAR - 10, 40), note(BAR, BAR * 2), note(BAR * 2 + 5, 10)],
            controls: Vec::new(),
            played: false,
        };
        keep_to(&mut snap, (BAR * 2, BAR * 3));
        assert_eq!(snap.notes.len(), 1);
        assert_eq!((snap.notes[0].start_tick, snap.notes[0].duration_ticks), (BAR, BAR), "the held note was not cut at the out");
    }

    #[test]
    fn re_recording_a_punch_clears_only_the_notes_inside_it() {
        let mut track = TrackState::new("keys", 0, true, TrackKind::Instrument, Vec::new());
        let clip = Clip::of_notes(0, BAR * 4, vec![note(0, BAR + 100), note(BAR + 10, 20), note(BAR * 3, 10)]);
        track.clips.push(clip);
        let mut nav = NavState::new(vec![track]);
        assert_eq!(nav.clear_punch_notes(0, (BAR, BAR * 2)), 1);
        let notes = &nav.tracks[0].clips[0].notes;
        assert_eq!(notes.iter().map(|n| (n.start_tick, n.duration_ticks)).collect::<Vec<_>>(), [(0, BAR), (BAR * 3, 10)]);
        assert_eq!(nav.clear_punch_notes(0, (BAR, BAR * 2)), 0, "a second clear changed something");
    }
}
