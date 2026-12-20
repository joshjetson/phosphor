//! The set through the whole mixer: a link rehearsed on the cue alone at
//! its real timing, a deck nudged, and the set recorded to the sample.

use super::super::*;
use super::tests::{audio, steady, Rig, BAR, BAR_FRAMES};
use super::*;

/// A rehearsal is heard on the cue alone: the loop it leaves whole for its
/// lead, the two crossed by the decks' law over the mix, the one it goes
/// into after, then nothing — and never a sample on the main.
#[test]
fn a_rehearsal_is_on_the_cue_alone_at_its_timing() {
    let mut rig = Rig::new(120.0);
    let (from, into) = (steady(BAR_FRAMES * 4, 0.5), steady(BAR_FRAMES * 4, 0.25));
    rig.send(PlaygroundCommand::Rehearse {
        from: audio(1, &from, BAR * 4),
        into: audio(2, &into, BAR * 4),
        lead_ticks: BAR,
        point_ticks: 2 * BAR,
        mix_ticks: BAR,
        tail_ticks: BAR,
    });
    rig.run(BAR_FRAMES * 4, 512);
    assert!(rig.main.iter().all(|&s| s == 0.0), "a rehearsal reached the main");
    let at = |bars: f64| rig.cue[(bars * BAR_FRAMES as f64) as usize];
    assert!((at(0.5) - 0.5).abs() < 1e-3, "the lead: {}", at(0.5));
    let middle = 0.5 * deck_a_gain(0.5) + 0.25 * deck_b_gain(0.5);
    assert!((at(1.5) - middle).abs() < 1e-2, "the middle of the mix: {} for {middle}", at(1.5));
    assert!((at(2.5) - 0.25).abs() < 1e-3, "after the mix: {}", at(2.5));
    assert!(at(3.5).abs() < 1e-6, "the rehearsal did not end: {}", at(3.5));
    // The loop it goes into starts at its own beginning, on the point.
    assert!(rig.cue[BAR_FRAMES - 1] > 0.49, "the next came in before its point");
}

/// A nudge moves where a deck reads, by as much as it says, and only it.
#[test]
fn a_nudge_pushes_a_deck_ahead() {
    let mut rig = Rig::new(120.0);
    let frames = BAR_FRAMES;
    let ramp = Arc::new(SamplePcm {
        data: (0..frames).map(|i| i as f32 / frames as f32).collect(),
        channels: 1,
        sample_rate: super::tests::RATE as f32,
    });
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(1, &ramp, BAR) });
    rig.run(BAR_FRAMES / 4, 256);
    rig.send(PlaygroundCommand::Nudge { player: PlayerId::A, ticks: BAR as f64 / 8.0 });
    rig.run(BAR_FRAMES / 4, 256);
    // Half a bar in, plus the eighth of a bar it was pushed.
    let last = *rig.main.last().unwrap();
    assert!((last - 0.625).abs() < 2e-3, "the deck reads {last}");
}

/// A set recorded is every frame the device was given, from the start to
/// the stop, and nothing else.
#[test]
fn a_recorded_set_is_what_was_heard() {
    let mut rig = Rig::new(120.0);
    let (tap, mut reader, _keep) = crate::record_tap::record_tap(super::tests::RATE);
    rig.tx.send(MixerCommand::SetSetTap(tap)).unwrap();
    let loop_ = steady(BAR_FRAMES, 0.3);
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(1, &loop_, BAR) });
    rig.run(4_000, 500);
    rig.tx.send(MixerCommand::RecordSet(true)).unwrap();
    rig.run(10_000, 512);
    rig.tx.send(MixerCommand::RecordSet(false)).unwrap();
    rig.run(3_000, 512);
    assert!(matches!(reader.pop_mark(), Some(crate::record_tap::TakeMark::Start { frame: 0, .. })));
    let mut got = vec![0.0f32; 20_000 * 2];
    let n = reader.read(&mut got);
    assert_eq!(n, 10_000, "the set held other than the frames heard while recording");
    let heard = &rig.main[4_000..14_000];
    assert!(got[..n * 2].iter().step_by(2).zip(heard).all(|(a, b)| a == b), "the set is not what was heard");
    assert_eq!(reader.pop_mark(), Some(crate::record_tap::TakeMark::Stop { frame: 10_000 }));
}

/// Frames a tick at 120 bpm and 48 kHz.
const FRAMES_PER_TICK: usize = 25;

/// A chain's next, placed by the loop it follows, comes in on that loop's
/// transition tick to the frame — whatever the launch quantum, counted
/// from the loop's true start however many times round a one-beat loop
/// has gone — and the mix placed with it runs from there.
#[test]
fn a_placed_launch_lands_on_its_tick_to_the_frame() {
    for quantum in [Quantum::Bar, Quantum::FourBars] {
        let mut rig = Rig::new(120.0);
        rig.send(PlaygroundCommand::Quantum(quantum));
        let (a, b) = (steady(BAR_FRAMES, 0.5), steady(BAR_FRAMES * 4, 0.25));
        let beat = Transport::PPQ;
        rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(1, &a, beat) });
        rig.run(1_000, 333);
        rig.send(PlaygroundCommand::Cue { player: PlayerId::B, on: true });
        // Seven times round the one-beat loop, then in.
        let point = 7 * beat;
        rig.send(PlaygroundCommand::LaunchAt {
            player: PlayerId::B,
            source: audio(2, &b, BAR * 4),
            after: PlayerId::A,
            ticks_into: point,
            mix: Some((1.0, BAR)),
            placement: 1,
        });
        rig.run(BAR_FRAMES * 3, 1024);
        let landed = rig.cue.iter().position(|&s| (s - 0.25).abs() < 1e-6 || s > 0.5 + 1e-4);
        assert_eq!(landed, Some(point as usize * FRAMES_PER_TICK), "at {quantum:?}");
        // The mix ran from there: half way, the equal-power middle.
        let at = point as usize * FRAMES_PER_TICK + BAR_FRAMES / 2;
        let middle = 0.5 * deck_a_gain(0.5) + 0.25 * deck_b_gain(0.5);
        assert!((rig.main[at] - middle).abs() < 2e-2, "the middle of the mix is {} for {middle}", rig.main[at]);
        // And over: only B, A let go.
        let after = point as usize * FRAMES_PER_TICK + BAR_FRAMES + 4_096;
        assert!((rig.main[after] - 0.25).abs() < 1e-4, "after the mix: {}", rig.main[after]);
    }
}

