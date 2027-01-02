//! The pitch of a whole recording at once, for the take editor: every hop
//! heard with the voice on both sides of it, every plausible period kept,
//! and the path through them chosen afterwards.
//!
//! The live tracker must say a pitch the moment a hop ends, from what it
//! has heard so far. A recording is all there, so this listens the other
//! way round:
//!
//! 1. The voice is low-passed and decimated by the live tracker's own
//!    front, so the two hear the same signal.
//! 2. At every hop, YIN's normalised difference on a window **centred on
//!    the hop** — each lag's window centred, so a glide is heard where it
//!    is rather than half a window late — and every dip under
//!    [`CANDIDATE`], the deepest [`KEPT`] of them, are candidates.
//! 3. A Viterbi pass ([`super::path`]) chooses one candidate or silence a
//!    hop, paying for each hop's match and for every jump between hops:
//!    the smoothing of pYIN (Mauch and Dixon 2014), with the whole
//!    recording as its look-ahead.
//! 4. The candidate chosen is refined at the full rate, the live tracker's
//!    parabola through the floor.

use super::front::{floor_between, Front};
use super::{floor_of, vertex, TRACK_COARSE_HZ, TRACK_HOP_S};

/// The range listened over: a low bass to a soprano's top. The path's
/// continuity, not a narrow range, keeps it off the octaves.
pub(crate) const LOWEST_HZ: f64 = 60.0;
pub(crate) const HIGHEST_HZ: f64 = 1_200.0;

/// Dips under this are candidates; the deepest `KEPT` a hop are kept.
const CANDIDATE: f64 = 0.6;
const KEPT: usize = 5;
/// How much worse a period may match than its multiple and still stand for
/// it.
const AS_WELL: f64 = 0.06;

/// Under this mean square, a window is silence: about −60 dBFS RMS.
const GATE: f64 = 1.0e-6;

/// The longest full-rate window a refinement reads.
const MOST_REFINE: usize = 2_048;

/// One plausible period at a hop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Candidate {
    /// The period, coarse samples, between whole lags.
    pub period: f64,
    /// Its normalised difference at the floor: 0 a perfect period.
    pub dip: f64,
}

/// Every hop's candidates, and whether the hop was loud enough to hear.
pub(crate) struct Heard {
    pub hops: Vec<Vec<Candidate>>,
    pub loud: Vec<bool>,
}

/// A recording's pitch, hop by hop.
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    /// Frames between readings, and the rate they are frames of.
    pub hop: usize,
    pub rate: f64,
    /// The pitch at frame `k · hop`, hertz; 0 where it is unvoiced.
    pub hz: Vec<f32>,
    /// Whether the hop was loud enough to be heard at all.
    pub loud: Vec<bool>,
}

impl Contour {
    /// The pitch at `frame`, hertz, between the hops round it: `None`
    /// where either is unvoiced.
    #[must_use]
    pub fn hz_at(&self, frame: f64) -> Option<f64> {
        let at = (frame / self.hop as f64).max(0.0);
        let i = at.floor() as usize;
        let w = at - i as f64;
        let a = f64::from(*self.hz.get(i)?);
        let b = self.hz.get(i + 1).map_or(a, |&b| f64::from(b));
        match (a > 0.0, b > 0.0) {
            // Between them in log frequency, as pitch is heard.
            (true, true) => Some((a.ln() * (1.0 - w) + b.ln() * w).exp()),
            // At the edge of a voiced run, the nearer hop's.
            (true, false) if w < 0.5 => Some(a),
            (false, true) if w >= 0.5 => Some(b),
            _ => None,
        }
    }
}

/// The voice low-passed at the full rate, and its decimation.
struct Signal {
    full: Vec<f32>,
    coarse: Vec<f32>,
    decimate: usize,
    rate: f64,
}

fn signal(mono: &[f32], sample_rate: f64) -> Signal {
    let (rate, decimate, _) = Front::rates(sample_rate, TRACK_COARSE_HZ);
    // The live front, as a filter: rings of one sample hold the newest.
    let mut front = Front::new(rate, decimate, 1, 1);
    let full: Vec<f32> = mono
        .iter()
        .map(|&x| {
            front.push(f64::from(x));
            front.full_at(0) as f32
        })
        .collect();
    let coarse = full.iter().step_by(decimate).copied().collect();
    Signal { full, coarse, decimate, rate }
}

/// `x[i]`, or silence off either end.
fn at(x: &[f32], i: isize) -> f64 {
    usize::try_from(i).ok().and_then(|i| x.get(i)).map_or(0.0, |&v| f64::from(v))
}

/// `Σ (xⱼ − xⱼ₊τ)²` over `window` samples centred, with the lag, on `c`.
fn difference(x: &[f32], c: isize, window: usize, tau: usize) -> f64 {
    let a = c - ((window + tau) / 2) as isize;
    let mut sum = 0.0;
    for j in 0..window as isize {
        let e = at(x, a + j) - at(x, a + j + tau as isize);
        sum += e * e;
    }
    sum
}

