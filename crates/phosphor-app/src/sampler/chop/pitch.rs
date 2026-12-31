//! Finding where the notes change: the `pitch · chord changes` listen.
//!
//! The level detector in [`super::onset`] hears hits — jumps in loudness —
//! and a chord held legato into the next is not one. This reads the
//! recording's spectral flux instead (see [`phosphor_dsp::onset`]): how
//! much new sound arrives in each 5 ms hop, whatever the level does. A
//! change of chord, a plucked note, a strum and a drum hit all arrive as a
//! burst of it.
//!
//! Like the level detector it is split by cost: [`FluxCurve::analyse`]
//! reads every frame once — the expensive part, a window's spectrum a hop
//! — and [`FluxCurve::pick`] walks the hops at a sensitivity, cheap enough
//! for every press of the key that turns it.
//!
//! A hop is a change when its flux
//!
//! 1. reaches far enough towards the biggest change in the recording — a
//!    share of it the sensitivity sets;
//! 2. stands above the flux around it, 300 ms either side, by a factor the
//!    sensitivity sets too: an adaptive threshold, so a busy passage asks
//!    more of a change than a quiet one;
//! 3. is the biggest within a flam either side; and its hop is not silence.

use phosphor_dsp::onset::{spectral_flux, WINDOW};
use phosphor_plugin::sample::SamplePcm;

use super::bands::hop_energies;
use super::markers::{ms_to_frames, Marker, MIN_GAP_MS};
use super::onset::{steepest_jump, to_db, FLOOR_DB, HOP_MS, PRE_ROLL_MS};
use super::Band;

/// How far either side of a hop the flux around it is averaged.
const LOCAL_MS: f32 = 300.0;

/// How far a hop's level must climb over the loudest of the few before it
/// to be a struck note's edge: a pluck, a strum, a chord struck after a
/// gap. A chord slid into the next at the same level never climbs that.
const EDGE_RISE_DB: f32 = 6.0;

/// The hops a rise is measured over — 20 ms, as the level detector does.
const EDGE_LOOKBACK: usize = 4;

/// How near its top the flux must stay for a hop to be on a burst's
/// plateau.
const PLATEAU: f32 = 0.7;

/// What a sensitivity asks of a change: `(share of the biggest change,
/// factor over the flux around it)`. Geometric between the ends, as the
/// level detector's are: at the bottom only changes a third the size of
/// the biggest, three times their surroundings; at the top a fiftieth,
/// and a fifth over.
pub fn thresholds(sensitivity: f32) -> (f32, f32) {
    let s = sensitivity.clamp(0.0, 1.0);
    (0.3 * (0.02f32 / 0.3).powf(s), 3.0 * (1.2f32 / 3.0).powf(s))
}

/// One region's flux, read once and picked from as often as the
/// sensitivity changes.
#[derive(Debug, Clone)]
pub struct FluxCurve {
    start: u64,
    hop: u64,
    /// A flam's width in hops: no two changes closer.
    gap: usize,
    flux: Vec<f32>,
    /// The mean flux [`LOCAL_MS`] either side of each hop.
    local: Vec<f32>,
    /// Each hop's level, dB: a change in silence is no change.
    level: Vec<f32>,
    /// The biggest change in the region.
    peak: f32,
}

