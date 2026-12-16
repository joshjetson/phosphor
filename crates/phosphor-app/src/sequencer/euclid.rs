//! Euclidean rhythms: k hits spread as evenly as they will go over n steps.
//!
//! A generator, not a mode. It writes ordinary steps onto one lane and
//! remembers nothing, so a pattern made with it is a pattern like any other —
//! the block, the compiler and the saved session never learn it was used.
//! That is also why there is no stored "rotation": turning the lane round is
//! moving its steps, and the steps are the record of where it was left.
//!
//! The spacing is Bjorklund's, which Toussaint showed is the one behind the
//! world's timelines (the tresillo is E(3,8), the cinquillo E(5,8)). A simpler
//! formula — light step i when `i·k mod n < k` — spaces the hits as evenly
//! but lands them on a different rotation, so the patterns a player has read
//! about would not be the ones on the screen.

use phosphor_core::chance;
use phosphor_core::pattern::{Lane, Step, MAX_STEPS};

/// Which of the first `steps` steps E(`hits`, `steps`) lights, a bit per step
/// with step 1 in bit 0. Step 1 is always a hit when there is any hit at all.
#[must_use]
pub fn rhythm(hits: usize, steps: usize) -> u32 {
    let steps = steps.min(MAX_STEPS);
    let hits = hits.min(steps);
    if hits == 0 {
        return 0;
    }
    // Bjorklund: start with k groups of "hit" and n−k of "rest", then keep
    // dealing the remainder groups onto the front ones until at most one
    // remainder is left. Each group is a run of steps, held as bits and a
    // length so a whole group can be appended in one shift.
    //
    // The first deal always happens when there is any rest at all: with a
    // single rest to begin with, skipping it would leave that rest at the
    // end (E(3,4) as x x x . rather than Toussaint's x . x x).
    let mut front: Vec<(u32, usize)> = vec![(1, 1); hits];
    let mut back: Vec<(u32, usize)> = vec![(0, 1); steps - hits];
    let mut first = true;
    while back.len() > 1 || (first && !back.is_empty()) {
        first = false;
        let paired = front.len().min(back.len());
        let rest = if front.len() > paired { front.split_off(paired) } else { back.split_off(paired) };
        for (group, tail) in front.iter_mut().zip(&back) {
            group.0 |= tail.0 << group.1;
            group.1 += tail.1;
        }
        back = rest;
    }
    let (mut bits, mut at) = (0u32, 0usize);
    for (group, len) in front.into_iter().chain(back) {
        bits |= group << at;
        at += len;
    }
    bits
}

/// How many of the first `steps` steps of a lane play — the number the hits
/// control shows. Steps masked off past the pattern's end are not counted:
/// they are not heard.
#[must_use]
pub fn hit_count(lane: &Lane, steps: usize) -> usize {
    lane.steps[..steps.min(MAX_STEPS)].iter().filter(|s| s.on).count()
}

/// Rewrite a lane's first `steps` steps to E(`hits`, `steps`).
///
/// What the lane already had is kept wherever it can be, because a hits
/// control that threw away a hand-tuned accent every time it moved would be
/// one nobody dared touch:
///
/// * a step that stays lit keeps everything — pitch, chord, accent, gate,
///   chance;
/// * a step newly lit takes the lane's first hit's pitch, chord and voicing,
///   so a bass line stays on its note, with the pattern's default gate, no
///   accent and sure to play — what `n` writes;
/// * a step that goes dark is switched off as `n` switches it off, its
///   settings left where they were;
/// * steps past the pattern's end are not touched.
pub fn spread(lane: &mut Lane, hits: usize, steps: usize, default_gate: u8) {
    let steps = steps.min(MAX_STEPS);
    let first = lane.steps[..steps].iter().find(|s| s.on).copied().unwrap_or_else(Step::silent);
    let fresh = Step {
        on: true,
        accent: false,
        gate: default_gate,
        chance: chance::ALWAYS,
        // The byte kept for ratchets is the first hit's own setting, not
        // its note, so a new hit starts without it as `n` would.
        reserved: Step::silent().reserved,
        ..first
    };
    let lit = rhythm(hits, steps);
    for (index, step) in lane.steps[..steps].iter_mut().enumerate() {
        let wanted = lit & (1 << index) != 0;
        if wanted && !step.on {
            *step = fresh;
        } else if !wanted {
            step.on = false;
        }
    }
}

