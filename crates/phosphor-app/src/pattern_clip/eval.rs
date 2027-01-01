//! Playing a pattern's tree over time: which events fall in a span of
//! cycles.
//!
//! The model is Strudel's. An event has a *whole* — the span it lasts — and
//! a *part*, the piece of it inside the span asked about; it is heard where
//! the two start together, which is how an event that began in an earlier
//! cycle (`bd/2` in its second cycle) is not struck twice. Time goes in
//! exact fractions ([`Rat`]), and every step of the walk spends from a
//! budget, so a pattern nested into millions of events stops with a
//! refusal instead of holding the screen.

use super::parse::Node;
use super::rat::Rat;

/// One event: the note, the span it lasts and the piece of it asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hap {
    pub whole: (Rat, Rat),
    pub part: (Rat, Rat),
    pub note: u8,
}

impl Hap {
    /// Whether this piece is where the event is struck.
    #[must_use]
    pub fn is_onset(&self) -> bool {
        self.part.0 == self.whole.0
    }
}

/// Why a walk stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// More events, or more work, than the budget.
    TooMany,
    /// Times finer than the fractions can hold.
    TooFine,
}

type Walk = Result<(), Stop>;

fn fine<T>(x: Option<T>) -> Result<T, Stop> {
    x.ok_or(Stop::TooFine)
}

fn spend(budget: &mut u32) -> Walk {
    *budget = budget.checked_sub(1).ok_or(Stop::TooMany)?;
    Ok(())
}

/// Every event of `node` touching cycles `b..e`, onto `out`.
pub fn query(node: &Node, b: Rat, e: Rat, out: &mut Vec<Hap>, budget: &mut u32) -> Walk {
    if b >= e {
        return Ok(());
    }
    spend(budget)?;
    match node {
        Node::Rest => Ok(()),
        Node::Note(note) => {
            for c in b.floor()..e.ceil() {
                spend(budget)?;
                let (cb, ce) = (Rat::int(c), Rat::int(c + 1));
                let part = (b.max(cb), e.min(ce));
                if part.0 < part.1 {
                    out.push(Hap { whole: (cb, ce), part, note: *note });
                }
            }
            Ok(())
        }
        Node::Stack(layers) => layers.iter().try_for_each(|layer| query(layer, b, e, out, budget)),
        Node::Fast(child, k) => {
            let from = out.len();
            query(child, fine(b.mul(*k))?, fine(e.mul(*k))?, out, budget)?;
            for hap in &mut out[from..] {
                *hap = map(hap, |t| t.div(*k))?;
            }
            Ok(())
        }
        Node::Seq(steps) => seq(steps, b, e, out, budget),
        Node::Degrade(child, chance, seed) => {
            let from = out.len();
            query(child, b, e, out, budget)?;
            let mut kept = from;
            for i in from..out.len() {
                if coin(*seed, out[i].whole.0) >= *chance {
                    out[kept] = out[i];
                    kept += 1;
                }
            }
            out.truncate(kept);
            Ok(())
        }
        Node::Euclid(child, hits, steps, rotation) => euclid(child, (*hits, *steps, *rotation), b, e, out, budget),
    }
}

/// An event with both of its spans put through `f`.
fn map(hap: &Hap, f: impl Fn(Rat) -> Option<Rat>) -> Result<Hap, Stop> {
    Ok(Hap {
        whole: (fine(f(hap.whole.0))?, fine(f(hap.whole.1))?),
        part: (fine(f(hap.part.0))?, fine(f(hap.part.1))?),
        note: hap.note,
    })
}

/// Steps sharing each cycle by weight: each squeezed into its slot, and
/// played at the cycle the slot is in — so `[<a b> c]` is `a c`, then `b c`.
fn seq(steps: &[(Node, Rat)], b: Rat, e: Rat, out: &mut Vec<Hap>, budget: &mut u32) -> Walk {
    let total = steps.iter().try_fold(Rat::ZERO, |sum, (_, w)| sum.add(*w));
    let total = fine(total)?;
    if !total.is_positive() {
        return Ok(());
    }
    for c in b.floor()..e.ceil() {
        let cycle = Rat::int(c);
        let mut at = Rat::ZERO;
        for (node, weight) in steps {
            spend(budget)?;
            let slot_b = fine(cycle.add(fine(at.div(total))?))?;
            at = fine(at.add(*weight))?;
            let slot_e = fine(cycle.add(fine(at.div(total))?))?;
            let (qb, qe) = (b.max(slot_b), e.min(slot_e));
            if qb >= qe {
                continue;
            }
            // Slot time to the step's own, where its cycle `c` is the slot.
            let scale = fine(total.div(*weight))?;
            let inward = |t: Rat| cycle.add(t.sub(slot_b)?.mul(scale)?);
            let outward = |t: Rat| slot_b.add(t.sub(cycle)?.div(scale)?);
            let from = out.len();
            query(node, fine(inward(qb))?, fine(inward(qe))?, out, budget)?;
            for hap in &mut out[from..] {
                *hap = map(hap, outward)?;
            }
        }
    }
    Ok(())
}

/// `node(hits,steps,rotation)`: the rhythm's hits, each taking the value
/// `node` has while it sounds — Strudel's `struct`, so `[bd sn](3,8)` is
/// bd, bd, sn.
fn euclid(node: &Node, (hits, steps, rotation): (u32, u32, u32), b: Rat, e: Rat, out: &mut Vec<Hap>, budget: &mut u32) -> Walk {
    let bits = crate::sequencer::euclid::rhythm(hits as usize, steps as usize);
    let n = i128::from(steps);
    for c in b.floor()..e.ceil() {
        for j in 0..steps {
            spend(budget)?;
            // Strudel's turn: `rim(3,8,1)` is `- rim - - rim - - rim`.
            if bits >> ((j + steps - rotation) % steps) & 1 == 0 {
                continue;
            }
            let at = |k: i128| Rat::new(i128::from(c) * n + k, n);
            let whole = (fine(at(i128::from(j)))?, fine(at(i128::from(j) + 1))?);
            let part = (b.max(whole.0), e.min(whole.1));
            if part.0 >= part.1 {
                continue;
            }
            let mut values = Vec::new();
            query(node, whole.0, whole.1, &mut values, budget)?;
            for value in values {
                let piece = (part.0.max(value.part.0), part.1.min(value.part.1));
                if piece.0 < piece.1 {
                    spend(budget)?;
                    out.push(Hap { whole, part: piece, note: value.note });
                }
            }
        }
    }
    Ok(())
}

/// The random drop's coin for an event struck at `t`: the same every time
/// the pattern is read, different for each `?` and each moment.
fn coin(seed: u32, t: Rat) -> f64 {
    let (n, d) = t.parts();
    let x = (u64::from(seed) << 32) ^ (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (d as u64).rotate_left(17);
    (super::mix(x) >> 11) as f64 / (1u64 << 53) as f64
}