/// A placed launch that lands late — its moment gone by while the deck was
/// busy — begins its mix where it lands, never part done: the crossfader
/// does not jump.
#[test]
fn a_late_landing_mixes_from_where_it_lands() {
    let mut rig = Rig::new(120.0);
    let (a, b) = (steady(BAR_FRAMES * 4, 0.5), steady(BAR_FRAMES * 4, 0.25));
    rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(1, &a, BAR * 4) });
    rig.run(BAR_FRAMES * 2, 512);
    // Its moment, a bar in, is a bar gone.
    rig.send(PlaygroundCommand::LaunchAt {
        player: PlayerId::B,
        source: audio(2, &b, BAR * 4),
        after: PlayerId::A,
        ticks_into: BAR,
        mix: Some((1.0, BAR)),
        placement: 1,
    });
    rig.run(BAR_FRAMES * 2, 512);
    let landed = BAR_FRAMES * 2;
    let start = 0.5 * deck_a_gain(0.0) + 0.25 * deck_b_gain(0.0);
    assert!((rig.main[landed + 64] - start).abs() < 1e-2, "the fader jumped: {} for {start}", rig.main[landed + 64]);
    let middle = 0.5 * deck_a_gain(0.5) + 0.25 * deck_b_gain(0.5);
    let half = landed + BAR_FRAMES / 2;
    assert!((rig.main[half] - middle).abs() < 2e-2, "half way: {} for {middle}", rig.main[half]);
    assert!((rig.main[landed + BAR_FRAMES + 4_096] - 0.25).abs() < 1e-4, "after the mix");
}

/// An edit sent on its way as the next begins — placed again, then taken
/// back, by a screen that has not yet seen it land — is dropped: the room
/// hears exactly what it would have with no edit at all.
#[test]
fn an_edit_crossing_the_moment_leaves_the_next_alone() {
    let (a, b) = (steady(BAR_FRAMES * 4, 0.5), steady(BAR_FRAMES * 4, 0.25));
    let place = |ticks_into: i64| PlaygroundCommand::LaunchAt {
        player: PlayerId::B,
        source: audio(2, &b, BAR * 4),
        after: PlayerId::A,
        ticks_into,
        mix: Some((1.0, BAR)),
        placement: 7,
    };
    let mut rigs = [Rig::new(120.0), Rig::new(120.0)];
    for rig in &mut rigs {
        rig.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(1, &a, BAR * 4) });
        rig.send(place(BAR));
        // Up to the block B begins in, and that block.
        rig.run(BAR_FRAMES + 500, 500);
    }
    assert_eq!(rigs[1].mixer.playground_meter().landed(PlayerId::B), 7);
    rigs[1].send(place(2 * BAR));
    rigs[1].send(PlaygroundCommand::Unplace { player: PlayerId::B, placement: 7 });
    for rig in &mut rigs {
        rig.run(BAR_FRAMES * 2, 500);
    }
    assert!(rigs[0].main == rigs[1].main, "the edit reached the next after it began");
    let after = BAR_FRAMES * 2 + 4_096;
    assert!((rigs[1].main[after] - 0.25).abs() < 1e-4, "the mix did not finish: {}", rigs[1].main[after]);
}

/// What a link sounds like rehearsed on the cue is what it sounds like
/// played to the room: the same moment, the same law, sample for sample.
#[test]
fn a_rehearsal_sounds_as_the_performance_will() {
    let (a, b) = (steady(BAR_FRAMES * 4, 0.5), steady(BAR_FRAMES * 4, 0.25));
    let point = BAR + BAR / 2;
    let mut room = Rig::new(120.0);
    room.send(PlaygroundCommand::Launch { player: PlayerId::A, source: audio(1, &a, BAR * 4) });
    room.send(PlaygroundCommand::LaunchAt {
        player: PlayerId::B,
        source: audio(2, &b, BAR * 4),
        after: PlayerId::A,
        ticks_into: point,
        mix: Some((1.0, BAR)),
        placement: 1,
    });
    room.run(BAR_FRAMES * 3, 512);
    let mut cue = Rig::new(120.0);
    cue.send(PlaygroundCommand::Rehearse {
        from: audio(1, &a, BAR * 4),
        into: audio(2, &b, BAR * 4),
        lead_ticks: point,
        point_ticks: point,
        mix_ticks: BAR,
        tail_ticks: BAR,
    });
    cue.run(BAR_FRAMES * 3, 512);
    let span = point as usize * FRAMES_PER_TICK + BAR_FRAMES;
    let (at, worst) = room.main[..span]
        .iter()
        .zip(&cue.cue[..span])
        .map(|(r, c)| (r - c).abs())
        .enumerate()
        .fold((0, 0.0f32), |m, (i, d)| if d > m.1 { (i, d) } else { m });
    assert!(worst < 1e-5, "the rehearsal and the room part by {worst} at frame {at}");
}
