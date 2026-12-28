//! The automation stage: each lane on a track puts its control where the
//! lane says the song has it, on the LFO stage's grid of
//! [`lfo::LFO_STEP`] frames and through the same doors.
//!
//! An instrument's control is set while the instrument is played a step at
//! a time (`AudioTrack::play_stepped`), an effect's while the chain is run a
//! step at a time (`TrackLfos::run_chain`), and the strip's fader, pan,
//! sends and mute are worked out on the step grid and ramped between its
//! points by the mix (`TrackLfos::strip_gains`) — so a fader ride has no
//! stairs in it and a mute lane switching is a ramp over one step, not a
//! click. A control's value goes in through `set_parameter`: automation is
//! the setting, where an LFO is a swing around it, and an LFO on an
//! automated control swings around the lane's value.
//!
//! **Where it is comes from the song.** A lane is read at the song's tick,
//! so playback, an export and a freeze move every control alike; with the
//! song stopped it is read at the playhead once a block, so a control
//! follows the playhead when it is moved, as Ableton's does. A block that
//! goes round the loop reads on past the loop's end for the rest of the
//! block, as the LFOs do, and the next block starts from the top, ramped.
//!
//! **Bounded, allocation free.** The lanes arrive built, as one immutable
//! list ([`Envelopes`]) whose predecessor goes home down the retire
//! channel. Each lane has a [`Cursor`] that walks forward a point or two a
//! block, made with the track in a fixed array of [`MAX_LANES`]; a jump is
//! one binary search. The strip's lanes are found once, when the list
//! arrives, so the mix reads them by index; a lane and an LFO on the same
//! control are linked once, when either changes, never searched per step.
//! Each step does touch every lane of its kind — work the lanes themselves
//! ask for, bounded by [`MAX_LANES`].

use super::*;
use crate::envelope::{Cursor, Envelopes, Param, MAX_LANES};
use crate::modulation::{LfoSpec, Target, MAX_LFOS};

/// A track's automation on the audio thread.
pub(super) struct TrackEnvelopes {
    data: Option<Arc<Envelopes>>,
    cursors: [Cursor; MAX_LANES],
    /// The value each instrument or effect lane last set, so a lane that is
    /// not moving costs its control nothing; NaN until it has set one.
    written: [f32; MAX_LANES],
    /// What the player last set each lane's control to since the list
    /// arrived — NaN while untouched. A lane the front end takes away
    /// because the player turned its knob lets go to this, the turn's
    /// value, not to the setting the list carried from before the turn.
    touched_value: [f32; MAX_LANES],
    /// Where a block that goes round the loop, or jumps to a section on
    /// its bar line, lands: ticks at or after the region's end read from
    /// its start on, as the clips' window plays them — round and round, for
    /// a loop shorter than the block (`true`), once for a jump.
    region: Option<(i64, i64, bool)>,
    /// The mute lane has the track muted for the whole of this block, at
    /// both its ends: what the tracks in a group hear of its mute lane.
    muted_through: bool,
    /// The LFO place on each lane's control, when there is one.
    lfo_on: [Option<u8>; MAX_LANES],
    /// Whether each LFO place's control carries a lane.
    lane_on: [bool; MAX_LFOS],
    /// The strip's lanes, by index into the list.
    volume: Option<u8>,
    pan: Option<u8>,
    mute: Option<u8>,
    send: [Option<u8>; MAX_RETURNS],
    has_instrument: bool,
    has_effects: bool,
    /// The instrument was replaced since the list arrived: its lanes wait
    /// for the front end's next list, which names the controls of the
    /// instrument that is there now.
    instrument_waits: bool,
    /// Each lane's control as it is now: the list's, followed along the
    /// insert chain as effects go in, come out and move — the rule the
    /// LFOs follow ([`Target::after`]) — and `None` for a mute lane or one
    /// whose effect has gone.
    targets: [Option<Target>; MAX_LANES],
    /// This block's song ticks at its two ends — the same tick twice while
    /// the song is stopped — and whether the song is playing.
    start: f64,
    end: f64,
    playing: bool,
    /// Where the last block ended, to see a jump: the loop going round, the
    /// playhead moved.
    last_end: Option<f64>,
    /// Whether the strip carried a lane last block (`strip_was`, kept for
    /// this block: the block after the last one goes still ramps, back to
    /// the settings), and this one (`strip_last`, for the next).
    strip_was: bool,
    strip_last: bool,
    frozen: bool,
}

