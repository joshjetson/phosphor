//! `repitch` as a render: the recording read faster or slower along a warp,
//! pitch moving with the speed — a turntable's pitch fader.
//!
//! A sampler pad never needs this: its voice already reads at a rate, so a
//! repitched pad is one more factor in that rate and no render at all. An
//! audio clip following a song whose tempo changes is read by the mixer at
//! its own speed, so for a clip the speed has to be baked in — and baked
//! along the warp it follows exactly, through the same cubic reader every
//! player of a buffer shares.

use phosphor_plugin::sample::SamplePcm;

use super::Warp;

/// Output frames between cancel checks.
const CHUNK: usize = 4_096;

/// `pcm` read along `warp`. `keep_going` hears the fraction done now and
/// then; answering `false` abandons the render and the answer is `None`.
#[must_use]
pub fn render(pcm: &SamplePcm, warp: &Warp, keep_going: &mut dyn FnMut(f32) -> bool) -> Option<SamplePcm> {
    let frames = pcm.frames();
    if warp.is_identity() || frames == 0 {
        return Some(pcm.clone());
    }
    let total = warp.output_frames();
    let stereo = pcm.channels >= 2;
    let mut data = Vec::with_capacity(total * usize::from(pcm.channels.max(1)));
    let end = frames as f64;
    for o in 0..total {
        let (l, r) = pcm.read_cubic(warp.source_at(o as f64), 0.0, end);
        data.push(l);
        if stereo {
            data.push(r);
        }
        if (o + 1) % CHUNK == 0 && !keep_going(o as f32 / total as f32) {
            return None;
        }
    }
    Some(SamplePcm { data, channels: pcm.channels, sample_rate: pcm.sample_rate })
}

#[cfg(test)]
mod tests {
    use super::super::testkit::*;
    use super::*;

    #[test]
    fn slower_is_longer_and_lower() {
        let pcm = mono(sine(440.0, 48_000));
        let out = render(&pcm, &Warp::constant(48_000, 1.25), &mut |_| true).unwrap();
        assert_eq!(out.frames(), 60_000);
        let f = dominant_hz(&out.data);
        assert!((f - 352.0).abs() < 1.0, "{f} Hz");
        assert_eq!(render(&pcm, &Warp::constant(48_000, 1.0), &mut |_| true).unwrap(), pcm);
    }
}
