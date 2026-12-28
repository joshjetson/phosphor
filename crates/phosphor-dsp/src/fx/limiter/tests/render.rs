//! Render equals playback, quiet is untouched, silence is silent, and the
//! two channels are one.

use super::*;

/// **Under the line it is a wire, a little late.** A mix 6 dB under the
/// ceiling comes out as itself delayed by the latency, to the bit — with
/// the idle gate working and with it held off.
#[test]
fn under_the_line_it_is_a_delayed_wire() {
    let drums = drum_loop(3.0, FS);
    let top = drums.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let x: Vec<f32> = drums.iter().map(|v| v / top * lin(-7.0) as f32).collect();
    let y: Vec<f32> = x.iter().rev().copied().collect();
    for gate in [true, false] {
        for (style, named) in STYLES.iter().enumerate() {
            let mut lim = limiter(FS, style, -1.0);
            if !gate {
                lim.hold_gate_off();
            }
            let (l, r) = run(&mut lim, &x, &y, 512);
            assert_eq!(l, x, "{} (gate {gate}) changed the left", named.name);
            assert_eq!(r, y, "{} (gate {gate}) changed the right", named.name);
        }
    }
}

/// **The idle gate changes nothing.** On a drum loop that crosses the line
/// and falls quiet again, the output is the same to the bit with the gate
/// and without it: the gate only skips work whose answer it has proved.
#[test]
fn the_gate_changes_nothing() {
    let drums = drum_loop(4.0, FS);
    let top = drums.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    // Loud for a second, quiet for one, loud again: the gate opens and
    // closes many times.
    let x: Vec<f32> = drums.iter().enumerate().map(|(i, v)| v / top * if (i / 48_000) % 2 == 0 { 3.0 } else { 0.2 }).collect();
    for (style, named) in STYLES.iter().enumerate() {
        let mut gated = limiter(FS, style, -1.0);
        let mut open = limiter(FS, style, -1.0);
        open.hold_gate_off();
        assert_eq!(mono_run(&mut gated, &x), mono_run(&mut open, &x), "{}", named.name);
    }
}

/// **A render is the playback, at any block size.** The same song through
/// blocks of 1, 37, 64, 128, 1024 and 4096 samples, with the gain, the
/// ceiling and the style moved at the same samples each time: the same
/// output to the bit.
#[test]
fn any_block_size_renders_the_same() {
    let drums = drum_loop(3.0, FS);
    let top = drums.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let x: Vec<f32> = drums.iter().map(|v| v / top * 2.0).collect();
    let render = |block: usize| {
        let mut lim = limiter(FS, 0, -1.0);
        let (mut l, mut r) = (x.clone(), x.clone());
        // A block that would run over a move is cut at it, as automation
        // lands on its own sample whatever the device's buffer.
        let moves = [(8_192, PARAM_GAIN, 6.0), (32_768, PARAM_CEILING, -3.0), (61_440, PARAM_STYLE, 2.0), (90_112, PARAM_GAIN, 2.0)];
        let mut at = 0;
        while at < l.len() {
            for &(when, index, value) in &moves {
                if when == at {
                    lim.set_param_natural(index, value);
                }
            }
            let next_move = moves.iter().map(|m| m.0).filter(|&w| w > at).min().unwrap_or(usize::MAX);
            let end = (at + block).min(l.len()).min(next_move);
            lim.process(&mut l[at..end], &mut r[at..end]);
            at = end;
        }
        l
    };
    let reference = render(4096);
    for block in [1, 37, 64, 128, 1024] {
        let got = render(block);
        let first = got.iter().zip(&reference).position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(first, None, "blocks of {block} differ from 4096 first at sample {first:?}");
    }
}

/// **Silence after sound is silence**, exactly zero, and a NaN or an
/// infinity in the input is silence too rather than a poisoned detector.
#[test]
fn silence_is_silent_and_nan_is_silence() {
    let mut x = noise((0.5 * FS) as usize, 4.0, 2);
    x.extend(std::iter::repeat_n(0.0, (30.0 * FS) as usize));
    let mut lim = limiter(FS, 0, -1.0);
    let out = mono_run(&mut lim, &x);
    assert!(out[(1.0 * FS) as usize..].iter().all(|&v| v == 0.0), "the tail is not exact silence");

    let mut lim = limiter(FS, 0, -1.0);
    let mut poisoned = sine(440.0, 3.0, 0.5, 0.0, FS);
    poisoned[1_000] = f32::NAN;
    poisoned[2_000] = f32::INFINITY;
    poisoned[3_000] = f32::NEG_INFINITY;
    let out = mono_run(&mut lim, &poisoned);
    assert!(out.iter().all(|v| v.is_finite() && v.abs() < 0.891), "a NaN got through or poisoned the gain");
    let tail = &out[out.len() - 4_800..];
    assert!(tail.iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.8, "the gain never recovered after the NaN");

    // A sample so big that the drive overflows it, through the clipper's
    // filters: still silence, never a NaN, in every listening mode.
    for monitor in [LISTEN_OFF, LISTEN_MATCHED | LISTEN_WATCHED, LISTEN_DELTA] {
        let mut lim = limiter(FS, 0, -1.0);
        lim.set_param_natural(PARAM_GAIN, GAIN_MAX_DB);
        lim.set_param_natural(PARAM_CLIP, 3.0);
        lim.snap();
        lim.set_monitor(monitor);
        let mut huge = sine(440.0, 0.5, 0.5, 0.0, FS);
        huge[1_000] = 3.0e37;
        huge[1_001] = -3.0e37;
        let out = mono_run(&mut lim, &huge);
        assert!(out.iter().all(|v| v.is_finite()), "monitor {monitor}: a NaN came out of an overflowing drive");
    }
}

/// **The two channels are one.** A left twice the right comes out twice
/// the right, exactly: one gain for both, so the image never moves. A mono
/// signal stays mono to the bit.
#[test]
fn the_channels_are_linked() {
    let right = noise((0.5 * FS) as usize, 2.0, 8);
    let left: Vec<f32> = right.iter().map(|v| v * 2.0).collect();
    let mut lim = limiter(FS, 1, -1.0);
    let (l, r) = run(&mut lim, &left, &right, 256);
    assert!(l.iter().zip(&r).all(|(a, b)| *a == 2.0 * *b), "the image moved");
    let mut lim = limiter(FS, 1, -1.0);
    let (l, r) = run(&mut lim, &right, &right, 256);
    assert_eq!(l, r);
}
