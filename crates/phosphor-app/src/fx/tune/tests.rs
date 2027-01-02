use super::*;
use crate::state::FxType;
use phosphor_core::chord_map::{ChordMap, ChordTones};
use phosphor_core::fx::PITCH_HISTORY;
use phosphor_dsp::fx::tune::{
    default_natural_params, range_latency, Range, PARAM_FLEX, PARAM_HUMANIZE, PARAM_KEY, PARAM_RANGE, PARAM_SCALE, PARAM_SPEED,
};

const IONIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const C_MAJOR: u16 = 0b1010_1011_0101;

fn installed(rate: f64) -> Tune {
    let mut fx = Tune::new();
    fx.init(rate, 512);
    fx
}

/// The name is the session's key; if the two ever differ a saved chain
/// loads as nothing.
#[test]
fn the_name_is_the_session_key() {
    assert_eq!(Tune::new().name(), Tune::NAME);
    assert_eq!(Tune::NAME, FxType::Tune.key());
    assert_eq!(FxType::from_key("tune-1"), Some(FxType::Tune));
}

/// The controls are the engine's own, in its order, with its defaults; it
/// wants no key and it publishes a pitch.
#[test]
fn it_declares_the_engines_own_controls() {
    let fx = installed(44_100.0);
    assert_eq!(fx.parameter_count(), PARAM_COUNT);
    assert!(fx.parameter_info(PARAM_COUNT).is_none());
    assert!(!fx.wants_key());
    assert!(fx.pitch_meter().is_some());
    for (index, &default) in default_natural_params().iter().enumerate() {
        let info = fx.parameter_info(index).expect("a control at every index");
        assert_eq!((fx.get_parameter(index), info.default), (default, default), "index {index}");
    }
}

/// **The latency the mixer plans from is the latency the effect
/// reports**, for every range at every common rate, and it moves with the
/// range alone.
#[test]
fn the_planned_latency_is_the_reported_one() {
    for rate in [44_100u32, 48_000, 96_000] {
        for (index, &range) in Range::ALL.iter().enumerate() {
            let mut fx = installed(f64::from(rate));
            fx.set_parameter(PARAM_RANGE, index as f32);
            fx.set_parameter(PARAM_SPEED, 0.0);
            let mut params = default_natural_params().to_vec();
            params[PARAM_RANGE] = index as f32;
            params[PARAM_SPEED] = 0.0;
            // A block for the change of range to land.
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            fx.process(&mut l, &mut r, &FxContext::bare(rate as f32));
            assert_eq!(fx.latency(), crate::fx::latency_of(FxType::Tune, &params, rate), "{range:?} at {rate}");
            assert_eq!(fx.latency(), range_latency(range, f64::from(rate)));
            assert!(fx.latency() <= crate::fx::reach_of(FxType::Tune, rate));
        }
    }
    // A high voice is about 5 ms late at 48 kHz, a bass about 13.5: the
    // head's margin sized for a played note's tritone.
    assert_eq!(range_latency(Range::HighVoice, 48_000.0), 244);
    assert_eq!(range_latency(Range::Bass, 48_000.0), 644);
}

/// Where the notes come from: Tune's own key when it has one; else the
/// chord in force, its scale and its tones; else — before the first chord
/// and under "no chord" — the song's key; else every note.
#[test]
fn the_notes_follow_the_chords_then_the_key_then_every_note() {
    let bar = 1920;
    let f = ChordTones::new(5, 5, &[0, 4, 7], &IONIAN);
    let map = ChordMap::new(vec![(bar, Some(f)), (2 * bar, None)]).with_key(Some(C_MAJOR));
    let params = default_natural_params();
    assert_eq!(follow_at(&params, &map, 0), Follow { scale: C_MAJOR, chord: 0 }, "before the first chord: the key");
    assert_eq!(follow_at(&params, &map, bar + 5), Follow { scale: f.scale_mask, chord: f.tones }, "under F: its scale and tones");
    assert_eq!(follow_at(&params, &map, 2 * bar + 5), Follow { scale: C_MAJOR, chord: 0 }, "no chord: the key again");
    assert_eq!(follow_at(&params, &ChordMap::EMPTY, 0), Follow { scale: 0, chord: 0 }, "nothing: every note");
    // A key of its own: D, in its second scale (minor).
    let mut own = params;
    own[PARAM_KEY] = 3.0;
    own[PARAM_SCALE] = 2.0;
    let d_minor = scale_mask(2, KEY_SCALES[1].1);
    assert_eq!(follow_at(&own, &map, bar + 5), Follow { scale: d_minor, chord: 0 });
    own[PARAM_SCALE] = 0.0;
    assert_eq!(follow_at(&own, &map, bar + 5), Follow { scale: EVERY_NOTE, chord: 0 }, "a key of every note");
}

