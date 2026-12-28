//! No clicks: the gain moves as a curve, whatever moves it.

use super::*;

/// The largest second difference in `x[range]`: how sharply the waveform
/// bends, which a click — a step in level or in slope — shows as a spike.
fn bend(x: &[f32], range: std::ops::Range<usize>) -> f64 {
    x[range].windows(3).map(|w| f64::from(w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f64::max)
}

/// **Letting go does not click.** A 200 ms burst of bass 12 dB over, then
/// a quiet 1 kHz tone 30 dB under the line: in every style, the tone as the
/// gain comes back bends no more sharply than 6 dB over the tone alone.
#[test]
fn letting_go_does_not_click() {
    for (style, named) in STYLES.iter().enumerate() {
        let mut x = sine(60.0, lin(11.0), 0.2, 0.0, FS);
        x.extend(sine(1_000.0, lin(-31.0), 1.5, 0.0, FS));
        let mut lim = limiter(FS, style, -1.0);
        let out = mono_run(&mut lim, &x);
        let burst_end = (0.2 * FS) as usize;
        let releasing = bend(&out, burst_end + 50..burst_end + (0.5 * FS) as usize);
        let steady = bend(&out, out.len() - (0.2 * FS) as usize..out.len());
        let ratio = db(releasing / steady);
        assert!(ratio <= 6.0, "{} clicked letting go: {ratio:+.2} dB over the steady tone", named.name);
    }
}

/// **A ceiling jump does not click.** On a tone held 6 dB over, the ceiling
/// thrown from −1 to −10 dB and back: the tone bends no more sharply than
/// 6 dB over its steady self — the line glides, and the gain follows it as
/// a curve.
#[test]
fn a_ceiling_jump_does_not_click() {
    let x = sine(1_000.0, lin(5.0), 2.0, 0.0, FS);
    let mut lim = limiter(FS, 0, -1.0);
    let late = lim.latency();
    let (mut l, mut r) = (x.clone(), x.clone());
    l.extend(std::iter::repeat_n(0.0, late));
    r.extend(std::iter::repeat_n(0.0, late));
    let block = 480;
    for (k, (a, b)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
        match k {
            100 => lim.set_param_natural(PARAM_CEILING, -10.0),
            150 => lim.set_param_natural(PARAM_CEILING, -1.0),
            _ => {}
        }
        lim.process(a, b);
    }
    let out = &l[late..];
    let steady = bend(out, 20_000..40_000);
    let moving = bend(out, 47_000..90_000);
    let ratio = db(moving / steady);
    assert!(ratio <= 6.0, "the ceiling jump clicked: {ratio:+.2} dB");
}

/// **Bypass never combs and never moves the track.** Under the line, the
/// limiter passes its input exactly, so throwing the bypass back and forth
/// leaves the input delayed by the latency, to the bit, through every fade.
/// Over the line, the switch is a level ramp, no sharper than the music.
#[test]
fn bypass_never_combs() {
    let quiet = sine(440.0, lin(-12.0), 1.0, 0.0, FS);
    let mut lim = limiter(FS, 0, -1.0);
    let late = lim.latency();
    let (mut l, mut r) = (quiet.clone(), quiet.clone());
    l.extend(std::iter::repeat_n(0.0, late));
    r.extend(std::iter::repeat_n(0.0, late));
    for (k, (a, b)) in l.chunks_mut(256).zip(r.chunks_mut(256)).enumerate() {
        lim.set_bypassed(k % 7 < 3);
        lim.process(a, b);
    }
    assert_eq!(&l[late..], &quiet[..], "a bypass under the line changed the sound");

    let loud = sine(1_000.0, lin(5.0), 1.0, 0.0, FS);
    let mut lim = limiter(FS, 0, -1.0);
    let (mut l, mut r) = (loud.clone(), loud.clone());
    for (k, (a, b)) in l.chunks_mut(4_800).zip(r.chunks_mut(4_800)).enumerate() {
        lim.set_bypassed(k % 2 == 1);
        lim.process(a, b);
    }
    let switching = bend(&l, 4_800..48_000);
    let steady = bend(&loud, 0..48_000);
    assert!(switching <= steady * 1.01, "the bypass fade bent the tone {:.2} dB more than the tone", db(switching / steady));
}

/// **A sound that starts at full level gets no click of the limiter's
/// own.** Silence, then a tone 12 dB over the line from its very first
/// sample (an unmute, a punch-in). The start is a step in the input
/// itself, which the limiter can only scale; what it must not do is make
/// it sharper than its gain does everywhere else — and having seen the
/// tone coming, it is already down when it arrives.
#[test]
fn a_sudden_start_does_not_click() {
    for (style, named) in STYLES.iter().enumerate() {
        let mut x = vec![0.0f32; (0.1 * FS) as usize];
        x.extend(sine(1_000.0, lin(11.0), 0.5, 0.5, FS));
        let mut lim = limiter(FS, style, -1.0);
        let out = mono_run(&mut lim, &x);
        let start = (0.1 * FS) as usize;
        let onset = bend(&out, start - 400..start + 400) / bend(&x, start - 400..start + 400);
        let steady = bend(&out, out.len() - 4_800..out.len()) / bend(&x, x.len() - 4_800..x.len());
        let ratio = db(onset / steady);
        assert!(ratio <= 6.0, "{} clicked at the start: {ratio:+.2} dB", named.name);
    }
}
