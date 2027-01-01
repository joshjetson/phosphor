//! Which notes the playhead struck since the last frame — the moment a
//! note is heard starting, which is what a spark marks.
//!
//! The playhead is read once a frame, so what it struck is the stretch of
//! song between two readings. A stretch longer than a beat, or one going
//! backwards anywhere but round the loop, is the player moving the
//! playhead — a locate, a scrub, a jump to a section — and strikes
//! nothing: a spark means a note was heard, and a jump plays nothing.

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::transport::Transport;

use crate::state::note_order::NoteOrder;
use crate::state::Clip;

/// The longest step one frame can take while playing: a beat. A slow
/// frame at a fast tempo moves well under one; anything longer is a jump.
pub const MOST_STEP: i64 = Transport::PPQ;

/// How far behind the playhead the first frame of playback looks: a note
/// exactly where play began is struck, though the first reading may come a
/// few ticks after it.
pub const START_SLACK: i64 = Transport::PPQ / 8;

/// A stretch of song ticks, `(after, up_to]`: later than the first,
/// as late as the second.
pub type Span = (i64, i64);

/// The playhead between frames.
#[derive(Debug, Default, Clone, Copy)]
pub struct Follow {
    last: Option<i64>,
}

impl Follow {
    /// The stretches the playhead struck since the last frame, now that it
    /// is at `at`: none while stopped, the step between readings while it
    /// plays on, and — where it went round the loop `(start, end)` — the
    /// end of one time round and the start of the next.
    pub fn step(&mut self, playing: bool, at: i64, looped: Option<(i64, i64)>) -> [Option<Span>; 2] {
        let last = std::mem::replace(&mut self.last, playing.then_some(at));
        if !playing {
            return [None, None];
        }
        let Some(last) = last else {
            return [Some((at - START_SLACK, at)), None];
        };
        let step = at - last;
        if (1..=MOST_STEP).contains(&step) {
            return [Some((last, at)), None];
        }
        match looped {
            Some((start, end)) if step < 0 && (start..=start + MOST_STEP).contains(&at) && last <= end => {
                [Some((last, end)), Some((start - 1, at))]
            }
            _ => [None, None],
        }
    }

    /// Forget where the playhead was: the next frame is a start.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

/// Every unmuted note of `clip` whose start the song stretch `span` holds,
/// with the start inside the clip's content — round the loop on a looped
/// clip, so the note at the top of each time round is struck each time —
/// and its start in the content. Found through `order`, the clip's notes
/// in start order (see [`crate::state::note_order::with_order`]): the
/// stretch becomes one window of the content, or two across the loop's
/// seam, each two binary searches. No allocation.
pub fn struck(clip: &Clip, order: &NoteOrder, span: Span, mut hit: impl FnMut(&NoteSnapshot, i64)) {
    let (after, up_to) = (span.0 - clip.start_tick, (span.1 - clip.start_tick).min(clip.length_ticks - 1));
    if up_to < 0 || after >= up_to {
        return;
    }
    let period = clip.content_ticks().max(1);
    // Where the stretch starts and ends in the content, and in which time
    // round; before the clip is the moment before its first round.
    let (r0, c0) = if after < 0 { (0, -1) } else { (after.div_euclid(period), after.rem_euclid(period)) };
    let (r1, c1) = (up_to.div_euclid(period), up_to.rem_euclid(period));
    let windows: [Option<Span>; 2] = match r1 - r0 {
        0 => [Some((c0, c1)), None],
        1 => [Some((c0, period - 1)), Some((-1, c1))],
        // A stretch of more than a whole round strikes every note once.
        _ => [Some((-1, period - 1)), None],
    };
    for (a, b) in windows.into_iter().flatten() {
        // Sounding somewhere in a+1..b+1 takes in every start in (a, b];
        // the ones that began earlier and still sound are passed over.
        for note in order.sounding_in(&clip.notes, a + 1, b + 1).map(|i| &clip.notes[i]) {
            let s = note.start_tick;
            if !note.muted && s > a && s <= b && (0..period).contains(&s) {
                hit(note, s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(notes: &[(u8, i64)], start: i64, length: i64, looped: Option<i64>) -> Clip {
        Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick: start,
            length_ticks: length,
            notes: notes.iter().map(|&(note, at)| NoteSnapshot::new(note, 100, at, 100)).collect(),
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: looped,
            link: None,
            groove: None,
            pattern: None,
        }
    }

    fn hits(clip: &Clip, span: Span) -> Vec<u8> {
        let mut order = NoteOrder::default();
        order.rebuild(&clip.notes);
        let mut out = Vec::new();
        struck(clip, &order, span, |n, _| out.push(n.note));
        out
    }

    /// A note is struck by the frame whose stretch takes in its start, and
    /// by that frame only.
    #[test]
    fn a_start_is_struck_once() {
        let c = clip(&[(60, 480)], 960, 3840, None);
        assert!(hits(&c, (900, 1400)).is_empty(), "struck before it began");
        assert_eq!(hits(&c, (1400, 1440)), [60]);
        assert!(hits(&c, (1440, 1480)).is_empty(), "struck twice");
    }

    /// Round a looped clip, the note is struck at every repeat.
    #[test]
    fn a_looped_clip_strikes_every_round() {
        let c = clip(&[(62, 0)], 0, 3840, Some(960));
        assert_eq!(hits(&c, (950, 970)), [62]);
        assert_eq!(hits(&c, (2870, 2890)), [62]);
        assert!(hits(&c, (970, 1900)).is_empty());
    }

    /// Playing on strikes the step; a jump strikes nothing; going round
    /// the song's loop strikes both sides of the seam.
    #[test]
    fn the_playhead_steps_jumps_and_wraps() {
        let mut f = Follow::default();
        assert_eq!(f.step(true, 0, None), [Some((-START_SLACK, 0)), None]);
        assert_eq!(f.step(true, 40, None), [Some((0, 40)), None]);
        assert_eq!(f.step(true, 40 + 4 * MOST_STEP, None), [None, None], "a locate struck");
        let looped = Some((1000, 5000));
        f.step(true, 4990, looped);
        assert_eq!(f.step(true, 1020, looped), [Some((4990, 5000)), Some((999, 1020))]);
        assert_eq!(f.step(false, 1020, looped), [None, None]);
        assert_eq!(f.step(true, 300, None), [Some((300 - START_SLACK, 300)), None]);
    }
}
