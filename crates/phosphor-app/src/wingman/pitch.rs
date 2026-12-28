//! What a track's notes are heard as: the pitch shifters its sound passes
//! through — its own chain, then each group it plays into — to the nearest
//! semitone.
//!
//! A shifter at full mix moves every pitch; one mixed in part leaves the
//! dry pitch sounding under the moved one, as a harmonizer does, so both
//! are heard. Off, bypassed, at no mix or no shift, it moves nothing. The
//! master moves every track alike, so it changes nothing a player matches
//! against, and is left out.

use phosphor_dsp::fx::pitch::{natural_param, shift_of, PARAM_CENTS, PARAM_MIX, PARAM_SEMI};

use crate::state::{FxInstance, FxType, TrackState};

/// How deep groups are followed: past any real song's nesting, and a stop
/// should a broken file ever make a group its own parent.
const MOST_GROUPS: usize = 8;

/// The semitone offsets a track's notes are heard at, a bit an offset:
/// bit 64 is unmoved, bit 64 + k moved by k.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard(u128);

impl Heard {
    /// Heard as written.
    pub const AS_WRITTEN: Self = Self(1 << 64);

    /// Each offset, a semitone a step.
    pub fn offsets(self) -> impl Iterator<Item = i32> {
        (0..128).filter(move |b| self.0 & 1u128 << b != 0).map(|b| b - 64)
    }

    /// `pitches` as they are heard: every offset of every pitch.
    #[must_use]
    pub fn of(self, pitches: u128) -> u128 {
        self.offsets().fold(0, |heard, k| heard | moved(pitches, k))
    }

    /// Moved again by a shifter at `k` semitones, `full` when its mix is
    /// all wet and the unmoved sound is gone.
    fn then(self, k: i32, full: bool) -> Self {
        let shifted = Self(moved(self.0, k));
        if full { shifted } else { Self(self.0 | shifted.0) }
    }
}

/// `bits` moved `k` places up, or down for a negative `k`; what moves
/// off either end is gone.
#[must_use]
pub fn moved(bits: u128, k: i32) -> u128 {
    match k {
        0 => bits,
        1..=127 => bits << k,
        -127..=-1 => bits >> -k,
        _ => 0,
    }
}

/// Where in the song a shift is read: automation and LFOs move a
/// shifter's controls as the song plays, so what is heard is a question
/// of when.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct At {
    pub tick: i64,
    /// Seconds into the song at `tick`, for an LFO that runs free.
    pub seconds: f64,
}

/// A pitch shifter's move, in whole semitones, and whether it is at full
/// mix — or `None` where it moves nothing heard. Its controls are read as
/// the engine plays them at `at`: a lane's value, an LFO's swing round it,
/// else the knob (see [`crate::envelope::played_at`]).
fn shifter_move(owner: &TrackState, slot: usize, fx: &FxInstance, at: At) -> Option<(i32, bool)> {
    if fx.fx_type != FxType::PitchShifter || fx.bypass {
        return None;
    }
    let played = |param: usize| {
        let set = fx.params.get(param).copied().or_else(|| natural_param(param).map(|p| p.default)).unwrap_or(0.0);
        crate::envelope::played_at(owner, phosphor_core::modulation::Target::Effect { slot, param }, at.tick, at.seconds)
            .unwrap_or(set)
    };
    let mut controls = [0.0f32; PARAM_CENTS + 1];
    controls[PARAM_SEMI] = played(PARAM_SEMI);
    controls[PARAM_CENTS] = played(PARAM_CENTS);
    let mix = played(PARAM_MIX);
    let k = shift_of(&controls).round().clamp(-48.0, 48.0) as i32;
    (mix > 0.0 && k != 0).then_some((k, mix >= 100.0))
}

