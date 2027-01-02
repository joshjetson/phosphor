//! The LFO stage: each LFO on a track puts its control where the LFO says
//! it is, on a grid of [`LFO_STEP`] frames.
//!
//! An instrument's control or an effect's goes through the same door a knob
//! turned on the screen does — `modulate_parameter`, which for everything
//! built in *is* `set_parameter` — and the instrument, or the insert chain,
//! is played a step at a time between the moves. Once a block was measured
//! first, and at 512 frames a 1/32 wobble at 180 is four stairs a cycle —
//! the difference from a smooth sweep was as loud as the sound itself. A
//! step this short, counted from the block's start, also lands on the same
//! frames whatever the block size, so an export played in big blocks moves
//! every control as playback in small ones did. The strip's own controls,
//! the fader, the pan and the sends, are gains the mix multiplies by: they
//! are worked out on the same grid and ramped between its points, so a
//! wobbling pan has no steps in it.
//!
//! **The player's setting is never overwritten.** Each LFO carries the
//! value the player set — its base — and swings around it. A command that
//! sets the control while an LFO is on it moves the base (a scan of eight,
//! per command, never per sample); and when an LFO is muted, taken away or
//! moved to another control, its control is put back at the base once. The
//! fader's base is not carried at all: the fader is read from the track's
//! handle every block, where the screen writes it.
//!
//! Bounded and allocation free: eight slots made with the track, and a
//! sine or two per LFO per step.

use super::envelopes::{Door, TrackEnvelopes};
use super::*;
use crate::fx::{FxChain, FxScratch};
use crate::modulation::{ChainEdit, LfoSpec, Target, When, MAX_LFOS};

/// How many frames pass between two moves of a control an LFO is on: two
/// thirds of a millisecond, thirty-odd moves in the fastest synced cycle
/// at a brisk tempo. Renders and the usual device block sizes are
/// multiples of it, so the moves land on the same frames in all of them;
/// an odd-sized device block (441 frames, say) restarts the grid each
/// block and moves a few frames off, too little to hear.
pub(super) const LFO_STEP: usize = 32;

/// A block cut into LFO steps, as (first frame, frame after the last).
pub(super) fn steps(frames: usize) -> impl Iterator<Item = (usize, usize)> {
    pieces(frames, LFO_STEP)
}

/// A block cut into pieces `length` frames long, the last one shorter.
pub(super) fn pieces(frames: usize, length: usize) -> impl Iterator<Item = (usize, usize)> {
    let length = length.max(1);
    (0..frames).step_by(length).map(move |at| (at, (at + length).min(frames)))
}

/// A track's LFOs, and what they do this block.
#[derive(Default)]
pub(super) struct TrackLfos {
    slots: [Option<LfoSpec>; MAX_LFOS],
    /// Whether any slot holds one, so a track with none — most of them —
    /// costs one test a block.
    any: bool,
    /// This block's clock, while an LFO plays.
    clock: Option<LfoClock>,
    /// What an LFO moves this block: the instrument's controls (played a
    /// step at a time, [`AudioTrack::play_stepped`]), an effect's (the
    /// chain run a step at a time, [`TrackLfos::run_chain`]), or the strip
    /// (ramped on the step grid by the mix, [`TrackLfos::strip_gains`]).
    instrument: bool,
    effects: bool,
    strip: bool,
    /// Whether an LFO moved the strip last block: the block after the last
    /// LFO on it lets go still ramps, back to the settings.
    strip_was: bool,
    /// The strip's gains where the last block ended, and whether this block
    /// starts somewhere else — the song just started or stopped, jumped or
    /// went round the loop, or an LFO came onto the strip or left it. While
    /// an LFO is or was on the strip, the first step then ramps from where
    /// the gains were rather than jumping: a fader leaping to another place
    /// in its cycle is a click.
    last: Option<StripGains>,
    last_end: Option<When>,
    jumped: bool,
}

