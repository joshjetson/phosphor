//! What the TEO-5 still runs with no voice sounding, shared by `process`
//! and by `rest`, and how it knows it has nothing left to play.
//!
//! A free voice is not run at all, so the voices stand still by
//! themselves. What turns regardless is the instrument's own half: LFO 1,
//! the mono noise and the mono pass of the matrix, which feed the effect
//! unit's knobs sample by sample, and the effect unit's sweeps, rotors and
//! wandering transports. A resting instrument runs exactly that half, one
//! sample at a time as `process` runs it, and nothing else.

use super::*;
use crate::filter::LET_GO;

/// The wander, loss and drive of one of the three transport delays.
pub(super) struct Transport {
    pub(super) span: f64,
    pub(super) rate: f64,
    pub(super) loss: f64,
    pub(super) drive: f64,
}

impl Transport {
    /// The bucket brigade or either tape, by the effect's kind.
    pub(super) fn of(kind: usize) -> Self {
        match kind {
            fx::BBD => Self { span: BBD_WOW, rate: BBD_WOW_HZ, loss: BBD_LOSS_HZ, drive: 1.0 },
            fx::TAPE1 => Self { span: TAPE_WOW, rate: TAPE_WOW_HZ, loss: TAPE_LOSS_HZ, drive: TAPE1_DRIVE },
            _ => Self { span: TAPE_WOW, rate: TAPE_WOW_HZ, loss: TAPE_LOSS_HZ, drive: TAPE2_DRIVE },
        }
    }
}

impl Svf {
    /// Whether the memory is empty: silence in is silence out.
    pub(super) fn is_silent(&self) -> bool {
        self.s1 == 0.0 && self.s2 == 0.0
    }

    /// After a sample of input `x`: a section fed silence whose memory has
    /// fallen under [`LET_GO`] is emptied, as the crate's own
    /// `filter::Svf::let_go` does, sample by sample.
    #[inline]
    pub(super) fn let_go(&mut self, x: f64) {
        if x == 0.0 && self.s1.abs() < LET_GO && self.s2.abs() < LET_GO {
            self.reset();
        }
    }
}

impl FxUnit {
    /// One frame into the long line, and the head moved on.
    #[inline]
    pub(super) fn put_delay(&mut self, left: f32, right: f32) {
        let frames = self.delay.len() / 2;
        self.delay[self.write * 2] = left;
        self.delay[self.write * 2 + 1] = right;
        self.write = (self.write + 1) % frames;
        self.delay_zeros.push(left == 0.0 && right == 0.0);
    }

    /// One frame into the short line, and the head moved on.
    #[inline]
    pub(super) fn put_short(&mut self, left: f32, right: f32) {
        let frames = self.short.len() / 2;
        self.short[self.short_write * 2] = left;
        self.short[self.short_write * 2 + 1] = right;
        self.short_write = (self.short_write + 1) % frames;
        self.short_zeros.push(left == 0.0 && right == 0.0);
    }

    /// One sample of the chorus's, the flanger's or the phaser's sweep.
    #[inline]
    pub(super) fn turn_sweep(&mut self, set: &FxSetting, sr: f64) {
        self.lfo_phase = (self.lfo_phase + set.time / sr).fract();
    }

    /// One sample of the ring modulator's carrier.
    #[inline]
    pub(super) fn turn_carrier(&mut self, set: &FxSetting, sr: f64) {
        self.carrier = (self.carrier + set.time / sr).fract();
    }

    /// One sample of the rotating speaker's horn and drum.
    #[inline]
    pub(super) fn turn_rotors(&mut self, set: &FxSetting, sr: f64) {
        let horn_hz = set.time;
        let drum_hz = horn_hz * ROTARY_DRUM_RATIO;
        self.horn = (self.horn + horn_hz / sr).fract();
        self.drum = (self.drum + drum_hz / sr).fract();
    }

    /// One sample of the lo-fi's own sample clock: whether it ticked.
    #[inline]
    pub(super) fn turn_hold(&mut self, set: &FxSetting, sr: f64) -> bool {
        self.hold_phase += set.time / sr;
        let ticked = self.hold_phase >= 1.0;
        if ticked {
            self.hold_phase -= self.hold_phase.floor();
        }
        ticked
    }

    /// After a sample of `input` into one side of the phaser: fed silence,
    /// with every stage and the feedback under [`LET_GO`], that side is
    /// emptied. A chain of all-passes round a feedback path can otherwise
    /// carry its last bits for as long as it likes.
    #[inline]
    pub(super) fn let_go_phaser(&mut self, channel: usize, input: f64) {
        if input == 0.0
            && self.feedback[channel].abs() < LET_GO
            && self.allpass[channel].iter().all(|s| s.abs() < LET_GO)
        {
            self.feedback[channel] = 0.0;
            self.allpass[channel] = [0.0; PHASER_STAGES];
        }
    }