/// Every shifter `track`'s sound passes, in order: its own chain, then
/// its group's, and that group's group.
fn shifters<'a>(tracks: &'a [TrackState], track: &'a TrackState, at: At) -> impl Iterator<Item = (i32, bool)> + 'a {
    std::iter::successors(Some(track), |t| {
        let group = t.group?;
        tracks.iter().find(|g| g.mixer_id == Some(group) && g.is_group())
    })
    .take(MOST_GROUPS)
    .flat_map(move |t| t.fx_chain.iter().enumerate().filter_map(move |(slot, fx)| shifter_move(t, slot, fx, at)))
}

/// How far `track`'s instrument moves every key it is played: the octave,
/// range or transpose switch of the instruments that have one, read by
/// the instrument's own decoding. Oscillator tunings are timbre, not a
/// move of the key, and a sample's pitch is the player's to set, so they
/// are left alone; a DX7 voice's own transpose lives in the cartridge,
/// not on the panel, and is not seen.
fn instrument_shift(track: &TrackState) -> i32 {
    use crate::state::InstrumentType;
    let params = track.synth_params.as_slice();
    match track.instrument_type {
        Some(InstrumentType::Odyssey) => phosphor_dsp::odyssey::key_shift(params),
        Some(InstrumentType::LittlePhatty) => phosphor_dsp::phatty::key_shift(params),
        Some(InstrumentType::Juno60) => phosphor_dsp::juno::key_shift(params),
        Some(InstrumentType::Juno106) => phosphor_dsp::juno::j106::key_shift(params),
        Some(InstrumentType::Teo5) => phosphor_dsp::teo5::key_shift(params),
        _ => 0,
    }
}

/// The offsets `track`'s notes are heard at, `at` that place in the song:
/// its instrument's own move, then every shifter after it.
#[must_use]
pub fn heard(tracks: &[TrackState], track: &TrackState, at: At) -> Heard {
    let start = Heard::AS_WRITTEN.then(instrument_shift(track), true);
    shifters(tracks, track, at).fold(start, |heard, (k, full)| heard.then(k, full))
}

