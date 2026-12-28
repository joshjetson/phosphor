//! Honest about time: the delay it declares is the delay it has.

use super::*;

/// **The declared delay is the measured one**, to the sample, at 44.1, 48
/// and 96 kHz, in every style, for a click under the line and one far over
/// it — and it is about 6 ms everywhere.
#[test]
fn the_declared_delay_is_the_measured_one() {
    for (fs, expected) in [(44_100.0, 287), (48_000.0, 303), (96_000.0, 495)] {
        for (style, named) in STYLES.iter().enumerate() {
            for amp in [0.1f32, 8.0] {
                let mut lim = limiter(fs, style, -1.0);
                assert_eq!(lim.latency(), expected, "{fs} Hz");
                assert_eq!(latency(fs), expected);
                let mut x = vec![0.0f32; 4_000];
                x[1_000] = amp;
                let (mut l, mut r) = (x.clone(), x.clone());
                lim.process(&mut l, &mut r);
                let at = l.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).map(|(i, _)| i).unwrap_or(0);
                assert_eq!(at, 1_000 + expected, "{} at {fs} Hz, amplitude {amp}", named.name);
                let ms = expected as f64 * 1000.0 / fs;
                assert!((5.0..7.0).contains(&ms), "{ms} ms");
            }
        }
    }
}

/// No control moves the delay: it is worked out from the rate alone.
#[test]
fn no_control_moves_the_delay() {
    let mut lim = Limiter::new(48_000.0);
    let base = lim.latency();
    for index in 0..PARAM_COUNT {
        let info = natural_param(index).expect("a control");
        for v in [info.min, info.max] {
            lim.set_param_natural(index, v);
            assert_eq!(lim.latency(), base, "control {index} at {v}");
        }
    }
}