impl FluxCurve {
    /// Read `start..end` of `pcm`, telling `keep_going` how many frames are
    /// read as it goes; `None` when it answers false.
    pub fn analyse(pcm: &SamplePcm, start: u64, end: u64, keep_going: &mut dyn FnMut(u64) -> bool) -> Option<Self> {
        let hop = ms_to_frames(HOP_MS, pcm.sample_rate).max(1);
        let end = end.min(pcm.frames());
        let region = (start as usize, end.max(start) as usize);
        let channels = usize::from(pcm.channels.max(1));
        let flux = spectral_flux(&pcm.data, channels, region, pcm.sample_rate, hop as usize, &mut |k| {
            keep_going(k as u64 * hop)
        })?;
        let level: Vec<f32> = hop_energies(pcm, start, end, Band::Full, hop).into_iter().map(to_db).collect();
        let reach = ((LOCAL_MS / HOP_MS) as usize).max(1);
        let mut sums = Vec::with_capacity(flux.len() + 1);
        sums.push(0.0f64);
        for &f in &flux {
            sums.push(sums[sums.len() - 1] + f64::from(f));
        }
        let local = (0..flux.len())
            .map(|k| {
                let (lo, hi) = (k.saturating_sub(reach), (k + reach + 1).min(flux.len()));
                ((sums[hi] - sums[lo]) / (hi - lo) as f64) as f32
            })
            .collect();
        let peak = flux.iter().copied().fold(0.0f32, f32::max);
        let gap = ((ms_to_frames(MIN_GAP_MS, pcm.sample_rate) / hop) as usize).max(1);
        Some(Self { start, hop, gap, flux, local, level, peak })
    }

    /// The cuts at `sensitivity` (0..=1), each placed just ahead of the
    /// change it marks. O(hops × flam width).
    pub fn pick(&self, pcm: &SamplePcm, sensitivity: f32) -> Vec<Marker> {
        if self.peak <= 0.0 {
            return Vec::new();
        }
        let (share, over) = thresholds(sensitivity);
        let floor = share * self.peak;
        let pre_roll = ms_to_frames(PRE_ROLL_MS, pcm.sample_rate);
        // A hop's window reaches half its width ahead: the change it hears
        // may be in a hop still to come, so the loudest of those is the
        // level that says whether there is sound at all.
        let ahead = (WINDOW as u64 / 2).div_ceil(self.hop) as usize;
        let sounding = |k: usize| {
            self.level[k.min(self.level.len())..(k + ahead + 1).min(self.level.len())].iter().any(|&db| db >= FLOOR_DB)
        };
        (0..self.flux.len())
            .filter(|&k| {
                let f = self.flux[k];
                if f < floor || f < over * self.local[k] || !sounding(k) {
                    return false;
                }
                let (lo, hi) = (k.saturating_sub(self.gap), (k + self.gap + 1).min(self.flux.len()));
                !(lo..hi).any(|m| self.flux[m] > f || (self.flux[m] == f && m < k))
            })
            .map(|k| {
                // A change heard while the window still reaches back past
                // the region's start was heard against the silence before
                // it: it is the sound the region opens on, and its cut is
                // the region's first frame, as the level detector's is.
                let at = if k < ahead {
                    self.start
                } else {
                    let first = self.burst_start(k, ahead);
                    self.edge(pcm, first, ahead).unwrap_or(self.start + first as u64 * self.hop)
                };
                let frame = at.saturating_sub(pre_roll).max(self.start);
                let strength = 20.0 * (self.flux[k] / self.peak).log10();
                let cut = Marker::at(pcm, frame, strength, false);
                if cut.frame < self.start {
                    Marker { frame: self.start, ..cut }
                } else {
                    cut
                }
            })
            .collect()
    }

    /// Where the burst that tops out at `k` began: the earliest hop, at
    /// most `ahead` back, from which the flux stays within [`PLATEAU`] of
    /// its top. A chord slid into the next spreads its burst over a few
    /// hops of nearly the same height, and the top of it can be any of
    /// them — the hops after the change as often as the one it is on; the
    /// start of the plateau is where the change is.
    fn burst_start(&self, k: usize, ahead: usize) -> usize {
        let floor = PLATEAU * self.flux[k];
        let mut first = k;
        while first > k.saturating_sub(ahead) && self.flux[first - 1] >= floor {
            first -= 1;
        }
        first
    }