    /// Whether the unit has nothing left to play, whatever it is set to:
    /// both lines silence and every filter, all-pass, crossover and hold
    /// empty, so silence in is silence out. Asked of every algorithm's
    /// state at once, so a knob or the matrix moving the algorithm while
    /// the instrument rests finds nothing waiting in the one it moves to.
    pub(super) fn is_silent(&self) -> bool {
        self.delay_zeros.covers(self.delay.len() / 2)
            && self.short_zeros.covers(self.short.len() / 2)
            && self.loop_lp == [0.0; 2]
            && self.feedback == [0.0; 2]
            && self.allpass.iter().flatten().all(|&s| s == 0.0)
            && self.hp.iter().all(Svf::is_silent)
            && self.crossover == [0.0; 2]
            && self.hold == [0.0; 2]
    }

    /// One sample of silence while [`Self::is_silent`], as
    /// [`Self::process`] runs it at `set`: whatever the algorithm turns
    /// turns, and its line's head moves on, and nothing else changes.
    #[inline]
    pub(super) fn idle(&mut self, set: &FxSetting, sr: f64) {
        let long = self.delay.len() >= 16;
        let short = self.short.len() >= 16;
        match set.kind {
            fx::DELAY if long => self.write = (self.write + 1) % (self.delay.len() / 2),
            fx::BBD | fx::TAPE1 | fx::TAPE2 if long => {
                self.wander(Transport::of(set.kind).rate, sr);
                self.write = (self.write + 1) % (self.delay.len() / 2);
            }
            fx::CHORUS | fx::FLANGER if short => {
                self.turn_sweep(set, sr);
                self.short_write = (self.short_write + 1) % (self.short.len() / 2);
            }
            fx::PHASER => self.turn_sweep(set, sr),
            fx::RING => self.turn_carrier(set, sr),
            fx::ROTARY if short => {
                self.turn_rotors(set, sr);
                self.short_write = (self.short_write + 1) % (self.short.len() / 2);
            }
            fx::LOFI if short => {
                self.wander(LOFI_WOW_HZ, sr);
                self.short_write = (self.short_write + 1) % (self.short.len() / 2);
                // A silent line holds silence, which the hold already has.
                self.turn_hold(set, sr);
            }
            _ => {}
        }
    }
}

impl Teo5 {
    /// The block's envelope times for every voice, with the vintage knob
    /// as the matrix last left it: the vintage this block runs at.
    pub(super) fn begin_block(&mut self, panel: &Panel) -> f64 {
        let vintage = (panel.vintage + self.global[gtgt::VINTAGE]).clamp(0.0, 1.0);
        for voice in &mut self.voices {
            voice.begin_block(panel, vintage);
        }
        vintage
    }

    /// One sample of LFO 1 and the matrix's mono pass: LFO 1's answer.
    ///
    /// Eight of the sixty-five destinations belong to the instrument rather
    /// than to a voice. A poly source feeding one of them has to come from
    /// somewhere, and it comes from the voice that started most recently —
    /// the note under the player's hand.
    #[inline]
    pub(super) fn mono_pass(&mut self, panel: &Panel, sr: f64) -> f64 {
        // LFO 1, the global one. Its rate modulation is the previous
        // sample's for the same reason LFO 2's is: it is one of the
        // matrix's own sources.
        let lfo1_hz = if self.global[gtgt::LFO1_FREQ] == 0.0 {
            panel.lfo1.hz
        } else {
            (panel.lfo1.hz * (self.global[gtgt::LFO1_FREQ] * LFO_MOD_OCTAVES).exp2()).clamp(0.001, sr * 0.45)
        };
        let lfo1 = self.lfo1.tick(lfo1_hz, sr, panel.lfo1.shape, panel.lfo1.slew);

        let lead = &self.voices[self.lead];
        let (lead_lfo2_amt, lead_env1_amt) = (lead.targets[tgt::LFO2_AMT], lead.targets[tgt::ENV1_AMT]);
        let mono = SourceSet {
            osc2: lead.osc2_last,
            noise: self.mono_noise.tick(),
            lfo1,
            lfo2: lead.lfo2_last,
            env1: lead.env1.level,
            env2: lead.env2.level,
            spread: lead.spread,
            bend: self.bend,
            wheel: self.wheel,
            pressure: self.pressure,
            breath: self.breath,
            foot: self.foot,
            expression: self.expression,
            velocity: f64::from(lead.velocity) / 127.0,
            note: lead.base_note / 127.0,
            filter_out: lead.filter_last,
            random: lead.random,
            audio_out: lead.audio_last,
        };
        let routing = &panel.routing;
        let mut extra = [0.0f64; MAX_EXTRA];
        extra[EXTRA_LFO1] = self.global[gtgt::LFO1_AMT];
        extra[EXTRA_LFO2] = lead_lfo2_amt;
        extra[EXTRA_ENV1] = lead_env1_amt;
        run_amounts(&routing.amounts[..routing.amount_len], &mono, &mut extra);
        self.global = [0.0; gtgt::COUNT];
        run_routes(&routing.global[..routing.global_len], &mono, &extra, &mut self.global);
        self.mono_sources = mono;
        lfo1
    }

