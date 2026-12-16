//! A section jump through the mixer: the downbeat it lands on sounds, and
//! the bar line it leaves from does not play the music after it.

use super::tests::{add_armed_synth, setup_mixer};
use super::*;
use crate::clip::ClipEvent;

const BAR: i64 = Transport::PPQ * 4;

/// Play from just before bar 2 with a jump to bar 9 queued on bar 2's
/// line, a clip striking at `strike`: the loudest moment of the first
/// half second.
fn peak_after_jump(strike: i64) -> f32 {
    let (mut mixer, tx, _clip_rx, transport) = setup_mixer();
    let _handle = add_armed_synth(&tx, 0);
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: 10 * BAR }).unwrap();
    tx.send(MixerCommand::UpdateClip {
        track_id: 0,
        clip_index: 0,
        events: vec![
            ClipEvent { tick: strike, status: 0x90, data1: 60, data2: 110 },
            ClipEvent { tick: strike + Transport::PPQ, status: 0x80, data1: 60, data2: 0 },
        ],
    })
    .unwrap();
    // Off the block grid, so the jump falls inside a block.
    transport.set_position(BAR - 37);
    transport.queue_jump(BAR, 8 * BAR);
    transport.play();
    let mut output = vec![0.0f32; 512];
    let mut peak = 0.0f32;
    for _ in 0..86 {
        output.fill(0.0);
        mixer.process(&mut output, &[], &transport);
        transport.advance(256, 44_100);
        peak = peak.max(output.iter().fold(0.0, |a, &s| a.max(s.abs())));
    }
    assert!(transport.position_ticks() > 8 * BAR, "the playhead did not jump");
    peak
}

#[test]
fn the_downbeat_a_jump_lands_on_sounds() {
    assert!(peak_after_jump(8 * BAR) > 0.02, "the note on the landing downbeat did not play");
}

#[test]
fn the_bar_a_jump_leaves_does_not_sound() {
    assert!(peak_after_jump(BAR) < 1.0e-4, "the note after the jump's bar line played");
}