impl Default for TrackEnvelopes {
    fn default() -> Self {
        Self {
            data: None,
            cursors: [Cursor::default(); MAX_LANES],
            written: [f32::NAN; MAX_LANES],
            touched_value: [f32::NAN; MAX_LANES],
            region: None,
            muted_through: false,
            lfo_on: [None; MAX_LANES],
            lane_on: [false; MAX_LFOS],
            volume: None,
            pan: None,
            mute: None,
            send: [None; MAX_RETURNS],
            has_instrument: false,
            has_effects: false,
            instrument_waits: false,
            targets: [None; MAX_LANES],
            start: 0.0,
            end: 0.0,
            playing: false,
            last_end: None,
            strip_was: false,
            strip_last: false,
            frozen: false,
        }
    }
}

/// What the strip's lanes say at one point of a block.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct StripLanes {
    pub volume: Option<f32>,
    pub pan: Option<f32>,
    pub send: [Option<f32>; MAX_RETURNS],
    pub muted: bool,
}

impl TrackEnvelopes {
    /// The lanes, at most [`MAX_LANES`] of them.
    fn lanes(&self) -> &[crate::envelope::EngineLane] {
        self.data.as_deref().map_or(&[], |d| &d.lanes[..d.lanes.len().min(MAX_LANES)])
    }

    /// Put `data` in place of the list there, every cursor and record of
    /// what was set started afresh. Answers the list it replaced.
    fn set(&mut self, data: Option<Arc<Envelopes>>) -> Option<Arc<Envelopes>> {
        let old = std::mem::replace(&mut self.data, data);
        self.cursors = [Cursor::default(); MAX_LANES];
        self.written = [f32::NAN; MAX_LANES];
        self.touched_value = [f32::NAN; MAX_LANES];
        self.instrument_waits = false;
        self.targets = [None; MAX_LANES];
        self.volume = None;
        self.pan = None;
        self.mute = None;
        self.send = [None; MAX_RETURNS];
        self.has_instrument = false;
        self.has_effects = false;
        for index in 0..self.lanes().len() {
            let at = Some(index as u8);
            let param = self.lanes()[index].param;
            if let Param::Control(target) = param {
                self.targets[index] = Some(target);
            }
            match param {
                Param::Control(Target::Instrument(_)) => self.has_instrument = true,
                Param::Control(Target::Effect { .. }) => self.has_effects = true,
                Param::Control(Target::Volume) => self.volume = at,
                Param::Control(Target::Pan) => self.pan = at,
                Param::Control(Target::Send(slot)) => self.send[slot.index()] = at,
                Param::Mute => self.mute = at,
            }
        }
        old
    }

    /// Link each lane with the LFO on its control, if one is: after the
    /// list or an LFO changed. Eight places against the lanes, on the one
    /// callback that applies the change.
    fn relink(&mut self, lfos: &[Option<LfoSpec>; MAX_LFOS]) {
        self.lfo_on = [None; MAX_LANES];
        self.lane_on = [false; MAX_LFOS];
        for index in 0..self.lanes().len() {
            let Some(target) = self.targets[index] else { continue };
            if let Some(slot) = lfos.iter().position(|s| s.is_some_and(|s| s.lfo.target == target)) {
                self.lfo_on[index] = Some(slot as u8);
                self.lane_on[slot] = true;
            }
        }
    }

    /// Whether a lane is on the control of LFO place `slot`: that LFO then
    /// swings around the lane rather than around its own base.
    pub(super) fn carries_lfo(&self, slot: usize) -> bool {
        self.lane_on.get(slot).copied().unwrap_or(false)
    }