/// The sizes every hop shares, in coarse samples.
struct Sizes {
    window: usize,
    shortest: usize,
    longest: usize,
    hop: usize,
}

fn sizes(s: &Signal) -> Sizes {
    let coarse_rate = s.rate / s.decimate as f64;
    let window = (coarse_rate / LOWEST_HZ).ceil() as usize;
    Sizes {
        window,
        shortest: ((coarse_rate / HIGHEST_HZ).floor() as usize).max(2),
        longest: window + 1,
        hop: ((TRACK_HOP_S * s.rate).round() as usize).max(1),
    }
}

/// One hop's candidates, into `diff` as scratch: every dip of `d′` in
/// range under [`CANDIDATE`], deepest first.
fn candidates(s: &Signal, z: &Sizes, centre: usize, diff: &mut [f64]) -> (bool, Vec<Candidate>) {
    let c = (centre / s.decimate) as isize;
    let span = (z.window + z.longest) as isize;
    let energy: f64 = (c - span / 2..c + span / 2).map(|i| at(&s.coarse, i).powi(2)).sum::<f64>() / span as f64;
    if energy <= GATE {
        return (false, Vec::new());
    }
    diff[0] = 1.0;
    let mut running = 0.0;
    for (tau, slot) in diff.iter_mut().enumerate().skip(1) {
        let d = difference(&s.coarse, c, z.window, tau);
        running += d;
        *slot = if running > 0.0 { d * tau as f64 / running } else { 1.0 };
    }
    let dips = (z.shortest..=z.longest).filter(|&t| diff[t] < diff[t - 1] && diff[t] <= diff[t + 1] && diff[t] < CANDIDATE).map(|t| {
        Candidate { period: t as f64 + vertex(diff[t - 1], diff[t], diff[t + 1]), dip: floor_of(diff[t - 1], diff[t], diff[t + 1]) }
    });
    // A period matches at every multiple of itself: two, three, four
    // periods of a high voice are dips nearly as deep as one, and the
    // deepest few would be the voice's multiples and never the voice. So a
    // multiple of a dip that matches about as well is let go. One that
    // matches clearly better is kept: it may be the voice, under a shorter
    // dip rung by a formant near twice its pitch.
    let mut found: Vec<Candidate> = Vec::new();
    for dip in dips {
        let multiple = found.iter().any(|shorter| {
            let n = (dip.period / shorter.period).round();
            n >= 2.0 && (dip.period / shorter.period - n).abs() < 0.03 * n && shorter.dip <= dip.dip + AS_WELL
        });
        if !multiple {
            found.push(dip);
        }
    }
    found.sort_by(|a, b| a.dip.total_cmp(&b.dip));
    found.truncate(KEPT);
    (true, found)
}

/// Every hop's candidates over the recording. `keep_going` hears the
/// fraction done and answers `false` to stop.
fn hear(s: &Signal, z: &Sizes, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<Heard> {
    let count = s.full.len().div_ceil(z.hop);
    let mut diff = vec![0.0; z.longest + 2];
    let (mut hops, mut loud) = (Vec::with_capacity(count), Vec::with_capacity(count));
    for k in 0..count {
        // Every few hundred hops: how far, and whether to go on.
        if k % 256 == 0 && !keep_going(k as f32 / count as f32) {
            return None;
        }
        let (heard, found) = candidates(s, z, k * z.hop, &mut diff);
        hops.push(found);
        loud.push(heard);
    }
    Some(Heard { hops, loud })
}

/// The period of `candidate` at hop `k`, refined at the full rate.
fn refined(s: &Signal, z: &Sizes, k: usize, candidate: Candidate) -> f64 {
    let centre = (candidate.period * s.decimate as f64).round() as usize;
    let reach = s.decimate + 2;
    let lags = (centre.saturating_sub(reach).max(2), centre + reach);
    let window = (z.window * s.decimate).min(MOST_REFINE);
    let c = (k * z.hop) as isize;
    floor_between(lags, |tau| difference(&s.full, c, window, tau))
}

/// The pitch of `mono`, a recording at `sample_rate`, hop by hop. `None`
/// when `keep_going` said stop. Offline: allocates, and takes about 20 ms a
/// second of audio on an M1 (measured on the synthetic takes).
pub(crate) fn contour(mono: &[f32], sample_rate: f64, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<Contour> {
    let s = signal(mono, sample_rate);
    let z = sizes(&s);
    let heard = hear(&s, &z, &mut |f| keep_going(f * 0.9))?;
    let hz = super::path::choose(&heard)
        .iter()
        .enumerate()
        .map(|(k, pick)| pick.map_or(0.0, |i| (s.rate / refined(&s, &z, k, heard.hops[k][i])) as f32))
        .collect();
    keep_going(1.0).then_some(Contour { hop: z.hop, rate: s.rate, hz, loud: heard.loud })
}