/// What the strip multiplies by at one point of the block: the fader and
/// the pan as a pair of gains, and the sends, one a return slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct StripGains {
    pub left: f32,
    pub right: f32,
    pub send: [f32; MAX_RETURNS],
    /// The fader and the pan the gains were made from, with the lanes and
    /// LFOs on them: what an external synth's CC 7 and CC 10 follow (see
    /// [`super::midi_out`]).
    pub volume: f32,
    pub pan: f32,
    /// 1 while the strip sounds, 0 while a mute lane silences it: what a
    /// send the instrument makes itself is gated by before the fader (see
    /// `mix`).
    pub open: f32,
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
    /// count at `bpm`. `clock` is the song's, as audio clips read it — its
    /// one tempo, its map, or the tempos a followed MIDI clock set.
    pub(super) fn of(
        playing: bool,
        (tick, ticks_per_sample, bpm): (f64, f64, f64),
        clock: audio_clips::Clock<'_>,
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
        let seconds = match clock {
            audio_clips::Clock::Steady(_) => tick * seconds_per_tick,
            _ => clock.seconds(tick as i64) + tick.fract() * seconds_per_tick,
        };
        Self {
            start: When::Song { tick, seconds },
            end: When::Song { tick: tick + frames as f64 * ticks_per_sample, seconds: seconds + length },
        }
    }
}