/// A sine held 48 cents above E4, between E and F.
fn between_e_and_f(frames: usize, rate: f64) -> Vec<f32> {
    let hz = 440.0 * ((64.48 - 69.0) / 12.0f64).exp2();
    (0..frames).map(|i| (0.3 * (std::f64::consts::TAU * hz * i as f64 / rate).sin()) as f32).collect()
}

/// **A chord change mid-block is heard from its own sample**: the song
/// goes from C to F in the middle of a block, and the voice between E and
/// F moves from E — C's tone — to F — F's — at the hop after the change
/// reaches the corrected sound, not a block later.
#[test]
fn a_chord_change_mid_block_retargets_at_its_sample() {
    let rate = 48_000.0;
    // Ticks a sample: a block of 512 is sixteen ticks exactly.
    let tps = 1.0 / 32.0;
    let c = ChordTones::new(0, 0, &[0, 4, 7], &IONIAN);
    let f = ChordTones::new(5, 5, &[0, 4, 7], &IONIAN);
    let change = 20_000i64;
    let map = ChordMap::new(vec![(0, Some(c)), (change, Some(f))]);
    let mut fx = installed(rate);
    // A hard tune, so the voice halfway between lands wholly on its note.
    for (index, value) in [(PARAM_SPEED, 0.0), (PARAM_FLEX, 0.0), (PARAM_HUMANIZE, 0.0)] {
        fx.set_parameter(index, value);
    }
    let voice = between_e_and_f(1_200_000, rate);
    let late = fx.latency();
    let meter = fx.pitch_meter().unwrap();
    // The frame whose corrected sound was sung at the change.
    let at = (change as f64 / tps) as usize + late;
    let block = 512;
    let mut seen = Vec::new();
    for (n, chunk) in voice.chunks(block).enumerate().take(at / block + 3) {
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        let ctx = FxContext { playing: true, chords: &map, tick: (n * block / 32) as i64, ticks_per_sample: tps, ..FxContext::bare(rate as f32) };
        fx.process(&mut l, &mut r, &ctx);
        let mut hops = vec![PitchHop { input: None, output: None }; 512];
        let got = meter.history(&mut hops);
        seen.push((n * block, meter.written(), hops[..got].last().and_then(|h| h.output)));
    }
    let hop = 128;
    let before = seen.iter().rfind(|(start, ..)| start + block <= at - hop).and_then(|s| s.2).unwrap();
    let after = seen.last().and_then(|s| s.2).unwrap();
    assert_eq!(before.round(), 64.0, "under C the voice lands on E");
    assert_eq!(after.round(), 65.0, "under F it lands on F");
    // And the first hop to end at or after the change is F's, the one
    // before it C's: hop `j` ends at frame `(j + 1) · hop − 1`, and every
    // hop is in the meter's history.
    let mut hops = vec![PitchHop { input: None, output: None }; 1024];
    let got = meter.history(&mut hops);
    let written = meter.written() as usize;
    let first_after = (at + 1).div_ceil(hop) - 1;
    let index = got - (written - first_after);
    assert_eq!(hops[index].output.map(f32::round), Some(65.0), "the first hop after the change");
    assert_eq!(hops[index - 1].output.map(f32::round), Some(64.0), "the hop before it");
}

