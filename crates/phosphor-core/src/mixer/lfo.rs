//! The LFO stage: once a block, before any instrument plays, each LFO on a
//! track puts its control where the LFO says it is.
//!
//! An instrument's control or an effect's goes through the same door a knob
//! turned on the screen does — `modulate_parameter`, which for everything
//! built in *is* `set_parameter`. An effect's is moved at the block's first
//! tick: every built-in effect glides its own controls, and a plugin is
//! told once a block. An instrument's is moved every [`LFO_STEP`] frames,
//! the instrument played a step at a time between the moves: once a block
//! was measured, and at 512 frames a 1/32 wobble at 180 is four stairs a
//! cycle — the difference from a smooth sweep was as loud as the sound
//! itself — while a step this short keeps an export, played in big blocks,
//! the same as playback in small ones. The strip's own controls, the
//! fader, the pan and the sends, are gains this side multiplies by, so they
//! are worked out at both ends of the block and ramped across it by the
//! mix: a wobbling pan has no steps in it.
//!
//! **The player's setting is never overwritten.** Each LFO carries the
//! value the player set — its base — and swings around it. A command that
//! sets the control while an LFO is on it moves the base (a scan of eight,
//! per command, never per sample); and when an LFO is muted, taken away or
//! moved to another control, its control is put back at the base once. The
//! fader's base is not carried at all: the fader is read from the track's
//! handle every block, where the screen writes it.
//!
//! Bounded and allocation free: eight slots made with the track, a few
//! multiplications and a sine or two per LFO per block.

use super::*;
use crate::modulation::{ChainEdit, LfoSpec, Target, When, MAX_LFOS};

/// How many frames an instrument plays between two moves of an LFO on
/// one of its controls: two thirds of a millisecond, thirty-odd moves in
/// the fastest synced cycle at a brisk tempo.
pub(super) const LFO_STEP: usize = 32;

/// A track's LFOs, and what they do to its strip this block.
#[derive(Default)]
pub(super) struct TrackLfos {
    slots: [Option<LfoSpec>; MAX_LFOS],
    /// Whether any slot holds one, so a track with none — most of them —
    /// costs one test a block.
    any: bool,
    /// Where this block runs from and to, while an LFO is moving one of
    /// the instrument's controls: the instrument is then played a step at
    /// a time. See [`AudioTrack::play_stepped`].
    instrument: Option<LfoClock>,
    /// The fader, the pan and the sends at the start and the end of this
    /// block, where an LFO moves them; the mix ramps between the two.
    pub(super) volume: Option<[f32; 2]>,
    pub(super) pan: Option<[f32; 2]>,
    pub(super) send: [Option<[f32; 2]>; 2],
}

/// Where the song is at both ends of a block, as the LFOs read it.
#[derive(Debug, Clone, Copy)]
pub(super) struct LfoClock {
    pub start: When,
    pub end: When,
}

impl LfoClock {
    /// The moment `fraction` of the way through the block.
    pub(super) fn at(&self, fraction: f64) -> When {
        let lerp = |a: f64, b: f64| a + (b - a) * fraction;
        match (self.start, self.end) {
            (When::Song { tick: t0, seconds: s0 }, When::Song { tick: t1, seconds: s1 }) => {
                When::Song { tick: lerp(t0, t1), seconds: lerp(s0, s1) }
            }
            (When::Free { seconds: s0, bpm }, When::Free { seconds: s1, .. }) => When::Free { seconds: lerp(s0, s1), bpm },
            (start, _) => start,
        }
    }

