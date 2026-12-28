//! The styles sound different, and switching between them while playing
//! is safe.

use super::*;

/// The drum loop with its bass, driven so its peak is 10 dB over a −1 dB
/// ceiling: how loud each style leaves it, over its last six seconds.
fn loop_rms(style: usize) -> f64 {
    let drums = drum_loop(8.0, FS);
    let top = drums.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let x: Vec<f32> = drums.iter().map(|v| v / top * lin(9.0) as f32).collect();
    let mut lim = limiter(FS, style, -1.0);
    let out = mono_run(&mut lim, &x);
    let tail = &out[2 * FS as usize..];
    (tail.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / tail.len() as f64).sqrt()
}

/// **Four styles, four jobs.** On a drum loop pushed 10 dB into the
/// ceiling, each style leaves a different loudness, in the order their
/// names promise — clean and glue the gentlest, punch louder, loud the
/// loudest — and the default is the factory setting.
#[test]
fn the_styles_are_distinct_and_in_order() {
    let rms: Vec<f64> = (0..STYLES.len()).map(|s| db(loop_rms(s))).collect();
    let report: Vec<String> = STYLES.iter().zip(&rms).map(|(s, r)| format!("{} {r:+.2} dBFS", s.name)).collect();
    println!("{}", report.join(" · "));
    let [clean, punch, loud, glue] = [rms[0], rms[1], rms[2], rms[3]];
    assert!(punch > clean + 0.8 && loud > punch + 0.8, "{}", report.join(" · "));
    assert!((glue - clean).abs() < 1.5 && glue < punch, "{}", report.join(" · "));
    assert_eq!(default_natural_params()[PARAM_STYLE], 0.0);
    assert_eq!(STYLES[0].name, "clean");
}

/// A style is a macro: recalling one writes its release, and moving the
/// release off it is what the panel calls edited.
#[test]
fn a_style_writes_its_release_and_knows_when_it_was_moved() {
    let mut p = default_natural_params().to_vec();
    assert!(matches_style(&p));
    recall(2, &mut p);
    assert_eq!((p[PARAM_STYLE], p[PARAM_RELEASE]), (2.0, STYLES[2].release_ms));
    assert!(matches_style(&p));
    p[PARAM_RELEASE] = 60.0;
    assert!(!matches_style(&p));
    assert_eq!(style_of(&p).name, "loud", "the style keeps its look and hold");
    assert_eq!(label(PARAM_STYLE, 3.0), Some("glue"));
    assert_eq!(label(PARAM_GAIN, 3.0), None);
}

/// **Switching style while playing never lets a peak through and never
/// clicks.** Every ten milliseconds a new style, on loud noise: no sample
/// over the line, the house meter under it, and no step in the gain larger
/// than the styles make on the same noise left alone.
#[test]
fn switching_style_every_ten_ms_is_safe() {
    let x = noise((4.0 * FS) as usize, 4.0, 21);
    let block = (0.01 * FS) as usize;
    let run_with = |steady: Option<usize>| {
        let mut lim = limiter(FS, steady.unwrap_or(0), -1.0);
        let (mut l, mut r) = (x.clone(), x.clone());
        l.extend(std::iter::repeat_n(0.0, lim.latency()));
        r.extend(std::iter::repeat_n(0.0, lim.latency()));
        for (k, (a, b)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
            if steady.is_none() {
                lim.set_param_natural(PARAM_STYLE, (k % STYLES.len()) as f32);
                lim.set_param_natural(PARAM_RELEASE, STYLES[k % STYLES.len()].release_ms);
            }
            lim.process(a, b);
        }
        l.split_off(lim.latency())
    };
    let gain_steps = |out: &[f32]| {
        let gains: Vec<f64> = out.iter().zip(&x).filter(|(_, v)| v.abs() > 0.5).map(|(o, v)| f64::from(*o) / f64::from(*v)).collect();
        gains.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max)
    };
    let switched = run_with(None);
    let line = f64::from(line(-1.0));
    assert!(switched.iter().all(|v| f64::from(v.abs()) < line), "a sample over the line");
    assert!(db(house(&switched, &switched)) - db(line) <= 0.0, "the house meter read over");
    let with = gain_steps(&switched);
    let without = (0..STYLES.len()).map(|s| gain_steps(&run_with(Some(s)))).fold(0.0, f64::max);
    println!("largest gain step: switching {with:.5}, the styles left alone {without:.5}");
    assert!(with <= without * 1.25, "switching stepped the gain by {with:.5} (the styles alone {without:.5})");
}