    /// The song tick `fraction` of the way through the block: past the
    /// loop's end — or a section jump's bar line — read from where the
    /// song lands, so a lane never plays its after-the-loop value.
    fn tick_at(&self, fraction: f64) -> f64 {
        let tick = self.start + (self.end - self.start) * fraction;
        match self.region {
            Some((to, at, looped)) if tick >= at as f64 => {
                let over = tick - at as f64;
                // A loop shorter than the block goes round more than once
                // in it: one remainder, not a walk round it.
                let len = (at - to) as f64;
                to as f64 + if looped && len > 0.0 { over % len } else { over }
            }
            _ => tick,
        }
    }

    /// Whether the mute lane mutes the whole block, end to end.
    pub(super) fn muted_through(&self) -> bool {
        self.muted_through
    }

    /// The mute lane's points, if the track has one.
    fn mute_lane_points(&self) -> Option<&[crate::envelope::Point]> {
        let lane = self.lanes().get(usize::from(self.mute?))?;
        Some(&lane.points)
    }

    /// How open a group's mute lane leaves its tracks' sends at frame `at`
    /// of `frames`: 0 where it mutes, 1 where it does not, read on the
    /// step grid so the sends ramp over a step exactly as the group's own
    /// sum does. `None` without a mute lane. A binary search a step, only
    /// on a group with a mute lane — bounded and allocation-free.
    pub(super) fn gate_at(&self, at: usize, frames: usize) -> Option<f32> {
        let points = self.mute_lane_points()?;
        let tick = self.tick_at(at as f64 / frames.max(1) as f64);
        let muted = crate::envelope::position_at(points, tick).is_some_and(crate::envelope::is_muted);
        Some(if muted { 0.0 } else { 1.0 })
    }

    /// Lane `index`'s value at `tick`.
    fn value(&mut self, index: usize, tick: f64) -> Option<f32> {
        let lane = self.data.as_deref()?.lanes.get(index)?;
        let position = self.cursors[index].position(&lane.points, tick)?;
        Some(lane.value(position))
    }

    /// Whether the instrument is played a step at a time this block for its
    /// lanes: the song is moving them.
    pub(super) fn steps_instrument(&self) -> bool {
        self.playing && self.instrument_lanes()
    }

    /// Whether the inserts are run a step at a time this block.
    pub(super) fn steps_effects(&self) -> bool {
        self.playing && self.effect_lanes()
    }

    fn instrument_lanes(&self) -> bool {
        self.has_instrument && !self.instrument_waits && !self.frozen
    }

    fn effect_lanes(&self) -> bool {
        self.has_effects && !self.frozen
    }

    /// Whether the strip has a lane, this block or the last.
    pub(super) fn ramps_strip(&self) -> bool {
        self.has_strip() || self.strip_was
    }

    fn has_strip(&self) -> bool {
        self.volume.is_some() || self.pan.is_some() || self.mute.is_some() || self.send.iter().any(Option::is_some)
    }

    /// Whether a lane moves the fader: a fader the player left at the
    /// bottom is then not a silent strip.
    pub(super) fn moves_volume(&self) -> bool {
        self.volume.is_some()
    }

    /// Whether a lane moves any send.
    pub(super) fn moves_sends(&self) -> bool {
        self.send.iter().any(Option::is_some)
    }

    /// Whether a lane mutes the track, in place of the player's mute.
    pub(super) fn has_mute_lane(&self) -> bool {
        self.mute.is_some()
    }

    /// The strip's lanes at frame `at` of `frames`.
    pub(super) fn strip_at(&mut self, at: usize, frames: usize) -> StripLanes {
        let mut out = StripLanes::default();
        if !self.has_strip() {
            return out;
        }
        let tick = self.tick_at(at as f64 / frames.max(1) as f64);
        let (volume, pan, mute, send) = (self.volume, self.pan, self.mute, self.send);
        out.volume = self.read(volume, tick);
        out.pan = self.read(pan, tick);
        out.muted = self.read(mute, tick).is_some_and(|m| m >= 0.5);
        for (slot, lane) in send.into_iter().enumerate() {
            out.send[slot] = self.read(lane, tick);
        }
        out
    }

    /// The value of the lane at `lane`, if there is one, at `tick`.
    fn read(&mut self, lane: Option<u8>, tick: f64) -> Option<f32> {
        self.value(usize::from(lane?), tick)
    }

