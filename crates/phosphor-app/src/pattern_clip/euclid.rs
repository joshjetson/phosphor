//! Euclidean rhythms as Strudel spells them, so a pattern pasted from
//! Strudel plays the same hits here.
//!
//! Strudel's Bjorklund (`packages/pattern/euclid.mjs`) stops dealing as soon
//! as either pile is down to one group, where Toussaint's — the one the step
//! sequencer uses ([`crate::sequencer::euclid`]) — deals once more. The two
//! agree on the classic timelines but not everywhere: E(3,4) is `x x x .`
//! here and `x . x x` on the sequencer. The sequencer keeps its own; this is
//! the live coder's.

/// The most steps a rhythm spreads over: a bit each in the answer.
pub const MAX_STEPS: u32 = 64;

/// The steps of E(`hits`, `steps`) that sound, step 0 in bit 0 — turned
/// right by `rotation` as Strudel turns it (`rim(3,8,1)` is
/// `- rim - - rim - - rim`), and the gaps played instead when `invert`
/// (Strudel's negative hits).
#[must_use]
pub fn rhythm(hits: u32, steps: u32, rotation: u32, invert: bool) -> u64 {
    let steps = steps.clamp(1, MAX_STEPS);
    let hits = hits.min(steps);
    let mut bits = 0u64;
    for (j, on) in bjorklund(hits as usize, steps as usize).into_iter().enumerate() {
        if on != invert {
            bits |= 1 << j;
        }
    }
    let r = rotation % steps;
    if r == 0 {
        return bits;
    }
    // Step j plays what step j - r played.
    let all = if steps == 64 { u64::MAX } else { (1u64 << steps) - 1 };
    ((bits << r) | (bits >> (steps - r))) & all
}

/// Strudel's `_bjorklund`, dealt iteratively: `left` when the hits are the
/// bigger pile, `right` when the rests are, until either pile is one group
/// or none.
fn bjorklund(ons: usize, steps: usize) -> Vec<bool> {
    let mut counts = (ons, steps - ons);
    let mut xs: Vec<Vec<bool>> = vec![vec![true]; ons];
    let mut ys: Vec<Vec<bool>> = vec![vec![false]; steps - ons];
    while counts.0.min(counts.1) > 1 {
        let (on, off) = counts;
        if on > off {
            let rest = xs.split_off(off);
            xs = zip_concat(xs, ys);
            ys = rest;
            counts = (off, on - off);
        } else {
            let rest = ys.split_off(on);
            xs = zip_concat(xs, ys);
            ys = rest;
            counts = (on, off - on);
        }
    }
    xs.into_iter().chain(ys).flatten().collect()
}

fn zip_concat(xs: Vec<Vec<bool>>, ys: Vec<Vec<bool>>) -> Vec<Vec<bool>> {
    xs.into_iter()
        .zip(ys)
        .map(|(mut a, b)| {
            a.extend(b);
            a
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(bits: u64, steps: u32) -> String {
        (0..steps).map(|j| if bits >> j & 1 == 1 { 'x' } else { '.' }).collect()
    }

    /// Strudel's source, transcribed line for line — recursion, `splitAt`,
    /// `zipWith` and all — to hold the dealing above to it for every
    /// rhythm up to sixteen steps.
    fn strudel(ons: usize, steps: usize) -> String {
        type Piles = (Vec<Vec<u8>>, Vec<Vec<u8>>);
        fn split_at(n: usize, v: Vec<Vec<u8>>) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
            let n = n.min(v.len());
            (v[..n].to_vec(), v[n..].to_vec())
        }
        fn zip_with(a: Vec<Vec<u8>>, b: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
            a.into_iter().zip(b).map(|(x, y)| [x, y].concat()).collect()
        }
        fn left(n: (usize, usize), x: Piles) -> ((usize, usize), Piles) {
            let (ons, offs) = n;
            let (xs, ys) = x;
            let (a, b) = split_at(offs, xs);
            ((offs, ons - offs), (zip_with(a, ys), b))
        }
        fn right(n: (usize, usize), x: Piles) -> ((usize, usize), Piles) {
            let (ons, offs) = n;
            let (xs, ys) = x;
            let (a, b) = split_at(ons, ys);
            ((ons, offs - ons), (zip_with(xs, a), b))
        }
        fn go(n: (usize, usize), x: Piles) -> Piles {
            let (ons, offs) = n;
            if ons.min(offs) <= 1 {
                return x;
            }
            let (n, x) = if ons > offs { left(n, x) } else { right(n, x) };
            go(n, x)
        }
        let (xs, ys) = go((ons, steps - ons), (vec![vec![1]; ons], vec![vec![0]; steps - ons]));
        xs.concat().into_iter().chain(ys.concat()).map(|b| if b == 1 { 'x' } else { '.' }).collect()
    }

    #[test]
    fn every_rhythm_to_sixteen_steps_is_strudels() {
        for steps in 1..=16u32 {
            for hits in 0..=steps {
                let want = strudel(hits as usize, steps as usize);
                assert_eq!(drawn(rhythm(hits, steps, 0, false), steps), want, "({hits},{steps})");
            }
        }
    }

    #[test]
    fn the_known_table() {
        for (hits, steps, want) in [
            (3, 8, "x..x..x."),
            (5, 8, "x.xx.xx."),
            (7, 16, "x..x.x.x..x.x.x."),
            (2, 5, "x.x.."),
            (3, 4, "xxx."),
            (5, 6, "xxxxx."),
            (15, 16, "xxxxxxxxxxxxxxx."),
            (4, 16, "x...x...x...x..."),
            (0, 8, "........"),
            (8, 8, "xxxxxxxx"),
        ] {
            assert_eq!(drawn(rhythm(hits, steps, 0, false), steps), want, "({hits},{steps})");
        }
        // Every E(n-1, n) is n-1 hits then a rest, as Strudel plays it.
        for n in 2..=16u32 {
            let want = format!("{}.", "x".repeat(n as usize - 1));
            assert_eq!(drawn(rhythm(n - 1, n, 0, false), n), want);
        }
    }

    #[test]
    fn turned_and_inverted_as_strudel_does() {
        assert_eq!(drawn(rhythm(3, 8, 1, false), 8), ".x..x..x");
        assert_eq!(drawn(rhythm(3, 8, 8, false), 8), "x..x..x.");
        assert_eq!(drawn(rhythm(3, 8, 0, true), 8), ".xx.xx.x");
        assert_eq!(rhythm(64, 64, 5, false), u64::MAX);
    }
}
