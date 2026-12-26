//! The LFO's delay.

use super::*;

#[test]
fn the_lfo_delay_holds_then_fades() {
    // Measured on the instrument as two stages, not one: silence, then a
    // fade. At the top of the slider that is 2.79 s before anything is
    // audible and another second to full depth.
    let (hold, fade) = lfo_delay_times(1.0);
    assert!((hold - 2.786).abs() < 1e-6 && (fade - 1.0).abs() < 1e-6);
    let (hold, fade) = lfo_delay_times(0.0);
    assert_eq!((hold, fade), (0.0, 0.0));

    let mut lfo = JunoLfo::new();
    lfo.rate = 5.0;
    lfo.hold = 0.5;
    lfo.fade = 0.5;
    lfo.trigger_delay();
    let mut silent = 0.0f64;
    for _ in 0..22050 { silent = silent.max(lfo.tick(44100.0).abs()); }
    assert!(silent < 1e-9, "the LFO was audible during the hold: {silent}");
    let mut faded = 0.0f64;
    for _ in 0..22050 { faded = faded.max(lfo.tick(44100.0).abs()); }
    assert!(faded > 0.9, "the LFO did not reach full depth: {faded}");
}

#[test]
fn the_lfo_delay_does_not_restart_mid_chord() {
    // The delay runs from the gate going high. A note added to a held
    // chord used to reset it, which restarted the vibrato under the notes
    // already sounding.
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    s.set_parameter(P_LFO_DELAY, 1.0);
    process_buffers(&mut s, &[note_on(60, 100, 0)], 200);
    let before = s.lfo.elapsed;
    process_buffers(&mut s, &[note_on(64, 100, 0)], 1);
    assert!(s.lfo.elapsed > before, "the second key restarted the delay");
    process_buffers(&mut s, &[note_off(60, 0), note_off(64, 1)], 400);
    process_buffers(&mut s, &[note_on(67, 100, 0)], 1);
    assert!(s.lfo.elapsed < before, "a fresh phrase did not restart the delay");
}