    /// The player set `target` to `value`: its lane, if it has one, sets
    /// its control again next block rather than leaving the player's value
    /// there — a replay of a panel must not stop a lane — and the value is
    /// kept, for the lane to let go to when the front end takes it away
    /// because the player meant to override it. A scan of the lanes per
    /// command, never per block.
    fn touched(&mut self, target: Target, value: Option<f32>) {
        for index in 0..self.lanes().len() {
            if self.targets[index] == Some(target) {
                self.written[index] = f32::NAN;
                if let Some(value) = value {
                    self.touched_value[index] = value;
                }
            }
        }
    }

    /// Every lane behind `door` set where the song has it `fraction` of the
    /// way through the block — a control whose lane has not moved is left
    /// alone — and, at `when`, an LFO linked to a lane swinging its control
    /// around the lane's value.
    pub(super) fn set_lanes(
        &mut self,
        mut door: Door<'_>,
        lfos: &[Option<LfoSpec>; MAX_LFOS],
        fraction: f64,
        when: Option<crate::modulation::When>,
    ) {
        let open = match door {
            Door::Instrument(_) => self.instrument_lanes(),
            Door::Chain(_) => self.effect_lanes(),
        };
        if !open {
            return;
        }
        let tick = self.tick_at(fraction);
        for index in 0..self.lanes().len() {
            let Some(target) = self.targets[index] else { continue };
            if !door.opens(target) {
                continue;
            }
            let Some(value) = self.value(index, tick) else { continue };
            if value.to_bits() != self.written[index].to_bits() {
                self.written[index] = value;
                door.set(target, value);
            }
            let linked = self.lfo_on[index].and_then(|slot| lfos[usize::from(slot)]).filter(|s| !s.lfo.muted);
            if let Some((when, spec)) = when.zip(linked) {
                door.swing(target, spec.value_at(value, when));
            }
        }
    }
}

/// Where a lane's value goes in: the instrument, for its controls, or the
/// insert chain, for its effects'. Two doors rather than the track, so the
/// chain can be set from inside the inserts stage, which holds the chain
/// and not the track.
pub(super) enum Door<'a> {
    Instrument(&'a mut dyn Plugin),
    Chain(&'a mut FxChain),
}

impl Door<'_> {
    fn set(&mut self, target: Target, value: f32) {
        match (self, target) {
            (Self::Instrument(i), Target::Instrument(param)) => i.set_parameter(param, value),
            (Self::Chain(c), Target::Effect { slot, param }) => c.set_parameter(slot, param, value),
            _ => {}
        }
    }

    fn swing(&mut self, target: Target, value: f32) {
        match (self, target) {
            (Self::Instrument(i), Target::Instrument(param)) => i.modulate_parameter(param, value),
            (Self::Chain(c), Target::Effect { slot, param }) => c.modulate_parameter(slot, param, value),
            _ => {}
        }
    }

    /// Whether `target` is a control behind this door.
    fn opens(&self, target: Target) -> bool {
        match self {
            Self::Instrument(_) => target.is_instrument(),
            Self::Chain(_) => target.is_effect(),
        }
    }
}

impl AudioTrack {
    /// Put the track's lanes in place — or take them all away with `None` —
    /// and put a control a lane lets go of back at the player's setting.
    /// Answers the list replaced, for the retire channel.
    pub(super) fn set_envelopes(&mut self, data: Option<Arc<Envelopes>>) -> Option<Arc<Envelopes>> {
        let instrument_waits = self.env.instrument_waits;
        // Where each old lane's control is now: followed along the chain
        // since its list came.
        let was = self.env.targets;
        let touched = self.env.touched_value;
        let old = self.env.set(data);
        if let Some(old) = old.as_deref() {
            for (index, lane) in old.lanes.iter().take(MAX_LANES).enumerate() {
                let Some(target) = was[index] else { continue };
                let kept = self.env.targets.contains(&Some(target));
                // A lane waiting since its instrument went has nothing of
                // its own to put back: the control of that number now is
                // another instrument's.
                if kept || (instrument_waits && target.is_instrument()) {
                    continue;
                }
                // Turned since the list came: the turn is the setting now.
                let setting = if touched[index].is_nan() { lane.base } else { touched[index] };
                match target {
                    Target::Instrument(_) => {
                        if let Some(instrument) = self.instrument.as_deref_mut() {
                            Door::Instrument(instrument).set(target, setting);
                        }
                    }
                    Target::Effect { .. } => Door::Chain(&mut self.chain).set(target, setting),
                    // Read afresh every block from the strip's setting.
                    Target::Volume | Target::Pan | Target::Send(_) => {}
                }
            }
        }
        self.env.relink(self.lfos.slots());
        old
    }

