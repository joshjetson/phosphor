//! The punch on the audio thread: notes record only inside the loop
//! brace while the song plays through it, and the take is handed on as
//! the playhead leaves it — with the loop off, pre-roll and all.

use super::takes::take_channel;
use super::tests::make_note_on;
use super::tests_pressure::armed_log;
use super::*;
use phosphor_midi::message::MidiMessage;

const RATE: u32 = 44_100;
const BLOCK: usize = 256;
const BAR: i64 = Transport::PPQ * 4;

fn off(note: u8) -> MidiMessage {
    MidiMessage::from_bytes(&[0x80, note, 0]).unwrap()
}

/// From the top, loop off, the punch on bar 2: a note in the pre-roll and
/// one after the punch-out are not recorded; the one inside is, and the
/// take comes as the playhead leaves the brace — not at the stop.
#[test]
fn a_punch_records_only_inside_the_brace_and_hands_the_take_on_at_its_out() {
    let (tx, rx) = mixer_command_channel();
    let (take_tx, takes) = take_channel(16);
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), take_tx, RATE, BLOCK);
    let _heard = armed_log(&tx);
    let transport = Transport::new(120.0);
    transport.set_loop_range(BAR, BAR * 2);
    transport.set_punch(true);
    let mut out = vec![0.0f32; BLOCK * 2];
    mixer.process(&mut out, &[], &transport);
    transport.toggle_record();
    transport.play();
    let mut handed_at = None;
    let mut notes_at: Vec<(i64, u8)> = Vec::new();
    for _ in 0..2_000 {
        let at = transport.position_ticks();
        if at >= BAR * 3 {
            break;
        }
        // A strike a block's worth into the pre-roll, one a beat into the
        // brace, and one a beat past it — each let go a few blocks on.
        let struck = notes_at.len();
        let strike = |tick: i64, n: usize| struck == n && at >= tick;
        let midi = if strike(Transport::PPQ, 0) {
            notes_at.push((at, 60));
            vec![make_note_on(60, 100)]
        } else if strike(BAR + Transport::PPQ, 1) {
            notes_at.push((at, 64));
            vec![make_note_on(64, 100)]
        } else if strike(BAR * 2 + Transport::PPQ, 2) {
            notes_at.push((at, 67));
            vec![make_note_on(67, 100)]
        } else if notes_at.last().is_some_and(|&(t, _)| at > t + 200 && at < t + 230) {
            vec![off(notes_at.last().unwrap().1)]
        } else {
            Vec::new()
        };
        mixer.process(&mut out, &midi, &transport);
        transport.advance(BLOCK as u32, RATE);
        if handed_at.is_none() {
            if let Ok(snap) = takes.try_recv() {
                handed_at = Some((transport.position_ticks(), snap));
            }
        }
    }
    assert_eq!(notes_at.len(), 3, "the test played {notes_at:?}");
    let (when, snap) = handed_at.expect("the punched take never came");
    assert!((BAR * 2..BAR * 2 + BAR / 4).contains(&when), "the take came at tick {when}, not as the playhead left the brace");
    let heard: Vec<(u8, i64)> = snap.notes.iter().map(|n| (n.note, snap.start_tick + n.start_tick)).collect();
    assert_eq!(heard.len(), 1, "only the note inside the brace records: {heard:?}");
    assert_eq!(heard[0].0, 64);
    assert!((heard[0].1 - (BAR + Transport::PPQ)).abs() < 40, "the note landed at {}", heard[0].1);
    // Nothing more: the note after the out started no take.
    assert!(takes.try_recv().is_err(), "a take was recorded past the punch");
}

/// The punch off, the same pass records everything as it always has.
#[test]
fn with_the_punch_off_the_same_pass_records_from_the_top() {
    let (tx, rx) = mixer_command_channel();
    let (take_tx, takes) = take_channel(16);
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), take_tx, RATE, BLOCK);
    let _heard = armed_log(&tx);
    let transport = Transport::new(120.0);
    transport.set_loop_range(BAR, BAR * 2);
    let mut out = vec![0.0f32; BLOCK * 2];
    mixer.process(&mut out, &[], &transport);
    transport.toggle_record();
    transport.play();
    for block in 0..100 {
        let midi = match block {
            2 => vec![make_note_on(60, 100)],
            20 => vec![off(60)],
            _ => Vec::new(),
        };
        mixer.process(&mut out, &midi, &transport);
        transport.advance(BLOCK as u32, RATE);
    }
    transport.toggle_record();
    mixer.process(&mut out, &[], &transport);
    let snap = takes.try_recv().expect("no take");
    assert_eq!(snap.notes.len(), 1, "the pre-roll's note was lost with the punch off");
}