/// Whether turning a lane's first `steps` steps would change what is heard.
///
/// Only a row with nothing on it, or one lit on every step with every step
/// playing the same thing, comes round unchanged — a partly lit row always
/// moves its hits, and a full row of different notes changes their order.
#[must_use]
pub fn rotation_changes_anything(lane: &Lane, steps: usize) -> bool {
    let row = &lane.steps[..steps.min(MAX_STEPS)];
    let heard = |s: &Step| (s.octave, s.key, s.chord, s.voicing, s.gate, s.accent, s.chance);
    match row.first() {
        _ if row.iter().all(|s| !s.on) => false,
        Some(first) if row.iter().all(|s| s.on) => row.iter().any(|s| heard(s) != heard(first)),
        _ => true,
    }
}

/// Turn a lane's first `steps` steps round by `by` — positive later, the
/// last step wrapping to the front. Each step travels whole, with its pitch,
/// accent and chance; the masked tail stays put.
pub fn rotate(lane: &mut Lane, steps: usize, by: i8) {
    let steps = steps.min(MAX_STEPS);
    if steps == 0 {
        return;
    }
    let by = i32::from(by).rem_euclid(steps as i32) as usize;
    lane.steps[..steps].rotate_right(by);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pattern written the way the papers print it.
    fn drawn(bits: u32, steps: usize) -> String {
        (0..steps).map(|i| if bits & (1 << i) != 0 { 'x' } else { '.' }).collect()
    }

    /// Toussaint, "The Euclidean Algorithm Generates Traditional Musical
    /// Rhythms" (2005), each checked by hand against the table there.
    #[test]
    fn the_rhythms_are_toussaints() {
        for (hits, steps, expected) in [
            (2, 3, "x.x"),
            (3, 4, "x.xx"),
            (5, 6, "x.xxxx"),
            (7, 8, "x.xxxxxx"),
            (2, 5, "x.x.."),
            (3, 7, "x.x.x.."),
            (3, 8, "x..x..x."),
            (4, 9, "x.x.x.x.."),
            (5, 8, "x.xx.xx."),
            (5, 12, "x..x.x..x.x."),
            (5, 16, "x..x..x..x..x..."),
            (7, 16, "x..x.x.x..x.x.x."),
            (9, 16, "x.xx.x.x.xx.x.x."),
            (4, 16, "x...x...x...x..."),
        ] {
            assert_eq!(drawn(rhythm(hits, steps), steps), expected, "E({hits},{steps})");
        }
    }

    /// The same algorithm written the plain way, with groups as lists of
    /// characters, so the bit packing above has something to answer to.
    fn by_lists(hits: usize, steps: usize) -> String {
        let mut front: Vec<String> = vec!["x".into(); hits];
        let mut back: Vec<String> = vec![".".into(); steps - hits];
        let mut first = true;
        while back.len() > 1 || (first && !back.is_empty()) {
            first = false;
            let paired = front.len().min(back.len());
            let joined: Vec<String> =
                front.iter().zip(&back).map(|(a, b)| format!("{a}{b}")).collect();
            let rest = if front.len() > paired { front[paired..].to_vec() } else { back[paired..].to_vec() };
            front = joined;
            back = rest;
        }
        front.concat() + &back.concat()
    }

    #[test]
    fn every_size_matches_the_plain_list_version() {
        for steps in 1..=MAX_STEPS {
            for hits in 1..=steps {
                assert_eq!(drawn(rhythm(hits, steps), steps), by_lists(hits, steps), "E({hits},{steps})");
            }
        }
    }

    #[test]
    fn none_is_empty_and_all_is_full() {
        for steps in [4, 8, 12, 16, 24, 32] {
            assert_eq!(rhythm(0, steps), 0);
            let full = if steps == 32 { u32::MAX } else { (1 << steps) - 1 };
            assert_eq!(rhythm(steps, steps), full);
            assert_eq!(rhythm(steps + 3, steps), full, "more hits than steps is every step");
            for hits in 1..=steps {
                let bits = rhythm(hits, steps);
                assert_eq!(bits.count_ones() as usize, hits, "E({hits},{steps}) count");
                assert_eq!(bits & 1, 1, "E({hits},{steps}) starts on step 1");
            }
        }
    }

    fn lane_with(on: &[usize]) -> Lane {
        let mut lane = Lane::empty();
        for &i in on {
            lane.steps[i].on = true;
        }
        lane
    }

    #[test]
    fn a_kept_hit_keeps_everything_and_a_new_one_copies_the_first() {
        // Hits on 1 and 5, both tuned by hand.
        let mut lane = lane_with(&[0, 4]);
        lane.steps[0] = Step { on: true, octave: 3, key: 7, chord: 2, voicing: 1, accent: true, gate: 120, chance: 40, reserved: [3] };
        lane.steps[4] = Step { on: true, octave: 4, key: 2, accent: true, chance: 75, ..Step::silent() };
        let kept_first = lane.steps[0];
        let kept_fifth = lane.steps[4];

        spread(&mut lane, 4, 16, 65);

        assert_eq!(lane.steps[0], kept_first);
        assert_eq!(lane.steps[4], kept_fifth);
        for i in [8, 12] {
            let step = lane.steps[i];
            assert!(step.on);
            assert_eq!((step.octave, step.key, step.chord, step.voicing), (3, 7, 2, 1), "pitch from the first hit");
            assert!(!step.accent);
            assert_eq!(step.gate, 65, "the pattern's default gate");
            assert_eq!(step.chance, chance::ALWAYS);
            assert_eq!(step.reserved, Step::silent().reserved, "the ratchet byte is not copied");
        }
    }

    #[test]
    fn a_dark_step_is_switched_off_and_nothing_else() {
        let mut lane = lane_with(&[0, 1, 2, 3]);
        lane.steps[1].accent = true;
        lane.steps[1].key = 9;
        spread(&mut lane, 1, 4, 50);
        assert!(lane.steps[0].on);
        assert!(!lane.steps[1].on);
        assert!(lane.steps[1].accent && lane.steps[1].key == 9, "settings stay under an off step");
    }

    #[test]
    fn with_no_hit_to_copy_a_new_step_is_a_fresh_one() {
        let mut lane = Lane::empty();
        spread(&mut lane, 2, 8, 70);
        let expected = Step { on: true, gate: 70, ..Step::silent() };
        assert_eq!(lane.steps[0], expected);
        assert_eq!(lane.steps[4], expected);
    }

    #[test]
    fn the_masked_tail_is_left_alone() {
        let mut lane = lane_with(&[0, 20, 31]);
        lane.steps[20].accent = true;
        let tail = lane.steps[16..].to_vec();
        spread(&mut lane, 5, 16, 50);
        rotate(&mut lane, 16, 3);
        assert_eq!(lane.steps[16..].to_vec(), tail);
    }

    #[test]
    fn rotation_carries_every_step_whole_and_wraps() {
        let mut lane = Lane::empty();
        spread(&mut lane, 3, 8, 50); // x..x..x.
        lane.steps[6].accent = true;
        lane.steps[6].chance = 30;
        let last = lane.steps[6];

        rotate(&mut lane, 8, 1);
        assert_eq!(hit_count(&lane, 8), 3);
        assert!(lane.steps[1].on && lane.steps[4].on);
        assert_eq!(lane.steps[7], last, "the step travels with its accent and chance");

        rotate(&mut lane, 8, 1);
        assert_eq!(lane.steps[0], last, "the last step wraps round to the front");

        rotate(&mut lane, 8, -2);
        assert_eq!(drawn(lane.steps[..8].iter().enumerate().fold(0, |b, (i, s)| b | (u32::from(s.on) << i)), 8), "x..x..x.");
    }

    #[test]
    fn a_turn_changes_anything_except_an_empty_or_uniform_row() {
        let mut lane = Lane::empty();
        assert!(!rotation_changes_anything(&lane, 16), "empty");
        spread(&mut lane, 16, 16, 50);
        assert!(!rotation_changes_anything(&lane, 16), "full and all alike");
        lane.steps[20].key = 4; // masked, not heard
        assert!(!rotation_changes_anything(&lane, 16));
        lane.steps[3].key = 7;
        assert!(rotation_changes_anything(&lane, 16), "full of different pitches");
        lane.steps[3].key = 0;
        lane.steps[5].on = false;
        assert!(rotation_changes_anything(&lane, 16), "a gap moves");
    }

    #[test]
    fn the_count_reads_only_the_steps_that_play() {
        let lane = lane_with(&[0, 3, 12, 20]);
        assert_eq!(hit_count(&lane, 16), 3);
        assert_eq!(hit_count(&lane, 8), 2);
        assert_eq!(hit_count(&lane, 32), 4);
    }
}