/// **Round a loop, the sound from its end keeps its chord**: the loop is
/// C then F, the bar before it D. Just after the wrap the corrected sound
/// is still the voice sung over the loop's last F, and lands on F — not on
/// E, as D, the chord before the loop's start, would have it — then on E,
/// C's tone, once the sound from the loop's start comes through. The wrap
/// falls inside a block, cut there as the mixer cuts it.
#[test]
fn round_a_loop_the_sound_from_its_end_keeps_its_chord() {
    let rate = 48_000.0;
    let tps = 1.0 / 32.0;
    let bar = 1920i64;
    let d = ChordTones::new(2, 2, &[0, 4, 7], &IONIAN);
    let c = ChordTones::new(0, 0, &[0, 4, 7], &IONIAN);
    let f = ChordTones::new(5, 5, &[0, 4, 7], &IONIAN);
    let map = ChordMap::new(vec![(0, Some(d)), (bar, Some(c)), (2 * bar, Some(f))]);
    let (loop_start, loop_end) = (bar, 3 * bar);
    let mut fx = installed(rate);
    for (index, value) in [(PARAM_SPEED, 0.0), (PARAM_FLEX, 0.0), (PARAM_HUMANIZE, 0.0)] {
        fx.set_parameter(index, value);
    }
    let late = fx.latency();
    let meter = fx.pitch_meter().unwrap();
    let voice = between_e_and_f(80_000, rate);
    // Half a bar before the loop's end, in blocks of 100 frames: the wrap
    // lands 40 frames into one.
    let first = loop_end - bar / 2;
    let wrap = ((loop_end - first) as f64 / tps) as usize;
    let (mut done, mut tick) = (0usize, first as f64);
    while done < voice.len() {
        let mut part = 100.min(voice.len() - done);
        if done < wrap && done + part > wrap {
            part = wrap - done;
        }
        let (mut l, mut r) = (voice[done..done + part].to_vec(), voice[done..done + part].to_vec());
        let ctx = FxContext { playing: true, chords: &map, tick: tick.floor() as i64, ticks_per_sample: tps, ..FxContext::bare(rate as f32) };
        fx.process(&mut l, &mut r, &ctx);
        done += part;
        tick += part as f64 * tps;
        if done == wrap {
            tick = loop_start as f64;
        }
    }
    let mut hops = vec![PitchHop { input: None, output: None }; PITCH_HISTORY];
    let got = meter.history(&mut hops);
    let written = meter.written() as usize;
    let hop = 128;
    // Hop `j` ends at frame `(j + 1) · hop − 1`.
    let out = |frame: usize| hops[got - (written - ((frame + 1).div_ceil(hop) - 1))].output.map(f32::round);
    assert_eq!(out(wrap - hop), Some(65.0), "before the wrap, under F");
    assert_eq!(out(wrap + late - hop), Some(65.0), "just after it, the loop's end still sounding: F");
    assert_eq!(out(wrap + late + 2 * hop), Some(64.0), "the loop's start through: C's E");
}

/// **A song saved before played notes opens as it was**, its 23 controls
/// and no more; `from` turned on it lands, the one between at its default.
#[test]
fn a_tune_saved_before_played_notes_opens_unchanged_and_takes_from() {
    use phosphor_dsp::fx::tune::{PARAM_FROM, PARAM_NO_NOTE, STRIP_END};
    let mut old = default_natural_params()[..STRIP_END].to_vec();
    old[PARAM_SPEED] = 0.0;
    let saved = crate::session::SessionFx { kind: "tune-1".into(), params: old.clone(), ..Default::default() };
    let (mut chain, unknown) = crate::session::chain_from_session(&[saved]);
    assert_eq!(unknown, 0);
    assert_eq!(chain[0].params, old, "every saved control as it was, and no more");
    chain[0].set_param(PARAM_NO_NOTE, 1.0);
    assert_eq!((chain[0].params.len(), chain[0].params[PARAM_FROM], chain[0].params[PARAM_NO_NOTE]), (PARAM_COUNT, 0.0, 1.0));
    assert_eq!(&chain[0].params[..STRIP_END], old.as_slice());
}

/// On a synth's track Tune starts at the instrument range; on an audio
/// track at a voice's.
#[test]
fn a_synths_track_starts_at_the_instrument_range() {
    use phosphor_core::project::TrackKind;
    assert_eq!(range_for(TrackKind::Instrument), vec![(PARAM_RANGE, 2.0)]);
    assert!(range_for(TrackKind::Audio).is_empty());
    assert_eq!(Range::ALL[2], Range::Instrument);
}