/// How far a key pressed on `track` is heard from where it is, `at` that
/// place in the song: its instrument's move and the shifters at full mix
/// only, for a shifter mixed in part leaves the key's own pitch sounding,
/// and that is the pitch the player is matching.
#[must_use]
pub fn carried(tracks: &[TrackState], track: &TrackState, at: At) -> i32 {
    instrument_shift(track) + shifters(tracks, track, at).filter(|&(_, full)| full).map(|(k, _)| k).sum::<i32>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::InstrumentType;
    use phosphor_core::project::TrackKind;
    use phosphor_dsp::fx::pitch::{PARAM_CENTS, PARAM_SEMI};

    fn shifter(semi: f32, cents: f32, mix: f32, bypass: bool) -> FxInstance {
        let mut params = crate::fx::default_params(FxType::PitchShifter);
        params[PARAM_SEMI] = semi;
        params[PARAM_CENTS] = cents;
        params[PARAM_MIX] = mix;
        let mut fx = FxInstance::new(FxType::PitchShifter, params);
        fx.bypass = bypass;
        fx
    }

    fn track(chain: Vec<FxInstance>) -> TrackState {
        let mut t = TrackState::new("chords", 0, false, TrackKind::Instrument, Vec::new());
        t.instrument_type = Some(InstrumentType::Synth);
        t.fx_chain = chain;
        t
    }

    /// At the song's start, with nothing automated, a place in the song
    /// makes no difference: the tests below ask there.
    fn heard(tracks: &[TrackState], t: &TrackState) -> Heard {
        super::heard(tracks, t, At::default())
    }

    fn carried(tracks: &[TrackState], t: &TrackState) -> i32 {
        super::carried(tracks, t, At::default())
    }

    /// A lane on the shifter's semitones moves what is heard as the song
    /// plays it — up three, then down two from the second bar — and an LFO
    /// swings it around the lane, as the engine plays them.
    #[test]
    fn automation_and_an_lfo_move_what_is_heard() {
        use crate::envelope::{Lane, Param};
        use phosphor_core::modulation::{Lfo, Target};
        let a = 1u128 << 57;
        let mut t = track(vec![shifter(0.0, 0.0, 100.0, false)]);
        let target = Target::Effect { slot: 0, param: PARAM_SEMI };
        let mut lane = Lane::on(&t, Param::Control(target));
        let place = |st: f32| (st + 12.0) / 24.0;
        lane.write(0, place(3.0));
        lane.write(1919, place(3.0));
        lane.write(1920, place(-2.0));
        t.automation.add(lane);
        let at = |tick: i64| At { tick, seconds: 0.0 };
        assert_eq!(super::heard(&[], &t, at(100)).of(a), 1 << 60, "the lane's +3 was not heard");
        assert_eq!(super::heard(&[], &t, at(3000)).of(a), 1 << 55, "the lane's -2 was not heard");
        assert_eq!(super::carried(&[], &t, at(3000)), -2);
        // A square LFO a quarter of the travel deep, a bar a cycle: up six
        // semitones round the lane's +3 in the first half of the bar.
        let mut lfo = Lfo::new(target, 1);
        lfo.shape = phosphor_core::modulation::Shape::Square;
        t.lfos.add(lfo);
        let swung = super::heard(&[], &t, at(100)).of(a);
        assert_ne!(swung, 1 << 60, "the LFO did not move what is heard");
    }

    /// Up three at full mix moves every pitch; cents round to the nearest
    /// semitone; a bypassed or dry shifter moves nothing.
    #[test]
    fn a_shifter_moves_what_is_heard() {
        let a = 1u128 << 57;
        let t = track(vec![shifter(3.0, 0.0, 100.0, false)]);
        assert_eq!(heard(&[], &t).of(a), 1 << 60);
        assert_eq!(carried(&[], &t), 3);
        let t = track(vec![shifter(2.0, 60.0, 100.0, false)]);
        assert_eq!(heard(&[], &t).of(a), 1 << 60, "2 st 60 c is nearest 3");
        for t in [track(vec![shifter(3.0, 0.0, 100.0, true)]), track(vec![shifter(3.0, 0.0, 0.0, false)])] {
            assert_eq!(heard(&[], &t), Heard::AS_WRITTEN);
            assert_eq!(carried(&[], &t), 0);
        }
    }

    /// Mixed in part, the dry pitch sounds under the moved one; two
    /// shifters stack; a key's own pitch is the dry one.
    #[test]
    fn a_part_mix_sounds_both() {
        let a = 1u128 << 57;
        let t = track(vec![shifter(7.0, 0.0, 50.0, false), shifter(-12.0, 0.0, 100.0, false)]);
        assert_eq!(heard(&[], &t).of(a), 1 << 45 | 1 << 52);
        assert_eq!(carried(&[], &t), -12);
    }

    /// A group's shifter moves the tracks that play into it.
    #[test]
    fn a_group_moves_its_tracks() {
        let mut group = TrackState::new("keys", 1, false, TrackKind::Group, Vec::new());
        group.mixer_id = Some(9);
        group.fx_chain = vec![shifter(-2.0, 0.0, 100.0, false)];
        let mut t = track(Vec::new());
        t.group = Some(9);
        let tracks = vec![group];
        assert_eq!(carried(&tracks, &t), -2);
    }

    /// A Little Phatty with its octave switch down one plays every key an
    /// octave low: heard there, and carried there on the player's own
    /// track; its other knobs move nothing.
    #[test]
    fn an_instruments_octave_switch_moves_the_keys() {
        let mut t = track(Vec::new());
        t.instrument_type = Some(InstrumentType::LittlePhatty);
        t.synth_params = crate::preset::defaults(InstrumentType::LittlePhatty);
        assert_eq!(carried(&[], &t), 0, "the default octave moved the keys");
        t.synth_params[phosphor_dsp::phatty::P_OCTAVE] = 0.25;
        assert_eq!(carried(&[], &t), -12);
        assert_eq!(heard(&[], &t).of(1 << 60), 1 << 48);
    }

    #[test]
    fn moves_fall_off_the_ends() {
        assert_eq!(moved(1 << 127, 1), 0);
        assert_eq!(moved(1, -1), 0);
        assert_eq!(moved(5, 200), 0);
    }
}
