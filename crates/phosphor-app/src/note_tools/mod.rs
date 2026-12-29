//! The piano roll's note tools: quantize, and the edits musicians reach
//! for daily — legato, chop, glue, duplicate, reverse, invert, fit to
//! scale, strum, humanize, velocity, overlaps and "select by".
//!
//! Every tool here is a function of a clip's notes, the notes it is aimed
//! at (by their place in the list) and its settings. None knows about
//! keys, the screen, undo or the engine: the front end picks the target —
//! the highlight, the edit-mode selection, or the whole clip — runs one of
//! these, takes one undo step and sends the clip to the audio thread.
//! A tool returns the notes that are its result, by their new places, so
//! the selection can follow them when a tool adds or removes notes.
//!
//! Positions are ticks from the clip's start, within `len`, the clip's
//! content (one time round, on a looped clip).

mod pitch;
mod quantize;
mod time;
mod velocity;

#[cfg(test)]
mod tests;

pub use pitch::{fit_to_scale, invert, scale_step, Pivot};
pub use quantize::{quantize, Quantize, GRIDS};
pub use time::{chop, chop_at, duplicate, glue, legato, overlaps, reverse, strum};
pub use velocity::{humanize, select_by, velocity, Humanize, SelectBy};

use phosphor_core::clip::NoteSnapshot;

/// The shortest note a tool leaves: a 64th, the recorder's and the edge
/// drag's floor.
pub const MIN_LEN: i64 = phosphor_core::transport::Transport::PPQ / 16;

/// Keep the notes `keep` says, in their order, and say where each kept
/// one went: the old place to the new.
fn retain(notes: &mut Vec<NoteSnapshot>, keep: &[bool]) -> Vec<Option<usize>> {
    let mut map = Vec::with_capacity(notes.len());
    let mut at = 0;
    for &k in keep {
        map.push(k.then_some(at));
        at += usize::from(k);
    }
    let mut i = 0;
    notes.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    map
}

/// Two strikes of one key on one tick are one note heard twice as loud,
/// which can only be deleted twice: of each such pair the harder hit
/// stays. Says where every note went — one dropped, to the hit it became.
/// The rule the recorder and quantize have always kept.
fn drop_doubles(notes: &mut Vec<NoteSnapshot>) -> Vec<Option<usize>> {
    let mut keep = vec![true; notes.len()];
    let mut became: Vec<usize> = (0..notes.len()).collect();
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&i| (notes[i].note, notes[i].start_tick, std::cmp::Reverse(notes[i].velocity)));
    for pair in order.windows(2) {
        let (a, b) = (&notes[pair[0]], &notes[pair[1]]);
        if a.note == b.note && a.start_tick == b.start_tick {
            keep[pair[1]] = false;
            became[pair[1]] = became[pair[0]];
        }
    }
    let map = retain(notes, &keep);
    became.iter().map(|&b| map[b]).collect()
}

/// The places `picked` hold after `map`, each once.
fn follow(picked: &[usize], map: &[Option<usize>]) -> Vec<usize> {
    let mut out: Vec<usize> = picked.iter().filter_map(|&i| map.get(i).copied().flatten()).collect();
    out.sort_unstable();
    out.dedup();
    out
}