    /// The effect unit's setting for the block, and the ring modulator's
    /// tracking of the last note played, which it is worked out with.
    pub(super) fn block_fx(&self, panel: &Panel) -> (FxSetting, f64) {
        let ring_track = raw::note_hz(self.last_note) / raw::note_hz(RING_TRACK_NOTE);
        (fx_setting(&panel.fx_raw, 0.0, 0.0, 0.0, ring_track), ring_track)
    }

    /// The effect unit's setting this sample: the block's own, unless the
    /// mono pass has the matrix moving one of its three knobs.
    #[inline]
    pub(super) fn fx_now(&self, panel: &Panel, base: &FxSetting, ring_track: f64) -> FxSetting {
        let [mix, time, misc] = [gtgt::FX_MIX, gtgt::FX_TIME, gtgt::FX_MISC].map(|t| self.global[t]);
        if mix == 0.0 && time == 0.0 && misc == 0.0 {
            *base
        } else {
            fx_setting(&panel.fx_raw, mix, time, misc, ring_track)
        }
    }

    /// Every voice free, and nothing left in the overdrive's blockers, the
    /// effect unit or the output coupling.
    pub(super) fn resting(&self) -> bool {
        self.voices.iter().all(Voice::is_free)
            && self.dc_left.is_silent()
            && self.dc_right.is_silent()
            && self.fx.is_silent()
            && self.coupling.is_silent()
    }

    /// `frames` samples of the instrument's own half, as `process` runs
    /// them: the block's envelope times, then the mono pass and the effect
    /// unit's turning, sample by sample.
    pub(super) fn rest_frames(&mut self, frames: usize) {
        let sr = self.sample_rate;
        let panel = Panel::read(&self.params, sr);
        self.begin_block(&panel);
        let (base_fx, ring_track) = self.block_fx(&panel);
        for _ in 0..frames {
            self.mono_pass(&panel, sr);
            if panel.fx_on {
                let setting = self.fx_now(&panel, &base_fx, ring_track);
                self.fx.idle(&setting, sr);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest_check::{frames, note, rests_alike, Step, MAX_BLOCK};

    const SR: f64 = 48_000.0;

    /// The first program with a quick release and the effect unit on at
    /// `kind`, its feedback down so a delay's tail is short.
    fn started(kind: usize) -> Teo5 {
        let mut synth = Teo5::new();
        synth.init(SR, MAX_BLOCK);
        for (index, value) in [
            (P_E1_RELEASE, 0.0),
            (P_E2_RELEASE, 0.0),
            (P_FX_ON, knob_for(1, 2)),
            (P_FX_TYPE, knob_for(kind, FX_TYPES.len())),
            (P_FX_TIME, 0.1),
            (P_FX_MISC, 0.0),
        ] {
            synth.set_parameter(index, value);
        }
        synth
    }

    /// Every one of the effect unit's algorithms rests once its tail is
    /// gone, and sounds the same to the bit for it — its sweeps, rotors and
    /// wandering transports turning on in the silence, and a knob turned
    /// while it rests.
    #[test]
    fn every_effect_rests_and_sounds_the_same() {
        let chord = |on: bool, at: u32| [48u8, 55, 64].iter().map(|&n| note(on, n, at)).collect::<Vec<_>>();
        let faster = |p: &mut dyn Plugin| p.set_parameter(P_FX_TIME, 0.6);
        for (kind, name) in FX_TYPES.iter().enumerate() {
            let rested = rests_alike(
                &mut started(kind),
                &mut started(kind),
                &[
                    Step::Play(frames(0.2, SR), chord(true, 7)),
                    Step::Play(frames(1.5, SR), chord(false, 0)),
                    Step::Touch(&faster),
                    Step::Play(frames(0.3, SR), vec![]),
                    Step::Play(frames(0.2, SR), chord(true, 33)),
                ],
            );
            assert!(rested > 0, "{name} never rested");
        }
    }
}
