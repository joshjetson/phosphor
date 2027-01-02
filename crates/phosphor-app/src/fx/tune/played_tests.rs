//! Tune playing to played notes: a note held snaps the voice from its own
//! sample, a release holds through legato's gaps, the nearest of several
//! held wins, and with nothing held the voice passes or follows the song.

use super::*;
use phosphor_core::fx::{NoteEvents, PITCH_HISTORY};
use phosphor_dsp::fx::tune::{PARAM_FLEX, PARAM_FROM, PARAM_HUMANIZE, PARAM_KEY, PARAM_NO_NOTE, PARAM_SCALE, PARAM_SPEED};
use phosphor_plugin::MidiEvent;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 256;
const HOP: usize = 128;

/// A sine held 48 cents above E4, between E and F.
fn between_e_and_f(frames: usize) -> Vec<f32> {
    let hz = 440.0 * ((64.48 - 69.0) / 12.0f64).exp2();
    (0..frames).map(|i| (0.3 * (std::f64::consts::TAU * hz * i as f64 / RATE).sin()) as f32).collect()
}

fn on(at: usize, note: u8) -> (usize, MidiEvent) {
    (at, MidiEvent { sample_offset: 0, status: 0x90, data1: note, data2: 100 })
}

fn off(at: usize, note: u8) -> (usize, MidiEvent) {
    (at, MidiEvent { sample_offset: 0, status: 0x80, data1: note, data2: 0 })
}

/// A hard Tune playing to a track's notes, `no note` as given.
fn playing(no_note: f32) -> Tune {
    let mut fx = Tune::new();
    fx.init(RATE, BLOCK);
    for (index, value) in [(PARAM_SPEED, 0.0), (PARAM_FLEX, 0.0), (PARAM_HUMANIZE, 0.0), (PARAM_FROM, 2.0), (PARAM_NO_NOTE, no_note)] {
        fx.set_parameter(index, value);
    }
    fx
}

/// The voice through `fx` in blocks, `events` (frame, event) handed to the
/// block each falls in as the mixer hands them, the song in C major: every
/// hop's output, as MIDI numbers.
fn run(fx: &mut Tune, frames: usize, events: &[(usize, MidiEvent)]) -> Vec<Option<f32>> {
    let voice = between_e_and_f(frames);
    let map = ChordMap::new(Vec::new()).with_key(Some(0b1010_1011_0101));
    let meter = fx.pitch_meter().unwrap();
    let mut outs = Vec::new();
    let mut hops = vec![PitchHop { input: None, output: None }; PITCH_HISTORY];
    for (n, chunk) in voice.chunks(BLOCK).enumerate() {
        let start = n * BLOCK;
        let block: Vec<MidiEvent> = events
            .iter()
            .filter(|(at, _)| (start..start + chunk.len()).contains(at))
            .map(|&(at, e)| MidiEvent { sample_offset: (at - start) as u32, ..e })
            .collect();
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        let ctx = FxContext { chords: &map, notes: NoteEvents { events: &block, from: 0 }, ..FxContext::bare(RATE as f32) };
        let before = meter.written();
        fx.process(&mut l, &mut r, &ctx);
        let got = meter.history(&mut hops);
        let new = (meter.written() - before) as usize;
        outs.extend(hops[got - new..got].iter().map(|h| h.output));
    }
    outs
}

/// The output of the hop that ends at or after `frame`: hop `j` ends at
/// frame `(j + 1) · hop − 1`.
fn hop_at(outs: &[Option<f32>], frame: usize) -> Option<f32> {
    outs[(frame + 1).div_ceil(HOP) - 1].map(f32::round)
}

/// **A note held snaps from its own sample**: nothing held, the voice
/// passes as sung (between E and F); F struck, the first hop to end once
/// its sound comes out lands on F, the one before still passes.
#[test]
fn a_note_held_snaps_the_voice_from_its_own_sample() {
    let mut fx = playing(0.0);
    let late = fx.latency();
    let strike = 20_000;
    let outs = run(&mut fx, 40_000, &[on(strike, 65)]);
    let at = strike + late;
    let first = (at + 1).div_ceil(HOP) - 1;
    assert_eq!(hop_at(&outs, at - 2 * HOP), Some(64.0), "nothing held: the voice as sung, 64.48");
    assert!(outs[first - 1].is_some_and(|o| (o - 64.48).abs() < 0.05), "the hop before passes: {:?}", outs[first - 1]);
    assert_eq!(outs[first].map(f32::round), Some(65.0), "the first hop after lands on F");
    assert_eq!(hop_at(&outs, 35_000), Some(65.0));
}

/// **A release holds through legato's gap**: F let go, the voice stays on
/// F for the grace, then passes; a note struck inside the grace takes over
/// at once.
#[test]
fn a_release_holds_for_the_grace_then_passes() {
    let mut fx = playing(0.0);
    let late = fx.latency();
    let grace = (held::GRACE_S * RATE) as usize;
    let outs = run(&mut fx, 60_000, &[on(5_000, 65), off(20_000, 65)]);
    assert_eq!(hop_at(&outs, 20_000 + late + grace - 2 * HOP), Some(65.0), "inside the grace: still F");
    let after = outs[(20_000 + late + grace + 2 * HOP) / HOP];
    assert!(after.is_some_and(|o| (o - 64.48).abs() < 0.05), "past it: as sung, {after:?}");
    // A legato line: E let go, G struck 20 ms later — the voice never passes.
    let mut fx = playing(0.0);
    let outs = run(&mut fx, 60_000, &[on(5_000, 64), off(20_000, 64), on(20_960, 65)]);
    let gap: Vec<_> = (20_000 + late..21_000 + late + 2 * HOP).step_by(HOP).map(|f| hop_at(&outs, f)).collect();
    assert!(gap.iter().all(|o| matches!(o, Some(64.0) | Some(65.0))), "through the gap it holds a note: {gap:?}");
}

