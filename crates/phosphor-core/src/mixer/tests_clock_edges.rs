//! Following a MIDI clock at its edges: a burst straight after a dropout,
//! a late tick before a lost one, clumps across a jump of tempo, a master
//! that starts its clock afresh at Start, the bar's first notes on a
//! predicted downbeat, and a chord struck on that downbeat for a take
//! waiting on the master's Start.

use super::tests::{add_armed_synth, apply_all, setup_mixer};
use super::tests_clock_sim::{block_us, Jitter, Master, Sim, FRAMES};
use super::*;
use crate::clip::ClipEvent;

/// A 120 BPM master, following for seven seconds since its Start.
fn rolling() -> Sim {
    let mut master = Master::new(120.0, 1_000.0);
    master.running = false;
    let mut sim = Sim::new(master);
    sim.run(1.0, |_, _, _| {});
    sim.master.start();
    sim.run(6.0, |_, _, _| {});
    sim
}

/// Fifteen seconds on: the worst the song is out, and where it settles.
fn settle(sim: &mut Sim) -> (f64, f64) {
    let (mut worst, mut tail) = (0.0f64, Vec::new());
    sim.run(15.0, |s, song, truth| {
        let Some(t) = truth.filter(|_| s.transport.is_playing()) else { return };
        let ms = s.ms(song, t);
        worst = worst.max(ms.abs());
        tail.push(ms);
    });
    let n = tail.len().min(300);
    (worst, tail[tail.len() - n..].iter().sum::<f64>() / n as f64)
}

/// Run `until` with the master's ticks passing over `send` instead of the
/// wire as usual: a tick sent late, or not at all.
fn run_sending(sim: &mut Sim, until: f64, mut send: impl FnMut(&mut Master, usize, f64)) {
    let mut out = vec![0.0f32; FRAMES * 2];
    let mut n = 0;
    while sim.now < until {
        let heard = sim.now + block_us();
        while sim.master.due <= heard {
            let t = sim.master.due;
            let place = sim.master.last.1 + 40.0;
            sim.master.last = (t, place);
            send(&mut sim.master, n, t);
            n += 1;
            sim.master.due += sim.master.period();
        }
        let messages = sim.master.arrived(sim.now);
        sim.mixer.process_at(&mut out, &messages, &sim.transport, sim.now as u64);
        sim.mixer.advance_transport(&sim.transport, FRAMES);
        sim.now += block_us();
    }
}

/// A second's dropout, then four ticks in one clump; a tick 11 ms late and
/// the next lost; clumps across a jump to 132 and to 118; clumps at 90:
/// each settles on the beat.
#[test]
fn rough_edges_settle_on_the_beat() {
    let mut sim = rolling();
    let resume = sim.now + 1e6;
    run_sending(&mut sim, resume, |_, _, _| {});
    sim.master.jitter = Jitter::Clump;
    sim.master.clump_left = 4;
    sim.master.once = true;
    let (worst, last) = settle(&mut sim);
    eprintln!("a dropout then a burst: worst {worst:.2} ms, then {last:+.2} ms");
    assert!(last.abs() < 1.0, "a dropout then a burst left the song {last:+.2} ms off");

    let mut sim = rolling();
    let soon = sim.now + 50_000.0;
    run_sending(&mut sim, soon, |master, n, t| if n == 0 { master.send(t + 11_000.0, &[0xF8]) });
    let (worst, last) = settle(&mut sim);
    eprintln!("a late tick then a lost one: worst {worst:.2} ms, then {last:+.2} ms");
    assert!(last.abs() < 1.0, "a late tick then a lost one left the song {last:+.2} ms off");

    for bpm in [132.0, 118.0] {
        let mut sim = rolling();
        sim.master.jitter = Jitter::Clump;
        sim.run(5.0, |_, _, _| {});
        sim.master.bpm = bpm;
        let (worst, last) = settle(&mut sim);
        eprintln!("clumps, 120 to {bpm}: worst {worst:.2} ms, then {last:+.2} ms");
        assert!(last.abs() < 1.0, "clumps across a jump to {bpm} left the song {last:+.2} ms off");
    }

    let mut master = Master::with(90.0, Jitter::Clump);
    master.running = false;
    let mut sim = Sim::new(master);
    sim.run(2.0, |_, _, _| {});
    sim.master.start();
    let (worst, last) = settle(&mut sim);
    eprintln!("clumps at 90: worst {worst:.2} ms, then {last:+.2} ms");
    assert!(last.abs() < 1.0, "clumps at 90 left the song {last:+.2} ms off");
}

