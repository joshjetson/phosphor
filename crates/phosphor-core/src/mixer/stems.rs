//! Stems: every strip that plays into the master, taken as it goes in, in
//! the one pass that renders the mix.
//!
//! An offline render of stems asks for the strips it wants — a track or a
//! group that plays straight into the master, or a return — and each block
//! leaves each one's sound here, exactly the samples it added to the
//! master: after its own inserts, fader and pan, before the master's
//! inserts, fader and limiter. So the stems of a song add up to its mix
//! before the master, and line up with it and with each other to the
//! sample, by construction rather than by care: they are the mix, taken
//! apart where it is summed.
//!
//! Held back as the mix is (see [`super::compensation`]): a track's or a
//! group's stem by the hold-back of the tracks' direct sum to meet the
//! latest return, and every stem by however late the master's own inserts
//! make the mix — which no stem goes through, but the file beside them
//! does. Each stem's line keeps that delay, so it lands where the master
//! heard it.
//!
//! Never on the live engine. The buffers are made when the stems are asked
//! for, off any audio thread, and a block only copies into them — from its
//! first frame: an offline render never counts in, so its blocks are never
//! split in two (`count_in`), and a stem holds the whole block it was in.

use super::compensation::DelayLine;
use super::*;

/// A strip a stem is taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stem {
    /// A track or a group that plays into the master, by its id. A track
    /// in a group plays into its group, and its sound is in the group's.
    Strip(usize),
    /// A return, by its slot.
    Return(usize),
}

/// One stem's last block.
struct Tap {
    left: Vec<f32>,
    right: Vec<f32>,
    /// Its hold-back, when the mix has one.
    line: Option<DelayLine>,
    /// A track's or a group's, which moves with the direct sum's.
    direct: bool,
}

/// Every stem asked for, and which strip feeds which.
pub(super) struct StemTaps {
    taps: Vec<Tap>,
    /// By the track's place in the mixer's list: its tap. A walk of the
    /// list once, when the stems are asked for; a look-up a strip a block.
    of_track: Vec<Option<usize>>,
    of_return: [Option<usize>; MAX_RETURNS],
    /// Frames the master's inserts hold the mix back by.
    master: usize,
}

impl StemTaps {
    /// What the tap of the track at `index` is, if it has one.
    pub(super) fn track(&self, index: usize) -> Option<usize> {
        self.of_track.get(index).copied().flatten()
    }

    /// What the tap of the return in `slot` is, if it has one.
    pub(super) fn bus(&self, slot: usize) -> Option<usize> {
        self.of_return.get(slot).copied().flatten()
    }

    /// Tap `tap` takes this block's `frames` of a strip that played into
    /// the master — `left`/`right` as it went in — or silence, when it did
    /// not play this block.
    pub(super) fn take(&mut self, tap: usize, frames: usize, played: Option<(&[f32], &[f32])>) {
        let tap = &mut self.taps[tap];
        match played {
            Some((left, right)) => {
                tap.left[..frames].copy_from_slice(&left[..frames]);
                tap.right[..frames].copy_from_slice(&right[..frames]);
            }
            None => {
                tap.left[..frames].fill(0.0);
                tap.right[..frames].fill(0.0);
            }
        }
        tap.hold_back(frames);
    }

    /// The return `bus` played into the master — or did not, this block:
    /// tap `tap` takes the same samples.
    pub(super) fn take_return(&mut self, tap: usize, frames: usize, bus: &BusStrip, played: bool) {
        let tap = &mut self.taps[tap];
        if played {
            let (gain_l, gain_r) = bus.return_gains();
            for i in 0..frames {
                tap.left[i] = bus.buf_l[i] * gain_l;
                tap.right[i] = bus.buf_r[i] * gain_r;
            }
        } else {
            tap.left[..frames].fill(0.0);
            tap.right[..frames].fill(0.0);
        }
        tap.hold_back(frames);
    }

    /// The direct sum's hold-back moved to `frames`: every track's and
    /// group's tap moves with it.
    pub(super) fn retime_direct(&mut self, frames: usize, step: f64, wait: usize) {
        let master = self.master;
        for line in self.taps.iter_mut().filter(|t| t.direct).filter_map(|t| t.line.as_mut()) {
            line.retime(frames + master, step, wait);
        }
    }
}

impl Tap {
    /// Through the hold-back every block, silent ones too, so the line
    /// moves on as the mix's do.
    fn hold_back(&mut self, frames: usize) {
        if let Some(line) = self.line.as_mut() {
            line.process(&mut self.left[..frames], &mut self.right[..frames]);
        }
    }
}

impl Mixer {
    /// Take `stems` from every block from now on, for an offline render
    /// whose master inserts hold the mix back by `master` frames (the
    /// plan's [`Compensation::master`]). Never on the live engine: this
    /// makes the buffers, and the strips must stand as they will for the
    /// whole render — called once the song's commands have all been
    /// applied.
    pub fn tap_stems(&mut self, stems: &[Stem], master: usize) {
        let frames = self.max_buffer_size;
        let (delay, room) = self.direct_pdc.as_ref().map_or((0, 0), |l| (l.frames(), l.room()));
        let line = |frames: usize, room: usize| (frames > 0 || room > 0).then(|| DelayLine::keeping(frames, room));
        let mut of_track = vec![None; self.tracks.len()];
        let mut of_return = [None; MAX_RETURNS];
        let mut taps = Vec::with_capacity(stems.len());
        for (at, stem) in stems.iter().enumerate() {
            // Every stem has its tap, found or not, so the caller's list
            // and the taps keep the same places: a strip that is not there
            // is a silent stem.
            let tap = |line, direct| Tap { left: vec![0.0; frames], right: vec![0.0; frames], line, direct };
            match *stem {
                Stem::Strip(id) => {
                    if let Some(index) = self.tracks.iter().position(|t| t.id == id) {
                        of_track[index] = Some(at);
                    }
                    taps.push(tap(line(delay + master, room + master), true));
                }
                Stem::Return(slot) => {
                    if let Some(entry) = of_return.get_mut(slot) {
                        *entry = Some(at);
                    }
                    taps.push(tap(line(master, master), false));
                }
            }
        }
        self.stems = Some(StemTaps { taps, of_track, of_return, master });
    }

    /// Stem `index` of those [`Mixer::tap_stems`] asked for, as the last
    /// block left it: `frames` of left and right.
    #[must_use]
    pub fn stem(&self, index: usize, frames: usize) -> (&[f32], &[f32]) {
        match self.stems.as_ref().and_then(|s| s.taps.get(index)) {
            Some(tap) => (&tap.left[..frames], &tap.right[..frames]),
            None => (&[], &[]),
        }
    }
}
