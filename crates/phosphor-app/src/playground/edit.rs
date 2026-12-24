//! Making and changing circles: what the undo stack holds of the
//! playground, and the edits that land on it — delete, rename, paste,
//! play once, a tempo halved or doubled, the quantum and the mix length.
//!
//! An undo step holds [`Circles`]: the circles and the two settings, never
//! what is playing. Undo never stops or starts a deck — no DAW undoes a
//! launch — except that a circle undo takes away stops whatever was
//! playing it, as deleting it does.

use phosphor_core::mixer::playground::{PlayerId, Quantum};

use super::{PlaygroundState, Slot, SlotSource};
use crate::engine_build::Commands;

/// The playground as an undo step keeps it.
#[derive(Debug, Clone)]
pub struct Circles {
    slots: Vec<Slot>,
    quantum: Quantum,
    mix_bars: u32,
}

impl Circles {
    /// Whether two captures hold the same circles: their sounds by what
    /// names them, never the audio — a file that finished loading between
    /// the two is the same circle.
    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        self.quantum == other.quantum
            && self.mix_bars == other.mix_bars
            && self.slots.len() == other.slots.len()
            && self.slots.iter().zip(&other.slots).all(|(a, b)| same_slot(a, b))
    }
}

fn same_slot(a: &Slot, b: &Slot) -> bool {
    let source = match (&a.source, &b.source) {
        (SlotSource::File { path: pa, bpm: ba, bars: na, .. }, SlotSource::File { path: pb, bpm: bb, bars: nb, .. }) => {
            pa == pb && ba == bb && na == nb
        }
        (SlotSource::Track { track: ta, clip_start: ca }, SlotSource::Track { track: tb, clip_start: cb }) => {
            ta == tb && ca == cb
        }
        _ => false,
    };
    source
        && a.id == b.id
        && a.name == b.name
        && a.sync == b.sync
        && a.once == b.once
        && a.downbeat == b.downbeat
        && a.link == b.link
        && a.at == b.at
        && a.fx == b.fx
}

/// The longest name a circle keeps — what the grid's largest circle and
/// the deck strip have room for.
pub const NAME_CHARS: usize = 24;

impl PlaygroundState {
    /// The circles as an undo step keeps them, without the renders they
    /// follow the tempo with — those are made again from what is kept.
    #[must_use]
    pub fn circles(&self) -> Circles {
        let mut slots = self.slots.clone();
        for slot in &mut slots {
            slot.follow = None;
        }
        Circles { slots, quantum: self.quantum, mix_bars: self.mix_bars }
    }

    /// Put `circles` back. A circle that is gone stops whatever was playing
    /// it; a file caught loading by the step gets the sound it has landed
    /// with since; a render kept on a circle that stays is kept.
    pub fn put_circles(&mut self, circles: &Circles, song: super::Song, out: &mut Commands) {
        let mut slots = circles.slots.clone();
        // A downbeat put back moves what a deck playing it reads.
        let moved: Vec<u16> = slots
            .iter()
            .filter(|s| self.slot(s.id).is_some_and(|now| now.downbeat != s.downbeat))
            .map(|s| s.id)
            .collect();
        for slot in &mut slots {
            let now = self.slots.iter().find(|s| s.id == slot.id);
            if let (Some(now), true) = (now, slot.follow.is_none()) {
                if same_slot(now, slot) {
                    slot.follow.clone_from(&now.follow);
                }
            }
            let waiting = matches!(slot.source, SlotSource::File { pcm: None, .. }) && !self.loader.is_loading(slot.id);
            if let Some(landed) = self.landed.get(&slot.id).filter(|_| waiting) {
                landed.fill(slot);
            }
        }
        let chains: Vec<_> = self.slots.iter().map(|s| (s.id, s.fx.clone())).collect();
        self.slots = slots;
        self.cut_the_gone(out);
        // A chain put back reaches the players holding its circle.
        self.reshape_changed(&chains, out);
        let views = self.meter.views();
        for id in moved {
            if let Some(index) = self.index_of(id) {
                self.refresh_holders(index, &views, song, out);
            }
        }
        if self.quantum != circles.quantum {
            self.set_quantum(circles.quantum, out);
        }
        self.mix_bars = circles.mix_bars;
    }

    /// Take circle `index` away, stopping whatever plays it. Answers it.
    pub fn remove(&mut self, index: usize, out: &mut Commands) -> Option<Slot> {
        if index >= self.slots.len() {
            return None;
        }
        let gone = self.slots.remove(index);
        // A link into it goes with it; its undo brings both back.
        for slot in &mut self.slots {
            if slot.link.is_some_and(|l| l.to == gone.id) {
                slot.link = None;
            }
        }
        self.cut_the_gone(out);
        Some(gone)
    }