    /// A struck change's edge, which the flux only finds to within its
    /// window: the first hop from half a window before `k` to a whole one
    /// after — a sharp attack shows in the flux as soon as the window's
    /// leading edge touches it — whose level climbs [`EDGE_RISE_DB`] over
    /// the hops before it; and in it, as the level detector finds an
    /// attack, the steepest jump on the recording. A chord slid into the
    /// next has no such climb, and keeps the flux's hop.
    fn edge(&self, pcm: &SamplePcm, k: usize, ahead: usize) -> Option<u64> {
        // Over the loudest of the hops before, not the quietest: a held
        // chord's beating swells and dips by more than the climb, but a
        // swell only comes back to where the last one was.
        let climbs = |m: usize| {
            let before = self.level[m.saturating_sub(EDGE_LOOKBACK)..m].iter().copied().fold(f32::MIN, f32::max);
            m > 0 && self.level[m] - before >= EDGE_RISE_DB
        };
        let lo = k.saturating_sub(ahead);
        let hi = (k + 2 * ahead + 1).min(self.level.len());
        let m = (lo..hi).find(|&m| climbs(m))?;
        let from = self.start + (m as u64 - 1) * self.hop;
        let to = (self.start + (m as u64 + 1) * self.hop).min(pcm.frames());
        steepest_jump(pcm, from, to, self.hop).map(|(at, _)| at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::chop::testkit::{chords, Voicing};

    const RATES: [f32; 2] = [44_100.0, 48_000.0];

    fn cuts(pcm: &SamplePcm, sensitivity: f32) -> Vec<u64> {
        let curve = FluxCurve::analyse(pcm, 0, pcm.frames(), &mut |_| true).unwrap();
        curve.pick(pcm, sensitivity).iter().map(|m| m.frame).collect()
    }

    /// Every change found once, each cut no more than 12 ms ahead of it —
    /// a chord slid legato into the next is only heard to within its
    /// window — and never after it by more than the quiet first 2 ms of a
    /// soft attack.
    fn assert_finds(found: &[u64], truth: &[usize], rate: f32, what: &str) {
        let (early, late) = (ms_to_frames(12.0, rate), ms_to_frames(2.0, rate));
        assert_eq!(found.len(), truth.len(), "{what} at {rate}: cut at {found:?}, changes at {truth:?}");
        for (&cut, &change) in found.iter().zip(truth) {
            let change = change as u64;
            assert!(cut <= change + late && cut + early >= change, "{what} at {rate}: the change at {change} was cut at {cut}");
        }
    }

    #[test]
    fn legato_chords_are_cut_at_every_change() {
        for rate in RATES {
            let (pcm, changes) = chords(rate, Voicing::Legato);
            assert_finds(&cuts(&pcm, super::super::onset::DEFAULT_SENSITIVITY), &changes, rate, "legato");
        }
    }

    #[test]
    fn plucked_and_struck_chords_are_cut_at_every_change() {
        for rate in RATES {
            for voicing in [Voicing::Plucked, Voicing::Restruck] {
                let (pcm, changes) = chords(rate, voicing);
                assert_finds(&cuts(&pcm, super::super::onset::DEFAULT_SENSITIVITY), &changes, rate, &format!("{voicing:?}"));
            }
        }
    }

    #[test]
    fn more_sensitivity_never_finds_fewer_changes() {
        let (pcm, _) = chords(48_000.0, Voicing::Plucked);
        let curve = FluxCurve::analyse(&pcm, 0, pcm.frames(), &mut |_| true).unwrap();
        let counts: Vec<usize> = (0..=10).map(|i| curve.pick(&pcm, i as f32 / 10.0).len()).collect();
        assert!(counts.windows(2).all(|w| w[0] <= w[1]), "{counts:?}");
    }

    #[test]
    fn silence_has_no_changes_and_a_stop_is_heard() {
        let silence = SamplePcm { data: vec![0.0; 48_000], channels: 1, sample_rate: 48_000.0 };
        assert!(cuts(&silence, 1.0).is_empty());
        assert!(FluxCurve::analyse(&silence, 0, 48_000, &mut |_| false).is_none());
    }
}