/// **Several held: the nearest wins**, in any octave: E and G held, a
/// voice between E and F lands on E; F and A, on F; F two octaves down, on F.
#[test]
fn of_several_held_the_nearest_to_the_voice_wins() {
    for (held, want) in [(&[64u8, 67][..], 64.0), (&[65, 69][..], 65.0), (&[41][..], 65.0)] {
        let mut fx = playing(0.0);
        let events: Vec<_> = held.iter().map(|&n| on(1_000, n)).collect();
        let outs = run(&mut fx, 30_000, &events);
        assert_eq!(hop_at(&outs, 25_000), Some(want), "{held:?}");
    }
}

/// **A note played is where the voice goes, up to a tritone**: with the
/// factory flex, which leaves a voice sung well off its song note alone,
/// a G held two and a half semitones from the voice still takes it there.
#[test]
fn flex_stands_aside_for_a_note_played() {
    let mut fx = Tune::new();
    fx.init(RATE, BLOCK);
    fx.set_parameter(PARAM_FROM, 2.0);
    let outs = run(&mut fx, 48_000, &[on(1_000, 67)]);
    assert_eq!(hop_at(&outs, 44_000), Some(67.0), "the voice between E and F on G");
    // A♯ held: five and a half semitones up, past the song's four, reached.
    let mut fx = playing(0.0);
    let outs = run(&mut fx, 48_000, &[on(1_000, 70)]);
    assert_eq!(hop_at(&outs, 44_000), Some(70.0), "a held note five and a half semitones off");
}

/// **Nothing held, `no note` decides**: `pass` leaves the voice as sung;
/// `key` corrects it to the song — here C major, where 64.48 is nearest E
/// — as with no notes at all.
#[test]
fn with_nothing_held_it_passes_or_follows_the_song() {
    let mut pass = playing(0.0);
    let outs = run(&mut pass, 30_000, &[]);
    assert!(outs[200].is_some_and(|o| (o - 64.48).abs() < 0.05), "pass: {:?}", outs[200]);
    let mut key = playing(1.0);
    let outs = run(&mut key, 30_000, &[]);
    assert_eq!(hop_at(&outs, 25_000), Some(64.0), "key: the song's E");
    // A key of its own is what `key` follows too.
    let mut own = playing(1.0);
    own.set_parameter(PARAM_KEY, 11.0);
    own.set_parameter(PARAM_SCALE, 1.0);
    let outs = run(&mut own, 30_000, &[]);
    assert_eq!(hop_at(&outs, 25_000), Some(65.0), "B\u{266d} major has no E: its F, a key of its own");
}

/// **Passing is the dry to the bit**, once the voice has settled: what
/// comes out is what went in the latency before.
#[test]
fn passing_comes_out_exactly_as_it_went_in() {
    let mut fx = playing(0.0);
    let late = fx.latency();
    let voice = between_e_and_f(20_000);
    let mut out = Vec::new();
    for chunk in voice.chunks(BLOCK) {
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        fx.process(&mut l, &mut r, &FxContext::bare(RATE as f32));
        out.extend(l);
    }
    let differ = (late..voice.len()).filter(|&i| out[i] != voice[i - late]).count();
    assert_eq!(differ, 0);
}

/// **The face hears what is held**: the meter says played notes are
/// followed, and which.
#[test]
fn the_meter_says_what_is_held() {
    let mut fx = playing(0.0);
    let _ = run(&mut fx, 20_000, &[on(1_000, 60), on(1_000, 64)]);
    assert_eq!(fx.pitch_meter().unwrap().now().held, Some(1 | 1 << 4));
    let mut song = Tune::new();
    song.init(RATE, BLOCK);
    let _ = run(&mut song, 5_000, &[on(1_000, 60)]);
    assert_eq!(song.pitch_meter().unwrap().now().held, None, "following the song, no notes are held");
}

/// Held notes: a key struck twice holds until both let go, all notes off
/// clears everything, and the grace runs from the last release.
#[test]
fn held_counts_keys_and_clears_on_all_notes_off() {
    let mut held = held::Held::new(RATE);
    let events = [
        MidiEvent { sample_offset: 0, status: 0x90, data1: 60, data2: 90 },
        MidiEvent { sample_offset: 1, status: 0x91, data1: 60, data2: 90 },
        MidiEvent { sample_offset: 2, status: 0x80, data1: 60, data2: 0 },
    ];
    held.hear(&NoteEvents { events: &events, from: 0 }, 64, 0, 10);
    held.advance(20);
    assert_eq!(held.mask(), 1, "struck on two channels, one let go: still held");
    let all_off = [MidiEvent { sample_offset: 0, status: 0xB0, data1: 123, data2: 0 }];
    held.hear(&NoteEvents { events: &all_off, from: 0 }, 64, 64, 10);
    assert_eq!(held.next_change(20), Some(74));
    held.advance(74);
    assert_eq!(held.mask(), 0);
    assert!(held.is_idle(), "all notes off leaves no grace");
}
