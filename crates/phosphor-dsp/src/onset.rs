//! Where a recording changes what it is playing: its spectral flux.
//!
//! A level detector hears a hit as a jump in loudness, and a chord played
//! legato into the next has none — the new chord is as loud as the old.
//! What does change is *which* frequencies sound. So the recording is read
//! a hop at a time through a window, its spectrum gathered into bands a
//! quarter tone wide, each band's level compressed by a logarithm (a quiet
//! note arriving counts as much as a loud one), and the novelty of a hop is
//! how far every band rose above anything it held in the recent past,
//! summed. A chord change is a burst of it; a held chord is next to none.
//!
//! The reference is the most each band held over the last [`MEMORY`] hops
//! (leaving out the hop just before, whose window already overlaps the
//! change), spread to its neighbouring bands. Spread in frequency, after
//! Böck and Widmer's *SuperFlux* (DAFx 2013): vibrato — a note wandering a
//! quarter tone — is not a new note, while a semitone step is two bands and
//! still counts. Held in time: a sustained chord's partials beat against
//! each other — a tempered third's do, ten times a second — and each swell
//! of a beat only climbs back to where the last one was, so it is not news;
//! a new note climbs past everything before it.
//!
//! Screen work, never the audio thread's: one plan and one set of buffers
//! for the whole recording, made here.

use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Samples in a window: 43 ms at 48 kHz, fine enough from middle C up to
/// part a note from its neighbour a semitone away.
pub const WINDOW: usize = 2048;

/// The lowest band's edge, in hertz — under the lowest note a bass plays.
const LOW_HZ: f32 = 40.0;

/// The highest band's edge: past it is the hiss and air no note is in.
const HIGH_HZ: f32 = 16_000.0;

/// How many hops back a band's past is remembered: long enough to hold a
/// whole beat of two partials ten hertz apart.
pub const MEMORY: usize = 20;

/// Bands to an octave.
const PER_OCTAVE: f32 = 24.0;

/// How hard each band's level is compressed: `ln(1 + COMPRESSION × level)`.
const COMPRESSION: f32 = 20.0;

/// The novelty of `start..end` of `data` — `channels` interleaved, at
/// `rate` — one value a `hop` frames, each read through a window centred
/// on its hop. Region frames outside the data read as silence.
///
/// `keep_going` is told how many hops are done every so often and stops
/// the reading when it answers false; the answer is then `None`.
pub fn spectral_flux(
    data: &[f32],
    channels: usize,
    (start, end): (usize, usize),
    rate: f32,
    hop: usize,
    keep_going: &mut dyn FnMut(usize) -> bool,
) -> Option<Vec<f32>> {
    let channels = channels.max(1);
    let hop = hop.max(1);
    let frames = data.len() / channels;
    let hops = end.saturating_sub(start).div_ceil(hop);
    let fft: Arc<dyn Fft<f32>> = FftPlanner::new().plan_fft_forward(WINDOW);
    let mut scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
    let mut buf = vec![Complex::default(); WINDOW];
    let window: Vec<f32> =
        (0..WINDOW).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos()).collect();
    let bands = Bands::new(rate);
    // The last MEMORY frames' bands, a ring; before the region is silence.
    let mut history = vec![vec![0.0f32; bands.count]; MEMORY];
    let mut past = vec![0.0f32; bands.count];
    let mut now = vec![0.0f32; bands.count];
    let mut flux = Vec::with_capacity(hops);
    let scale = 4.0 / WINDOW as f32;
    for k in 0..hops {
        if k % 64 == 0 && !keep_going(k) {
            return None;
        }
        let centre = start + k * hop;
        let first = centre as isize - (WINDOW / 2) as isize;
        for (i, (slot, w)) in buf.iter_mut().zip(&window).enumerate() {
            let frame = first + i as isize;
            let inside = frame >= start as isize && (frame as usize) < end.min(frames);
            let mono = if inside {
                let at = frame as usize * channels;
                data[at..at + channels].iter().sum::<f32>() / channels as f32
            } else {
                0.0
            };
            *slot = Complex { re: mono * w, im: 0.0 };
        }
        fft.process_with_scratch(&mut buf, &mut scratch);
        now.fill(0.0);
        for (bin, &band) in bands.of_bin.iter().enumerate() {
            if let Some(band) = band {
                now[band] += buf[bin].norm() * scale;
            }
        }
        for level in &mut now {
            *level = (1.0 + COMPRESSION * *level).ln();
        }
        // Each band's past: the most it held from two hops back to MEMORY
        // hops back — the slot about to be written is the oldest, and the
        // hop just before is left out. MEMORY × bands a hop, a few
        // thousand sums: off the audio thread, once a recording.
        past.fill(0.0);
        let newest = (k + MEMORY - 1) % MEMORY;
        for (slot, frame) in history.iter().enumerate() {
            if slot != newest {
                for (p, &v) in past.iter_mut().zip(frame) {
                    *p = p.max(v);
                }
            }
        }
        // Spread over its neighbours: the most of the band and the two
        // beside it.
        let rise: f32 = (0..bands.count)
            .map(|b| {
                let lo = b.saturating_sub(1);
                let hi = (b + 1).min(bands.count - 1);
                let before = past[lo..=hi].iter().copied().fold(0.0f32, f32::max);
                (now[b] - before).max(0.0)
            })
            .sum();
        flux.push(rise);
        history[k % MEMORY].copy_from_slice(&now);
    }
    keep_going(hops).then_some(flux)
}

