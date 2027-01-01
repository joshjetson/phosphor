//! Following a MIDI clock in a song: the player sitting out and coming
//! back in, and a recording played straight through the tempo changes
//! that keep the song in step. The made-up master and the blocks at a
//! made-up pace are [`super::tests_clock_follow`]'s.

use super::tests_clock_follow::{Master, Sim};
use super::*;

/// The player stops the song while the master runs on; play brings it
/// back in on the next bar line, on the master's beat, where it would have
/// been.
#[test]
fn the_player_sits_out_and_comes_back_in_on_a_bar_line() {
    let mut sim = Sim::new(Master::new(120.0, 1_000.0));
    sim.run(1.0, |_, _, _| {});
    sim.master.start();
    sim.run(3.3, |_, _, _| {});
    sim.transport.pause();
    sim.run(2.0, |_, _, _| {});
    assert!(!sim.transport.is_playing(), "the song came back on its own");
    assert_eq!(sim.status.state(), FollowState::Running, "the master stopped with the song");
    sim.transport.play();
    let mut first = None;
    let mut worst = 0.0f64;
    sim.run(3.0, |s, song, truth| {
        if !s.transport.is_playing() {
            return;
        }
        let truth = truth.unwrap();
        first.get_or_insert((song, truth));
        worst = worst.max(s.ms(song, truth).abs());
    });
    let (song, truth) = first.expect("never came back in");
    // In the block the bar line falls in: a block at 120 BPM and 44.1 kHz
    // is a little over eleven ticks.
    let bar = (song / 3840.0).ceil() * 3840.0;
    assert!(bar - song < 256.0 * 2.0 * 960.0 / 44_100.0 + 1.0, "came in at {song}, not just before a bar line");
    assert!((song - truth).abs() < 4.0, "came in at {song}, the master at {truth}");
    assert!(worst < 1.5, "worst {worst:.3} ms after coming back");
}

/// A long recording sounding while the master's tempo moves and the song
/// is pulled back into step, tempo change after tempo change: it plays on
/// sample after sample, never a seam — as a clip through the song's own
/// tempo map does.
#[test]
fn an_audio_clip_plays_on_without_a_seam_through_the_tempo_changes() {
    use super::tests_audio::{mono, Rig, RATE as AUDIO_RATE};
    const BLOCK: usize = 512;
    let mut rig = Rig::new();
    rig.mixer.set_follow_status(Arc::new(FollowStatus::default()));
    rig.tx.send(MixerCommand::FollowClock(true)).unwrap();
    let step = 2.0 * std::f32::consts::PI * 220.0 / AUDIO_RATE as f32;
    let data: Vec<f32> = (0..AUDIO_RATE as usize * 30).map(|i| 0.3 * (i as f32 * step).sin()).collect();
    rig.clip(0, 0, Transport::PPQ * 64, &mono(data, AUDIO_RATE as f32), 0);
    let mut master = Master::new(120.0, 500.0);
    let block_us = BLOCK as f64 * 1e6 / f64::from(AUDIO_RATE);
    let (mut now, mut out, mut left, mut tempos) = (1_000_000.0, vec![0.0f32; BLOCK * 2], Vec::new(), Vec::new());
    let mut run = |master: &mut Master, seconds: f64, left: &mut Vec<f32>| {
        let end = now + seconds * 1e6;
        while now < end {
            master.tick_until(now + block_us);
            let messages = master.arrived(now);
            rig.mixer.process_at(&mut out, &messages, &rig.transport, now as u64);
            if rig.transport.is_playing() {
                left.extend(out.iter().step_by(2));
                tempos.push(rig.transport.tempo_centi());
            }
            rig.mixer.advance_transport(&rig.transport, BLOCK);
            now += block_us;
        }
    };
    run(&mut master, 1.0, &mut left);
    master.start();
    run(&mut master, 3.0, &mut left);
    master.bpm = 121.5;
    run(&mut master, 5.0, &mut left);
    tempos.dedup();
    assert!(tempos.len() > 4, "the tempo hardly moved: {tempos:?}");
    // A sine this slow moves at most this much from one sample to the next;
    // a seam of even a millisecond moves it many times that.
    let most = 0.3 * step * 1.05;
    let worst = left[AUDIO_RATE as usize / 5..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    eprintln!("through {} tempos, the clip's worst step {worst:.5} (a sine's own {most:.5})", tempos.len());
    assert!(worst <= most, "a seam in the recording: a step of {worst}");
}