/// Whether a block starting at `start` follows on from one that ended at
/// `end`: the same clock, within a tick or a microsecond.
fn follows_on(end: When, start: When) -> bool {
    match (end, start) {
        (When::Song { tick: a, .. }, When::Song { tick: b, .. }) => (a - b).abs() <= 1.0,
        (When::Free { seconds: a, .. }, When::Free { seconds: b, .. }) => (a - b).abs() <= 1e-6,
        _ => false,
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
            let shown = spec.map_or(f32::NAN, |s| s.taper.position(s.base));
            handle_slot.store(shown.to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
        // A lane on the control the LFO left or arrived on sets it again:
        // the base just written is the player's, and the lane is the song's.
        for target in [old, spec].into_iter().flatten().map(|s| s.lfo.target) {
            self.touch_envelope(target, None);
        }
        self.relink_envelopes();
    }

    /// The instrument was replaced: an LFO on one of the old instrument's
    /// controls is let go without a word to the new one — the old setting
    /// belongs to another instrument's control, and writing it would turn
    /// a knob of the new one. The front end tells the engine again what is
    /// on the new instrument's controls (see `phosphor_app::lfo`).
    pub(super) fn forget_instrument_lfos(&mut self) {
        for place in &mut self.lfos.slots {
            if place.is_some_and(|spec| matches!(spec.lfo.target, Target::Instrument(_))) {
                *place = None;
            }
        }
        self.lfos.any = self.lfos.slots.iter().any(Option::is_some);
        self.forget_instrument_envelopes();
        self.relink_envelopes();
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
        self.follow_chain_envelopes(edit);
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
        self.relink_envelopes();
    }

    /// This block's LFOs: what each one moves, and where it has its control
    /// at the block's start, for the screen. The moves themselves happen as
    /// the block is played (see the module's header).
    pub(super) fn run_lfos(&mut self, clock: &LfoClock) {
        let lfos = &mut self.lfos;
        lfos.instrument = false;
        lfos.effects = false;
        lfos.strip_was = std::mem::take(&mut lfos.strip);
        lfos.jumped = lfos.last_end.is_none_or(|end| !follows_on(end, clock.start));
        lfos.last_end = Some(clock.end);
        lfos.clock = Some(*clock);
        if !lfos.any {
            lfos.jumped |= lfos.strip_was;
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
            let shown = match spec.lfo.target {
                // Not moving: the marker sits on the setting.
                Target::Instrument(_) | Target::Effect { .. } if frozen => spec.taper.position(spec.base),
                Target::Instrument(_) => {
                    self.lfos.instrument = true;
                    spec.position_at(spec.base, clock.start)
                }
                Target::Effect { .. } => {
                    self.lfos.effects = true;
                    spec.position_at(spec.base, clock.start)
                }
                Target::Volume => {
                    self.lfos.strip = true;
                    spec.position_at(self.handle.config.get_volume(), clock.start)
                }
                Target::Pan => {
                    self.lfos.strip = true;
                    spec.position_at(self.pan, clock.start)
                }
                Target::Send(send) => {
                    self.lfos.strip = true;
                    spec.position_at(self.send[send.index()], clock.start)
                }
            };
            self.handle.lfo[index].store(shown.to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
        self.lfos.jumped |= self.lfos.strip != self.lfos.strip_was;
    }
}

impl TrackLfos {
    /// The eight places, held or not: what the automation stage links its
    /// lanes with.
    pub(super) fn slots(&self) -> &[Option<LfoSpec>; MAX_LFOS] {
        &self.slots
    }

    /// The strip ramps from where it was this block: the automation stage
    /// saw its lanes come or go, or the song land somewhere new under them.
    pub(super) fn mark_jumped(&mut self) {
        self.jumped = true;
    }

    /// Every LFO that is not muted and swings around its own base — not
    /// one on a control a lane carries, which the lane swings (see
    /// [`super::envelopes`]).
    fn playing<'a>(&'a self, env: &'a TrackEnvelopes) -> impl Iterator<Item = &'a LfoSpec> {
        self.slots
            .iter()
            .enumerate()
            .filter(|(slot, _)| !env.carries_lfo(*slot))
            .filter_map(|(_, spec)| spec.as_ref())
            .filter(|spec| !spec.lfo.muted)
    }

    /// The insert chain over `work`, a step at a time with the lanes and
    /// the LFOs on its effects moved before each step, while one moves
    /// them; else the whole block.
    pub(super) fn run_chain(
        &self,
        (chain, env): (&mut FxChain, &mut TrackEnvelopes),
        (work_l, work_r): (&mut [f32], &mut [f32]),
        scratch: &mut FxScratch,
        keys: &ChainKeys<'_>,
        context: &FxContext<'_>,
    ) {
        let Some(clock) = self.clock.filter(|_| self.effects || env.steps_effects()) else {
            return chain.process_keyed(work_l, work_r, context, keys, scratch);
        };
        let frames = work_l.len();
        let seconds_per_frame = 1.0 / f64::from(context.sample_rate.max(1.0));
        for (at, end) in steps(frames) {
            let fraction = at as f64 / frames as f64;
            let when = clock.at(fraction);
            env.set_lanes(Door::Chain(chain), &self.slots, fraction, Some(when));
            for spec in self.playing(env) {
                if let Target::Effect { slot, param } = spec.lfo.target {
                    chain.modulate_parameter(slot, param, spec.value_at(spec.base, when));
                }
            }
            // Each step where it stands in the song: its time, its tick and
            // its place among the block's notes.
            let ctx = FxContext {
                transport: context.transport.ahead(at as f64 * seconds_per_frame),
                tick: if context.playing { context.tick + (at as f64 * context.ticks_per_sample).floor() as i64 } else { context.tick },
                notes: context.notes.ahead(at),
                ..*context
            };
            let step_keys = crate::fx::key_window(keys, at, end);
            chain.process_keyed(&mut work_l[at..end], &mut work_r[at..end], &ctx, &step_keys, scratch);
        }
    }

    /// Whether the mix ramps this strip on the step grid this block: an
    /// LFO or a lane moves it, or moved it last block and has let go.
    pub(super) fn ramps_strip(&self, env: &TrackEnvelopes) -> bool {
        self.strip || self.strip_was || env.ramps_strip()
    }

    /// Whether the instrument is played a step at a time this block: an
    /// LFO moves one of its controls, or the song moves a lane on one.
    pub(super) fn steps_instrument(&self, env: &TrackEnvelopes) -> bool {
        self.instrument || env.steps_instrument()
    }

    /// The strip's gains at frame `at` of `frames`, from its settings —
    /// `volume` the fader, its strip heard — the lanes on them, and the
    /// LFOs swinging around those. A mute lane that has the track muted
    /// silences the fader and every send.
    pub(super) fn strip_gains(
        &self,
        env: &mut TrackEnvelopes,
        (volume, pan, send): (f32, f32, [f32; MAX_RETURNS]),
        at: usize,
        frames: usize,
    ) -> StripGains {
        let lanes = env.strip_at(at, frames);
        let volume = lanes.volume.unwrap_or(volume);
        let pan = lanes.pan.unwrap_or(pan);
        let send = std::array::from_fn(|slot| lanes.send[slot].unwrap_or(send[slot]));
        let mut now = (volume, pan, send);
        if let Some(clock) = self.clock.filter(|_| self.strip) {
            let when = clock.at(at as f64 / frames.max(1) as f64);
            // Around the setting, or the lane's value where a lane carries
            // the control: either is already in `volume`, `pan`, `send`.
            for spec in self.slots.iter().flatten().filter(|spec| !spec.lfo.muted) {
                match spec.lfo.target {
                    // A silenced strip stays silent whatever its LFO says.
                    Target::Volume if volume != 0.0 => now.0 = spec.value_at(volume, when),
                    Target::Pan => now.1 = spec.value_at(pan, when),
                    Target::Send(slot) => now.2[slot.index()] = spec.value_at(send[slot.index()], when),
                    _ => {}
                }
            }
        }
        if lanes.muted {
            now.0 = 0.0;
            now.2 = [0.0; MAX_RETURNS];
        }
        let (left, right) = pan_gains(now.1);
        let open = if lanes.muted { 0.0 } else { 1.0 };
        StripGains { left: now.0 * left, right: now.0 * right, send: now.2, volume: now.0, pan: now.1, open }
    }

    /// Where the last block left the strip's gains — `None` before the
    /// first.
    pub(super) fn last_gains(&self) -> Option<StripGains> {
        self.last
    }

    /// Where the first step ramps from: `start`, unless the block starts
    /// somewhere the last one did not end, and then where the gains were.
    pub(super) fn ramp_from(&self, env: &TrackEnvelopes, start: StripGains) -> StripGains {
        match self.last {
            Some(last) if self.jumped && self.ramps_strip(env) => last,
            _ => start,
        }
    }

    /// Where this block left the strip's gains, for the next one.
    pub(super) fn ended(&mut self, gains: StripGains) {
        self.last = Some(gains);
    }
}

#[cfg(test)]
impl AudioTrack {
    /// What LFO `slot` is on, for a test to follow it along the chain.
    pub(super) fn lfo_target(&self, slot: usize) -> Option<Target> {
        self.lfos.slots[slot].map(|spec| spec.lfo.target)
    }
}

impl AudioTrack {
    /// The instrument, played [`LFO_STEP`] frames at a time with its LFOs'
    /// controls moved before each step: the notes of each step told from
    /// the step's own start, and the song moved on to where it begins.
    pub(super) fn play_stepped(&mut self, frames: usize, context: &FxContext<'_>) {
        let (Some(instrument), Some(clock)) = (self.instrument.as_mut(), self.lfos.clock) else { return };
        let seconds_per_frame = 1.0 / f64::from(context.sample_rate.max(1.0));
        let mut next_event = 0;
        // Its pads beside its mix only while a track keys off one, each
        // piece of the block landing where it is in the taps — which
        // arrive begun (`pad_keys`).
        let mut taps = self.pad_taps.as_deref_mut().filter(|taps| !taps.is_empty());
        for (at, end) in steps(frames) {
            let fraction = at as f64 / frames as f64;
            let when = clock.at(fraction);
            self.env.set_lanes(Door::Instrument(&mut **instrument), self.lfos.slots(), fraction, Some(when));
            for spec in self.lfos.playing(&self.env) {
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
            if let Some(taps) = taps.as_deref_mut() {
                taps.seek(at);
            }
            let taps = taps.as_deref_mut();
            crate::rest::play_instrument(instrument.as_mut(), &mut outs, events, taps);
        }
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