    /// The block from `tick` — to the fraction, so one block's end is the
    /// next one's start — `frames` long at `ticks_per_sample`, while the
    /// song plays; or, stopped, from `free_frames` into the engine's own
    /// count at `bpm`.
    pub(super) fn of(
        playing: bool,
        (tick, ticks_per_sample, bpm): (f64, f64, f64),
        map: &TempoMap,
        (frames, free_frames, sample_rate): (usize, u64, u32),
    ) -> Self {
        let rate = f64::from(sample_rate.max(1));
        let length = frames as f64 / rate;
        if !playing {
            let seconds = free_frames as f64 / rate;
            return Self {
                start: When::Free { seconds, bpm },
                end: When::Free { seconds: seconds + length, bpm },
            };
        }
        // A song of one tempo plays at the transport's, which the map need
        // not know yet — see `Mixer::block_tempo`.
        let seconds_per_tick = 60.0 / (bpm.max(1.0) * Transport::PPQ as f64);
        let seconds = if map.is_constant() {
            tick * seconds_per_tick
        } else {
            map.seconds_at(tick as i64) + tick.fract() * seconds_per_tick
        };
        Self {
            start: When::Song { tick, seconds },
            end: When::Song { tick: tick + frames as f64 * ticks_per_sample, seconds: seconds + length },
        }
    }
}