/// A master that starts its clock afresh at Start, its first tick a
/// millisecond after — not where its running clock said the downbeat
/// would be: the song, rolled on the prediction, is back on the beat.
#[test]
fn a_master_that_restarts_its_clock_at_start_is_followed() {
    for share in [0.2, 0.5, 0.8] {
        let mut master = Master::new(120.0, 300.0);
        master.running = false;
        let mut sim = Sim::new(master);
        sim.run(2.0, |_, _, _| {});
        let at = sim.master.due - sim.master.period() * share;
        sim.master.send(at, &[0xFA]);
        sim.master.due = at + 1_000.0;
        sim.master.running = true;
        sim.master.last = (0.0, 0.0);
        let mut tail = Vec::new();
        sim.run(8.0, |s, song, truth| {
            if let Some(t) = truth.filter(|_| s.transport.is_playing() && s.master.last.0 > 0.0) {
                tail.push(s.ms(song, t));
            }
        });
        let last = tail[tail.len() - 200..].iter().sum::<f64>() / 200.0;
        eprintln!("a clock restarted {share} of a tick early: then {last:+.2} ms");
        assert!(last.abs() < 1.0, "restarted {share} of a tick early: {last:+.2} ms off");
    }
}

/// A clip's note on the first tick and one on beat two, rolled on a
/// predicted downbeat partway through a callback: each played once.
#[test]
fn the_bars_first_notes_play_once_on_a_predicted_downbeat() {
    for lead in [0.9, 0.3, 0.05] {
        let mut sim = Sim::new({
            let mut m = Master::new(120.0, 0.0);
            m.running = false;
            m
        });
        let _track = add_armed_synth(&sim.tx, 0);
        sim.tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: 3840 }).unwrap();
        let events = vec![ClipEvent::new(0, 0x90, 60, 100), ClipEvent::new(120, 0x80, 60, 0), ClipEvent::new(960, 0x90, 62, 100)];
        sim.tx.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events }).unwrap();
        apply_all(&mut sim.mixer);
        sim.run(2.0, |_, _, _| {});
        let at = sim.master.due - sim.master.period() * lead;
        sim.master.send(at, &[0xFA]);
        sim.master.running = true;
        sim.master.last = (0.0, 0.0);
        let mut seen = Vec::new();
        sim.run(1.2, |s, _, _| {
            let track = &s.mixer.tracks[0];
            seen.extend(track.plugin_events.iter().filter(|e| e.status == 0x90 && e.data2 > 0).map(|e| e.data1));
        });
        assert_eq!(seen, vec![60, 62], "Start {lead} of a tick ahead: note-ons {seen:?}");
    }
}

/// R armed for the master's Start, and a chord struck on its downbeat —
/// in the very callback the song rolls in, and a hair before it: both are
/// in the take, on its first tick.
#[test]
fn a_chord_on_the_downbeat_is_in_the_take() {
    for early in [0.0, 4_000.0] {
        let (mut mixer, tx, _takes, transport) = setup_mixer();
        let status = Arc::new(FollowStatus::default());
        mixer.set_follow_status(Arc::clone(&status));
        let handle = add_armed_synth(&tx, 0);
        handle.config.set_volume(1.0);
        tx.send(MixerCommand::FollowClock(true)).unwrap();
        apply_all(&mut mixer);
        let mut master = Master::new(120.0, 0.0);
        master.running = false;
        let mut sim = Sim { mixer, tx, transport, master, status, now: 1_000_000.0, changes: 0 };
        sim.run(2.0, |_, _, _| {});
        sim.transport.toggle_record();
        let downbeat = sim.master.due;
        sim.master.send(downbeat - sim.master.period() * 0.9, &[0xFA]);
        sim.master.running = true;
        sim.master.last = (0.0, 0.0);
        // The chord, struck `early` before the downbeat as the player hears
        // it — the song heard a block on from when it is made.
        sim.master.send(downbeat - early - block_us(), &[0x90, 60, 100]);
        sim.run(0.3, |_, _, _| {});
        let buf = &sim.mixer.tracks[0].record_buf;
        assert!(buf.is_active() && buf.start_tick() == 0, "the take did not start on the downbeat");
        assert!(!buf.is_empty(), "the chord {early} us before the downbeat is missing from the take");
    }
}
