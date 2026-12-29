//! What it costs, by hand: `cargo test -p phosphor-dsp --release --lib
//! vocoder_cost -- --ignored --nocapture`. Nanoseconds a frame at each band
//! count, and the idle path's.

use super::*;

#[test]
#[ignore = "a measurement, run by hand in release"]
fn vocoder_cost() {
    let frames = 480_000;
    let voice: Vec<f32> = {
        let mut noise = crate::noise::Noise::new(1);
        (0..frames).map(|_| (0.2 * noise.tick()) as f32).collect()
    };
    let carrier = saw_chord(&[48.0, 51.0, 55.0], 0.1, frames);
    let measure = |name: String, v: &mut Vocoder, voice: &[f32]| {
        let started = std::time::Instant::now();
        let out = run(v, voice, &carrier, 512);
        std::hint::black_box(&out);
        let seconds = started.elapsed().as_secs_f64();
        eprintln!(
            "{name}: {:.0} ns a frame, {:.2}% of a core at 48 kHz",
            seconds / frames as f64 * 1e9,
            seconds / (frames as f64 / FS) * 100.0
        );
    };
    for bands in [16.0f32, 20.0, 32.0, 40.0] {
        measure(format!("{bands} bands"), &mut vocoder(&[(PARAM_BANDS, bands)]), &voice);
    }
    measure("idle".to_string(), &mut vocoder(&[]), &vec![0.0f32; frames]);
}