impl AudioTrack {
    /// Put LFO `slot` in place — or take it away with `None` — and bring a
    /// control the change lets go of back to its knob.
    pub(super) fn set_lfo(&mut self, slot: usize, spec: Option<LfoSpec>) {
        let Some(place) = self.lfos.slots.get_mut(slot) else { return };
        let old = std::mem::replace(place, spec);
        self.lfos.any = self.lfos.slots.iter().any(Option::is_some);
        if let Some(old) = old.filter(|old| spec.is_none_or(|new| new.lfo.target != old.lfo.target)) {
            self.write_base(&old);
        }
        // Arriving muted puts the control at its knob too: a plugin rebuilt
        // from a state saved mid-swing holds wherever the swing was.
        if let Some(new) = spec.filter(|s| s.lfo.muted) {
            self.write_base(&new);
        }
        if let Some(handle_slot) = self.handle.lfo.get(slot) {
            let shown = spec.map_or(0.0, |s| s.taper.position(s.base));
            handle_slot.store(shown.to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The control an LFO is on, put back where the player set it.
    fn write_base(&mut self, spec: &LfoSpec) {
        match spec.lfo.target {
            Target::Instrument(param) => {
                if let Some(instrument) = self.instrument.as_mut() {
                    instrument.modulate_parameter(param, spec.base);
                }
            }
            Target::Effect { slot, param } => self.chain.modulate_parameter(slot, param, spec.base),
            // Worked out afresh every block from the strip's own setting.
            Target::Volume | Target::Pan | Target::Send(_) => {}
        }
    }

    /// The player set `target` to `value`: an LFO on it swings around the
    /// new setting from the next block on.
    pub(super) fn rebase_lfos(&mut self, target: Target, value: f32) {
        if !self.lfos.any {
            return;
        }
        for spec in self.lfos.slots.iter_mut().flatten().filter(|s| s.lfo.target == target) {
            spec.base = value;
        }
    }

    /// The inserts changed order: an LFO on one of them follows its effect,
    /// and one whose effect has gone goes with it.
    pub(super) fn follow_chain(&mut self, edit: ChainEdit) {
        if !self.lfos.any {
            return;
        }
        for place in &mut self.lfos.slots {
            *place = place.and_then(|mut spec| {
                spec.lfo.target = spec.lfo.target.after(edit)?;
                Some(spec)
            });
        }
        self.lfos.any = self.lfos.slots.iter().any(Option::is_some);
    }

    /// This block's LFOs: every control moved to where its LFO is, and the
    /// strip's moving values left for the mix.
    pub(super) fn run_lfos(&mut self, clock: &LfoClock) {
        let lfos = &mut self.lfos;
        lfos.volume = None;
        lfos.pan = None;
        lfos.send = [None; 2];
        lfos.instrument = None;
        if !lfos.any {
            return;
        }
        // A frozen track's instrument and inserts do not play; its strip
        // still does.
        let frozen = self.frozen.is_some();
        for index in 0..MAX_LFOS {
            let Some(spec) = self.lfos.slots[index] else { continue };
            if spec.lfo.muted {
                continue;
            }
            let ends = |base: f32| [spec.value_at(base, clock.start), spec.value_at(base, clock.end)];
            let shown = match spec.lfo.target {
                Target::Instrument(_) | Target::Effect { .. } if frozen => continue,
                // Moved as the instrument plays, a step at a time.
                Target::Instrument(_) => {
                    self.lfos.instrument = Some(*clock);
                    spec.position_at(spec.base, clock.start)
                }
                Target::Effect { slot, param } => {
                    let position = spec.position_at(spec.base, clock.start);
                    self.chain.modulate_parameter(slot, param, spec.taper.value(position));
                    position
                }
                Target::Volume => {
                    let base = self.handle.config.get_volume();
                    self.lfos.volume = Some(ends(base));
                    spec.position_at(base, clock.start)
                }
                Target::Pan => {
                    self.lfos.pan = Some(ends(self.pan));
                    spec.position_at(self.pan, clock.start)
                }
                Target::Send(send) => {
                    let base = self.send[send_index(send)];
                    self.lfos.send[send_index(send)] = Some(ends(base));
                    spec.position_at(base, clock.start)
                }
            };
            self.handle.lfo[index].store(shown.to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
impl AudioTrack {
    /// What LFO `slot` is on, for a test to follow it along the chain.
    pub(super) fn lfo_target(&self, slot: usize) -> Option<Target> {
        self.lfos.slots[slot].map(|spec| spec.lfo.target)
    }
}

impl TrackLfos {
    /// Whether the instrument is played a step at a time this block.
    pub(super) fn steps_instrument(&self) -> bool {
        self.instrument.is_some()
    }
}

impl AudioTrack {
    /// The instrument, played [`LFO_STEP`] frames at a time with its LFOs'
    /// controls moved before each step: the notes of each step told from
    /// the step's own start, and the song moved on to where it begins.
    pub(super) fn play_stepped(&mut self, frames: usize, context: &FxContext<'_>) {
        let (Some(instrument), Some(clock)) = (self.instrument.as_mut(), self.lfos.instrument) else { return };
        let seconds_per_frame = 1.0 / f64::from(context.sample_rate.max(1.0));
        let mut at = 0;
        let mut next_event = 0;
        while at < frames {
            let end = (at + LFO_STEP).min(frames);
            let when = clock.at(at as f64 / frames as f64);
            for spec in self.lfos.slots.iter().flatten().filter(|spec| !spec.lfo.muted) {
                if let Target::Instrument(param) = spec.lfo.target {
                    instrument.modulate_parameter(param, spec.value_at(spec.base, when));
                }
            }
            // The queue is sorted by offset and nothing reads it after the
            // instrument, so each step's run of it is shifted in place.
            let step_events = if end == frames {
                self.plugin_events.len() - next_event
            } else {
                self.plugin_events[next_event..].iter().take_while(|e| (e.sample_offset as usize) < end).count()
            };
            let events = &mut self.plugin_events[next_event..next_event + step_events];
            for event in events.iter_mut() {
                event.sample_offset = event.sample_offset.saturating_sub(at as u32);
            }
            next_event += step_events;
            instrument.transport(&context.transport.ahead(at as f64 * seconds_per_frame));
            let mut outs: [&mut [f32]; 2] = [&mut self.buf_l[at..end], &mut self.buf_r[at..end]];
            instrument.process(&[], &mut outs, events);
            at = end;
        }
    }
}

/// A send's place in a track's pair of levels.
pub(super) fn send_index(send: SendSlot) -> usize {
    match send {
        SendSlot::A => 0,
        SendSlot::B => 1,
    }
}

impl Mixer {
    /// An insert edit on a track's chain, followed by the LFOs on it.
    pub(super) fn follow_chain(&mut self, target: FxTarget, edit: ChainEdit) {
        if let FxTarget::Track(id) = target {
            if let Some(track) = self.tracks.iter_mut().find(|t| t.id == id) {
                track.follow_chain(edit);
            }
        }
    }
}
