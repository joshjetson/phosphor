//! The velocity lane's model: setting, ramping and reading out the
//! velocities of a clip's notes.
//!
//! Every velocity edit — a nudge from the keys, a click or a drawn line
//! from the mouse, a ramp, a reset — is [`Clip::set_velocities`] with a
//! different rule for the new value, so they all clamp alike. The lane
//! itself is drawn and driven in `phosphor-tui`.

use super::{Clip, PianoRollState};

impl PianoRollState {
    /// Whether the lane under the notes shows velocity — always the first
    /// thing it can show (see [`Clip::lanes`]).
    #[must_use]
    pub fn lane_is_velocity(&self) -> bool {
        self.automation_lane == 0
    }
}

/// The softest a note can be set: velocity zero is a note-off on the wire,
/// and a dynamic must never quietly delete its own note.
const VELOCITY_FLOOR: u8 = 1;

impl Clip {
    /// Give each of the notes at `indices` the velocity `to` makes of its
    /// own, clamped to 1..=127. Answers how many notes there were to set.
    pub fn set_velocities(&mut self, indices: &[usize], to: impl Fn(u8) -> i32) -> usize {
        let mut touched = 0;
        for &i in indices {
            if let Some(n) = self.notes.get_mut(i) {
                n.velocity = to(n.velocity).clamp(i32::from(VELOCITY_FLOOR), 127) as u8;
                touched += 1;
            }
        }
        touched
    }

    /// A straight line of velocity across the notes at `indices`, in time
    /// order: the first note's velocity at the first note, the last's at
    /// the last, and each between set by where it starts — a crescendo or
    /// a fade drawn from its two ends. Answers how many notes it set, or
    /// `None` when there are not two notes at different times to draw it
    /// between.
    pub fn ramp_velocities(&mut self, indices: &[usize]) -> Option<usize> {
        let at = |i: &usize| self.notes.get(*i).map(|n| (n.start_tick, n.velocity));
        let first = indices.iter().filter_map(at).min_by_key(|&(t, _)| t)?;
        let last = indices.iter().filter_map(at).max_by_key(|&(t, _)| t)?;
        let span = last.0 - first.0;
        if span <= 0 {
            return None;
        }
        let (from, to) = (i64::from(first.1), i64::from(last.1));
        let mut touched = 0;
        for &i in indices {
            if let Some(n) = self.notes.get_mut(i) {
                let along = n.start_tick - first.0;
                // Between two velocities, so a velocity itself.
                n.velocity = (from + (to - from) * along / span) as u8;
                touched += 1;
            }
        }
        Some(touched)
    }

    /// What the lane and the status line say about the notes at
    /// `indices`: `vel 96`, `vel 64–112 · 3 notes` when they differ,
    /// `vel —` when there are none.
    #[must_use]
    pub fn velocity_words(&self, indices: &[usize]) -> String {
        let vels = indices.iter().filter_map(|&i| self.notes.get(i)).map(|n| n.velocity);
        let (mut lo, mut hi, mut count) = (u8::MAX, 0, 0);
        for v in vels {
            lo = lo.min(v);
            hi = hi.max(v);
            count += 1;
        }
        match count {
            0 => "vel \u{2014}".to_string(),
            1 => format!("vel {hi}"),
            _ if lo == hi => format!("vel {hi} \u{00b7} {count} notes"),
            _ => format!("vel {lo}\u{2013}{hi} \u{00b7} {count} notes"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::lane_value;
    use phosphor_core::clip::NoteSnapshot;

    fn clip(notes: Vec<NoteSnapshot>) -> Clip {
        Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick: 0,
            length_ticks: 3840,
            notes,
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
    fn setting_clamps_to_a_sounding_note() {
        let mut c = clip(vec![NoteSnapshot::new(60, 100, 0, 960), NoteSnapshot::new(62, 10, 960, 960)]);
        assert_eq!(c.set_velocities(&[0, 1, 9], |v| i32::from(v) - 40), 2);
        assert_eq!((c.notes[0].velocity, c.notes[1].velocity), (60, VELOCITY_FLOOR));
        c.set_velocities(&[0], |_| 400);
        assert_eq!(c.notes[0].velocity, 127);
    }

    #[test]
    fn a_ramp_runs_from_the_first_note_to_the_last() {
        let mut c = clip(vec![
            NoteSnapshot::new(60, 120, 2880, 960),
            NoteSnapshot::new(60, 20, 0, 960),
            NoteSnapshot::new(60, 99, 960, 960),
            NoteSnapshot::new(60, 99, 1920, 960),
        ]);
        assert_eq!(c.ramp_velocities(&[0, 1, 2, 3]), Some(4));
        let vels: Vec<u8> = c.notes.iter().map(|n| n.velocity).collect();
        assert_eq!(vels, vec![120, 20, 53, 86]);
        // One time is no line.
        assert_eq!(c.ramp_velocities(&[1]), None);
    }

    #[test]
    fn the_words_say_one_value_or_the_spread() {
        let c = clip(vec![NoteSnapshot::new(60, 64, 0, 960), NoteSnapshot::new(64, 112, 0, 960)]);
        assert_eq!(c.velocity_words(&[]), "vel \u{2014}");
        assert_eq!(c.velocity_words(&[1]), "vel 112");
        assert_eq!(c.velocity_words(&[0, 1]), "vel 64\u{2013}112 \u{00b7} 2 notes");
    }

    #[test]
    fn a_lane_row_is_its_value_top_to_bottom() {
        let values: Vec<u8> = (0..5).map(|r| lane_value(r, 5)).collect();
        assert_eq!(values, vec![127, 95, 64, 32, 1]);
        assert_eq!(lane_value(0, 1), 127);
    }
}