/// Which quarter-tone band each bin of the window falls in. Low down a bin
/// is wider than a band, and the bands between bins stay empty — the
/// partials above a low note carry its moves.
struct Bands {
    of_bin: Vec<Option<usize>>,
    count: usize,
}

impl Bands {
    fn new(rate: f32) -> Self {
        let bin_hz = rate.max(1.0) / WINDOW as f32;
        let top = HIGH_HZ.min(rate * 0.45);
        let count = (PER_OCTAVE * (top / LOW_HZ).log2()).floor().max(1.0) as usize;
        let of_bin = (0..=WINDOW / 2)
            .map(|bin| {
                let hz = bin as f32 * bin_hz;
                (hz >= LOW_HZ && hz < top).then(|| ((PER_OCTAVE * (hz / LOW_HZ).log2()) as usize).min(count - 1))
            })
            .collect();
        Self { of_bin, count }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;
    const HOP: usize = 240;

    fn tone(out: &mut [f32], from: usize, to: usize, hz: &[f32]) {
        for (i, s) in out[from..to].iter_mut().enumerate() {
            let t = i as f32 / RATE;
            *s += hz.iter().map(|h| 0.2 * (std::f32::consts::TAU * h * t).sin()).sum::<f32>();
        }
    }

    fn flux(data: &[f32]) -> Vec<f32> {
        spectral_flux(data, 1, (0, data.len()), RATE, HOP, &mut |_| true).unwrap()
    }

    /// A chord held into another just as loud: the flux peaks at the
    /// change, and a held chord reads next to nothing.
    #[test]
    fn a_legato_chord_change_is_a_burst_and_a_held_chord_is_quiet() {
        let mut data = vec![0.0f32; RATE as usize * 2];
        let change = RATE as usize;
        tone(&mut data, 0, change, &[261.6, 329.6, 392.0]);
        tone(&mut data, change, RATE as usize * 2, &[293.7, 349.2, 440.0]);
        let f = flux(&data);
        let peak = (20..f.len()).max_by(|&a, &b| f[a].total_cmp(&f[b])).unwrap();
        let at = peak * HOP;
        assert!(at.abs_diff(change) < 2_400, "the peak is {} ms from the change", at.abs_diff(change) as f32 / 48.0);
        let held = f[100..150].iter().copied().fold(0.0f32, f32::max);
        assert!(held < f[peak] * 0.05, "a held chord reads {held} against {}", f[peak]);
    }

    /// Vibrato — a note wobbling a quarter tone — is not a run of new notes.
    #[test]
    fn vibrato_is_not_a_new_note() {
        let n = RATE as usize;
        let mut phase = 0.0f32;
        let data: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / RATE;
                let hz = 440.0 * (1.0 + 0.015 * (std::f32::consts::TAU * 5.5 * t).sin());
                phase += std::f32::consts::TAU * hz / RATE;
                0.3 * phase.sin()
            })
            .collect();
        let mut change = data.clone();
        let mut other = vec![0.0f32; n];
        tone(&mut other, n / 2, n, &[659.3]);
        for (c, o) in change.iter_mut().zip(other) {
            *c += o;
        }
        let wobble = flux(&data)[30..170].iter().copied().fold(0.0f32, f32::max);
        let new_note = flux(&change).iter().copied().fold(0.0f32, f32::max);
        assert!(wobble < new_note * 0.2, "vibrato {wobble} against a new note {new_note}");
    }

    #[test]
    fn it_stops_when_told_and_silence_reads_nothing() {
        let data = vec![0.0f32; 48_000];
        assert!(flux(&data).iter().all(|&v| v == 0.0));
        assert!(spectral_flux(&data, 1, (0, data.len()), RATE, HOP, &mut |_| false).is_none());
        assert!(flux(&[]).is_empty());
    }
}