    /// The LFOs changed: link them with the lanes again.
    pub(super) fn relink_envelopes(&mut self) {
        self.env.relink(self.lfos.slots());
    }

    /// The instrument was replaced: its lanes wait for the front end to say
    /// what is on the new one's controls.
    pub(super) fn forget_instrument_envelopes(&mut self) {
        self.env.instrument_waits = true;
    }

    /// The inserts changed order: each effect's lanes follow it, and one
    /// whose effect has gone goes quiet with it — the rule the LFOs follow,
    /// so the front end's next list finds them where it put them.
    pub(super) fn follow_chain_envelopes(&mut self, edit: crate::modulation::ChainEdit) {
        for target in &mut self.env.targets {
            *target = target.and_then(|t| t.after(edit));
        }
    }

    /// The player set `target` to `value`: a lane on it sets it again next
    /// block, and lets go to `value` if it is taken away. `None` for a
    /// write that is not the player's — an LFO letting go — which only has
    /// the lane set its control again.
    pub(super) fn touch_envelope(&mut self, target: Target, value: Option<f32>) {
        self.env.touched(target, value);
    }

    /// This block's lanes: where the song is, and the instrument's and the
    /// effects' controls set where the lanes have them at the block's
    /// start. While the song plays, the steps after it set them again as
    /// the block is played; stopped, this is all, and a control whose lane
    /// is not moving is not touched. Sets `jumped` when the strip has to
    /// ramp from where it was: its lanes came or went, or the song landed
    /// somewhere new under them.
    /// `region` is where a block that wraps the loop or jumps lands, as
    /// the clips' window has it, and whether it is the loop.
    pub(super) fn run_envelopes(
        &mut self,
        playing: bool,
        (start, end): (f64, f64),
        region: Option<(i64, i64, bool)>,
        jumped: &mut bool,
    ) {
        let env = &mut self.env;
        let has_strip = env.has_strip();
        env.strip_was = std::mem::replace(&mut env.strip_last, has_strip);
        env.playing = playing;
        env.start = start;
        env.end = if playing { end } else { start };
        env.region = region.filter(|_| playing);
        env.frozen = self.frozen.is_some();
        let landed = env.last_end.is_none_or(|last| (last - start).abs() > 1.0);
        env.last_end = Some(env.tick_at(1.0));
        env.muted_through = env.mute_lane_points().is_some_and(|points| {
            let (first, last) = (env.tick_at(0.0), env.tick_at(1.0));
            // Read without walking the cursor the strip reads on: a binary
            // search at each end and a look at the points between — those
            // of one block, a handful at most. A block that goes round the
            // loop is never taken as muted through: its gates ramp it.
            let muted = |tick: f64| crate::envelope::position_at(points, tick).is_some_and(crate::envelope::is_muted);
            let from = points.partition_point(|p| p.tick as f64 <= first);
            let to = points.partition_point(|p| p.tick as f64 <= last);
            last >= first && muted(first) && points[from..to.max(from)].iter().all(|p| crate::envelope::is_muted(p.position))
        });
        if env.has_strip() != env.strip_was || (landed && env.has_strip()) {
            *jumped = true;
        }
        if env.data.is_none() {
            return;
        }
        if let Some(instrument) = self.instrument.as_deref_mut() {
            env.set_lanes(Door::Instrument(instrument), self.lfos.slots(), 0.0, None);
        }
        env.set_lanes(Door::Chain(&mut self.chain), self.lfos.slots(), 0.0, None);
    }
}