    /// Every player still holding a circle that is gone — given it, or
    /// sounding it on to a stop's quantum — stopped now, as a DAW stops a
    /// clip deleted while it plays: no deck plays what the screen cannot
    /// show. Its undo brings the circle back stopped.
    fn cut_the_gone(&mut self, out: &mut Commands) {
        for player in PlayerId::ALL {
            let held = self.on(player).or(self.meter.view(player).slot);
            if held.is_some_and(|id| self.slot(id).is_none()) {
                self.cut(player, out);
            }
        }
    }

    /// Name circle `index`: trimmed, and kept to [`NAME_CHARS`]. Answers
    /// the name it took, or `None` for nothing typed.
    pub fn rename(&mut self, index: usize, name: &str) -> Option<String> {
        let name: String = name.trim().chars().take(NAME_CHARS).collect();
        let slot = self.slots.get_mut(index).filter(|_| !name.is_empty())?;
        slot.name.clone_from(&name);
        Some(name)
    }

    /// A copy of `slot` as a new circle at `at` (or the end), with a name
    /// and an id of its own; a file shares the sound already read. Not its
    /// link: a chain passes through a circle once. Answers its index.
    pub fn paste(&mut self, slot: &Slot, at: usize) -> usize {
        let mut copy = slot.clone();
        copy.id = self.take_id();
        copy.follow = None;
        copy.link = None;
        let at = at.min(self.slots.len());
        // On a canvas, beside the circle it follows until the screen says
        // where; in the grid, the cell after it.
        copy.at = self.pinned().then(|| self.spare(super::canvas::Grid::default(), at.saturating_sub(1)));
        self.slots.insert(at, copy);
        at
    }

    /// Play circle `index` once, or loop it. Answers whether it plays once
    /// now. A deck playing it carries on as it was launched.
    pub fn toggle_once(&mut self, index: usize) -> Option<bool> {
        let slot = self.slots.get_mut(index)?;
        slot.once = !slot.once;
        Some(slot.once)
    }

    /// Circle `index`'s tempo times `factor` — a tempo guessed at double or
    /// half, put right — its bars moved with it so its length stays.
    /// Answers the new tempo, or why not: only a file has its own.
    pub fn scale_bpm(&mut self, index: usize, factor: f64, quarters_per_bar: f64) -> Result<f64, String> {
        let slot = self.slots.get_mut(index).ok_or_else(|| "no circle here".to_string())?;
        let SlotSource::File { bpm, bars, pcm, .. } = &mut slot.source else {
            return Err(format!("{} plays at the song's tempo", slot.name));
        };
        let new = crate::stretch::clamp_source_bpm(*bpm * factor);
        if (new - *bpm).abs() < f64::EPSILON {
            return Err(format!("{} is as far as it goes \u{b7} {new} bpm", slot.name));
        }
        let seconds = match pcm {
            Some(pcm) => pcm.frames() as f64 / f64::from(pcm.sample_rate.max(1.0)),
            None => f64::from(*bars) * quarters_per_bar * 60.0 / *bpm,
        };
        let length = crate::stretch::guess::bars_at(new, seconds, quarters_per_bar);
        (*bpm, *bars) = (new, length.round().max(1.0) as u32);
        Ok(new)
    }

    /// The bars an automatic mix takes, one step round
    /// [`super::decks::MIX_BARS`], longer or shorter, as the quantum steps.
    pub fn step_mix_bars(&mut self, longer: bool) -> u32 {
        let lengths = super::decks::MIX_BARS;
        let n = lengths.len();
        let at = lengths.iter().position(|&b| b == self.mix_bars).unwrap_or(3);
        let next = if longer { (at + 1) % n } else { (at + n - 1) % n };
        self.mix_bars = lengths[next];
        self.mix_bars
    }

    /// The quantum one step round `Quantum::ALL`, forward or back.
    pub fn step_quantum(&mut self, forward: bool, out: &mut Commands) -> Quantum {
        let all = Quantum::ALL;
        let at = all.iter().position(|&q| q == self.quantum).unwrap_or(2);
        let next = if forward { (at + 1) % all.len() } else { (at + all.len() - 1) % all.len() };
        self.set_quantum(all[next], out);
        self.quantum
    }

    /// A copy of circle `index`, for the clipboard — or why not: a file
    /// still loading has no sound yet to share with its copy.
    pub fn copy(&self, index: usize) -> Result<Slot, String> {
        let slot = self.slots.get(index).ok_or_else(|| "no circle here \u{b7} a adds one".to_string())?;
        if self.loader.is_loading(slot.id) {
            return Err(format!("{} is still loading \u{b7} a moment", slot.name));
        }
        let mut slot = slot.clone();
        slot.follow = None;
        Ok(slot)
    }
}
