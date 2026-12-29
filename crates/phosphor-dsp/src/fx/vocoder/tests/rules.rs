//! The house's rules: the same render however it is cut, no allocation,
//! no clicks, no denormals, nothing stale, nothing unbounded.

use super::*;

/// Speech on a chord, long enough for every path to run.
fn material(frames: usize) -> (Vec<f32>, Vec<f32>) {
    let mut voice = super::speech::sentence();
    voice.resize(frames, 0.0);
    (voice, saw_chord(&[48.0, 51.0, 55.0, 58.0], 0.08, frames))
}

/// **The same render whatever the blocks.** Every sound, at blocks of 32,
/// 64, 512 and a sequence that varies, renders to the bit the same: the
/// control steps run on the effect's own count of samples.
#[test]
fn any_block_size_is_the_same_render() {
    let (voice, carrier) = material(60_000);
    for (index, sound) in SOUNDS.iter().enumerate() {
        let render = |blocks: &[usize]| {
            let mut v = vocoder(&[]);
            let mut params = default_natural_params();
            recall(index, &mut params);
            for (i, &value) in params.iter().enumerate() {
                v.set_param_natural(i, value);
            }
            v.snap();
            v.reset();
            let (mut l, mut r) = (carrier.clone(), carrier.clone());
            let (mut at, mut k) = (0, 0);
            while at < l.len() {
                let n = blocks[k % blocks.len()].min(l.len() - at);
                let key = &voice[at..at + n];
                v.process(&mut l[at..at + n], &mut r[at..at + n], Some((key, key)));
                at += n;
                k += 1;
            }
            (l, r)
        };
        let reference = render(&[512]);
        for blocks in [&[32usize][..], &[64], &[1, 7, 128, 33, 500, 2]] {
            let other = render(blocks);
            let same = reference.0.iter().zip(&other.0).chain(reference.1.iter().zip(&other.1)).all(|(a, b)| a.to_bits() == b.to_bits());
            assert!(same, "{} differs at blocks {blocks:?}", sound.name);
        }
    }
}

/// **Real-time safe**: running, switching every switch and turning every
/// knob reaches the allocator not once.
#[test]
fn it_never_allocates() {
    let (voice, carrier) = material(48_000);
    let mut v = vocoder(&[]);
    let _ = run(&mut v, &voice[..4_800], &carrier[..4_800], 256);
    let (mut l, mut r) = (carrier.clone(), carrier.clone());
    let allocations = crate::synth::tests::allocations_during(|| {
        for (block, chunk) in (0..48_000).step_by(256).enumerate() {
            let n = 256.min(48_000 - chunk);
            let index = block % PARAM_COUNT;
            let info = natural_param(index).unwrap();
            v.set_param_natural(index, if block % 2 == 0 { info.max } else { info.min });
            let key = &voice[chunk..chunk + n];
            v.process(&mut l[chunk..chunk + n], &mut r[chunk..chunk + n], Some((key, key)));
        }
    });
    assert_eq!(allocations, 0, "the vocoder reached the allocator");
}

/// The largest step from one sample to the next.
fn worst_step(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// **No clicks.** On a steady voice and carrier, every control jumped end
/// to end — the band count, the carrier, the role and the hold too —
/// steps the output by no more than the sound's own steady motion at
/// either end of the jump allows.
#[test]
fn no_control_clicks() {
    let frames = 48_000;
    let voice = sine(400.0, 0.2, frames);
    let carrier = saw_chord(&[48.0, 55.0], 0.1, frames);
    // How far the output moves from sample to sample, steady at `value`.
    let natural = |index: usize, value: f32| {
        let mut v = vocoder(&[(index, value)]);
        let steady = mono(run(&mut v, &voice[..24_000], &carrier[..24_000], 256));
        worst_step(&steady[12_000..])
    };
    for index in 1..PARAM_COUNT {
        let info = natural_param(index).unwrap();
        let ends = [info.max, info.min, info.default];
        let allowed = ends.iter().map(|&value| natural(index, value)).fold(0.0, f32::max);
        let mut v = vocoder(&[]);
        let _ = run(&mut v, &voice[..24_000], &carrier[..24_000], 256);
        let mut jumped = Vec::new();
        for (k, value) in ends.into_iter().enumerate() {
            v.set_param_natural(index, value);
            let at = 24_000 + 8_000 * k;
            jumped.extend(mono(run(&mut v, &voice[at..at + 8_000], &carrier[at..at + 8_000], 256)));
        }
        let step = worst_step(&jumped);
        assert!(step < allowed * 1.5 + 0.005, "{} jumped: a step of {step:.4} against {allowed:.4}", info.name);
    }
}

/// **No denormals, and silence is exact**: a minute of silence after a
/// loud passage leaves every memory of the synthesis at exactly zero.
#[test]
fn silence_after_sound_is_exact() {
    let (voice, carrier) = material(48_000);
    let mut v = vocoder(&[]);
    let _ = run(&mut v, &voice, &carrier, 256);
    let silence = vec![0.0f32; 48_000];
    for _ in 0..60 {
        let _ = run(&mut v, &silence, &silence, 512);
    }
    let out = mono(run(&mut v, &silence, &silence, 512));
    assert!(out.iter().all(|&x| x == 0.0), "silence after sound is not exactly silence");
    assert!(v.banks.synthesis_silent(), "the synthesis kept a memory");
}

/// **A broken sample resets**: a NaN in the voice silences the block and
/// leaves the vocoder working afterwards.
#[test]
fn a_nan_resets_and_recovers() {
    let (mut voice, carrier) = material(9_600);
    voice[100] = f32::NAN;
    let mut v = vocoder(&[]);
    let (l, _) = run(&mut v, &voice[..4_800], &carrier[..4_800], 4_800);
    assert!(l.iter().all(|x| x.is_finite()), "a NaN reached the output");
    let (l, _) = run(&mut v, &voice[4_800..], &carrier[4_800..], 256);
    assert!(l.iter().all(|x| x.is_finite()), "the NaN stayed in the vocoder");
}

/// The idle path is silence, exactly, and costs only the analysis.
#[test]
fn idle_is_exact_silence() {
    let carrier = saw_chord(&[48.0], 0.2, 48_000);
    let mut v = vocoder(&[(PARAM_SIBILANCE, 0.0)]);
    let out = mono(run(&mut v, &vec![0.0; 48_000], &carrier, 256));
    assert!(out[4_800..].iter().all(|&x| x == 0.0), "an idle vocoder is not silent");
    assert!(v.idle(), "a vocoder with no voice never idled");
}
