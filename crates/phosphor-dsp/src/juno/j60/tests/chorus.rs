//! The chorus at the 60's measured rates.

use super::*;

#[test]
fn the_chorus_runs_at_the_measured_rates() {
    // 0.513 Hz, 0.863 Hz, and 9.75 Hz with both switches down, measured on
    // a Juno-60. The third mode's sweep used to be scaled to 8% of its
    // range, which left it 12 dB shallower than the instrument.
    let sr = 44100.0;
    for (mode, want_rate, want_sweep_ms) in [(1u8, 0.513, 3.69), (2, 0.863, 3.69), (3, 9.75, 0.4)] {
        let mut c = BbdChorus::new(sr);
        let mut wraps = Vec::new();
        let mut previous = c.lfo_phase;
        for i in 0..(sr as usize * 4) {
            c.play(0.0, usize::from(mode), &CHORUS, sr);
            if c.lfo_phase < previous { wraps.push(i); }
            previous = c.lfo_phase;
        }
        let period = (wraps[wraps.len() - 1] - wraps[0]) as f64 / (wraps.len() - 1) as f64;
        let measured = sr / period;
        assert!((measured - want_rate).abs() < 0.01, "mode {mode}: {measured:.3} Hz");
        let (_, min_d, max_d, _) = chorus_mode(mode);
        let sweep = (max_d - min_d) * 1000.0;
        assert!((sweep - want_sweep_ms).abs() < 0.01, "mode {mode}: {sweep:.2} ms sweep");
    }
}
