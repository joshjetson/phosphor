//! Automation lanes on a track's controls, as the song keeps them.
//!
//! A track carries lanes for any of its controls an LFO can be on — a knob
//! on its instrument's panel or on one of its effects, its fader, pan or a
//! send — and for its mute. Each lane is a list of breakpoints over the
//! song (see [`phosphor_core::envelope`]); what is here is everything that
//! knows about tracks: which control a lane is on now (an instrument
//! swapped, an effect moved, a plugin's panel reordered), the control's
//! travel, what the engine is sent, what a control is called, and the
//! edits a lane takes ([`edit`]).
//!
//! **The setting is the player's; the song's is the lane.** A lane never
//! writes into the panel's values, an effect's, the fader or the pan: those
//! stay what the player set, and are what is saved and put back when a lane
//! goes. While a lane has points, the engine plays the lane; a lane with
//! none is not automation. Turning an automated control overrides its lane
//! until it is re-enabled ([`follow`]), as Ableton does.
//!
//! The word on screen is "automation"; in code it is "envelope", because
//! the piano roll's controller lane already took the other name
//! (`state::automation`).

pub mod edit;
pub mod follow;
pub mod picker;
pub mod record;
pub mod rows;
pub mod sections;
pub mod session;
pub mod view;

use std::sync::Arc;

use phosphor_core::envelope::{EngineLane, Envelopes};
pub use phosphor_core::envelope::{is_muted, position_at, shaped, Param, Point, MAX_LANES};
use phosphor_core::mixer::MixerCommand;
use phosphor_core::modulation::{ChainEdit, Taper, Target};

use crate::state::{InstrumentType, TrackState};

/// One lane: the control it is on, its points, and what it was made on —
/// the instrument, for a lane on an instrument's control (another
/// instrument's control of the same number is another control, and the
/// lane waits, drawn red, until its own comes back), and a plugin's own id
/// for the control, which finds it wherever a plugin update put it. The
/// same rule an LFO's place keeps ([`crate::lfo::resolve`]).
///
/// Two more things ride with a lane, never saved and never part of what
/// makes two lanes the same: whether the player has overridden it, so the
/// override follows the lane wherever its control goes — an effect moved,
/// an instrument swapped and back — and is in every copy of the song an
/// export or a freeze renders; and the control's setting as the follow
/// last saw it, which a turn of the knob is told from.
#[derive(Debug, Clone)]
pub struct Lane {
    pub param: Param,
    pub points: Vec<Point>,
    pub made_on: Option<InstrumentType>,
    pub param_id: Option<u32>,
    /// The instrument word a newer build saved the lane's maker under,
    /// which this build does not know: the lane waits — no instrument this
    /// build plays is the one it was made on — and the word is saved back
    /// as it came.
    pub unknown_maker: Option<String>,
    /// The player turned the lane's control: it plays the turn, not the
    /// lane, until re-enabled.
    pub overridden: bool,
    /// The control's setting when the follow last looked.
    pub seen: Option<f32>,
}

impl PartialEq for Lane {
    fn eq(&self, other: &Self) -> bool {
        self.param == other.param
            && self.points == other.points
            && self.made_on == other.made_on
            && self.param_id == other.param_id
            && self.unknown_maker == other.unknown_maker
    }
}

impl Lane {
    /// A lane with no points on `param`, made on `track` as it is now.
    #[must_use]
    pub fn on(track: &TrackState, param: Param) -> Self {
        let (made_on, param_id) = match param {
            Param::Control(target) => (crate::lfo::made_on(track, target), crate::lfo::plugin_param_id(track, target)),
            Param::Mute => (None, None),
        };
        Self { param, points: Vec::new(), made_on, param_id, unknown_maker: None, overridden: false, seen: None }
    }

    /// Whether the engine plays this lane: it has points and the player
    /// has not overridden it.
    #[must_use]
    pub fn plays(&self) -> bool {
        !self.points.is_empty() && !self.overridden
    }
}

/// A track's lanes, and which one the tracks pane shows under it.
#[derive(Debug, Clone, Default)]
pub struct Lanes {
    list: Vec<Lane>,
    /// The lane shown under the track: an index into the list, kept in it.
    pub shown: usize,
    /// A stamp taken afresh at every change to the list, unique across the
    /// run — so the same stamp is always the same lanes, and the once-a-
    /// frame follow can tell an edit from no edit without comparing points
    /// (see [`follow`]). A copy keeps it, with the lanes it stamps.
    rev: u64,
    /// A stamp taken afresh each time the lanes are told to look at their
    /// controls afresh ([`Lanes::forget_seen`]): a sound recalled, an undo.
    /// The knob recorder ([`record`]) watches every control on the track,
    /// lane or none, and takes what it sees afresh when this changes, so a
    /// recall is never recorded as a turn.
    seen_stamp: u64,
}

/// Two sets of lanes are the same when their lanes are: which one is shown
/// is where the player is looking, and the stamp is bookkeeping.
impl PartialEq for Lanes {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
    }
}

/// A stamp no change has had before.
fn fresh_rev() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Lanes {
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&Lane> {
        self.list.get(index)
    }

    /// Lane `index`, to change: the lanes take a fresh stamp.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut Lane> {
        self.rev = fresh_rev();
        self.list.get_mut(index)
    }

    /// Lane `index`, for the follow to note what it saw of the lane's
    /// control and whether the player overrode it: neither is the lanes'
    /// drawing, so the stamp stays. The follow tells the engine an
    /// override by its own record of what it sent.
    pub fn watch_mut(&mut self, index: usize) -> Option<&mut Lane> {
        self.list.get_mut(index)
    }

    /// The stamp of the lanes as they are.
    #[must_use]
    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// Lane `index` plays again, and looks at its control afresh. Answers
    /// whether it was overridden.
    pub fn reenable(&mut self, index: usize) -> bool {
        let Some(lane) = self.list.get_mut(index) else { return false };
        lane.seen = None;
        std::mem::take(&mut lane.overridden)
    }

    /// Every lane plays again. Answers how many with points were
    /// overridden.
    pub fn reenable_all(&mut self) -> usize {
        let count = self.list.iter().filter(|l| l.overridden && !l.points.is_empty()).count();
        for lane in &mut self.list {
            lane.overridden = false;
            lane.seen = None;
        }
        count
    }

    /// Every lane looks at its control afresh: what changed since is not a
    /// turn — a preset recalled, the lanes put back by an undo.
    pub fn forget_seen(&mut self) {
        self.seen_stamp = fresh_rev();
        for lane in &mut self.list {
            lane.seen = None;
        }
    }

    /// The stamp of the last [`Lanes::forget_seen`].
    #[must_use]
    pub fn seen_stamp(&self) -> u64 {
        self.seen_stamp
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Lane> {
        self.list.iter()
    }

    /// Whether any lane has a point: whether the track is automated.
    #[must_use]
    pub fn any_points(&self) -> bool {
        self.list.iter().any(|lane| !lane.points.is_empty())
    }

    /// The lane on `param`, by its saved control. A control has one lane
    /// at most.
    #[must_use]
    pub fn find(&self, param: Param) -> Option<usize> {
        self.list.iter().position(|lane| lane.param == param)
    }

    /// Add `lane` at the end; `None` when the track holds [`MAX_LANES`].
    pub fn add(&mut self, lane: Lane) -> Option<usize> {
        if self.list.len() >= MAX_LANES {
            return None;
        }
        self.rev = fresh_rev();
        self.list.push(lane);
        Some(self.list.len() - 1)
    }

    pub fn remove(&mut self, index: usize) -> Option<Lane> {
        self.rev = fresh_rev();
        (index < self.list.len()).then(|| self.list.remove(index)).inspect(|_| {
            self.shown = self.shown.min(self.list.len().saturating_sub(1));
        })
    }

    /// The lane shown under the track, if it has any.
    #[must_use]
    pub fn shown_lane(&self) -> Option<&Lane> {
        self.list.get(self.shown)
    }

    /// The shown lane moved `step` along the list, round at the ends.
    pub fn cycle(&mut self, step: i32) {
        let n = self.list.len() as i32;
        if n > 0 {
            self.shown = (self.shown as i32 + step).rem_euclid(n) as usize;
        }
    }

    /// The track's inserts changed order: each lane on one follows its
    /// effect, and a lane whose effect went goes with it — the rule the
    /// engine applies to the same edit ([`Target::after`]).
    pub fn follow(&mut self, edit: ChainEdit) {
        self.rev = fresh_rev();
        self.list.retain_mut(|lane| match lane.param {
            Param::Control(target) => match target.after(edit) {
                Some(moved) => {
                    lane.param = Param::Control(moved);
                    true
                }
                None => false,
            },
            Param::Mute => true,
        });
        self.shown = self.shown.min(self.list.len().saturating_sub(1));
    }

    /// Only the lanes `keep` says yes to.
    pub fn retain(&mut self, keep: impl Fn(&Lane) -> bool) {
        self.rev = fresh_rev();
        self.list.retain(keep);
        self.shown = self.shown.min(self.list.len().saturating_sub(1));
    }
}

/// What a track with no lanes offers to draw: its fader, as Ableton's
/// chooser opens on the track's volume.
pub const FIRST_PARAM: Param = Param::Control(Target::Volume);

/// The control the lane under `track` draws: its shown lane's, or the
/// fader on a track with none yet.
#[must_use]
pub fn shown_param(track: &TrackState) -> Param {
    track.automation.shown_lane().map_or(FIRST_PARAM, |lane| lane.param)
}

/// The shown lane's place on `track`, made — on the fader — when the
/// track has none: what an edit of the lane under a track writes into.
/// `None` when the track holds no more.
pub fn shown_lane_made(track: &mut TrackState) -> Option<usize> {
    if track.automation.is_empty() {
        let lane = Lane::on(track, FIRST_PARAM);
        track.automation.add(lane)?;
        track.automation.shown = 0;
    }
    Some(track.automation.shown)
}

/// The lane on `param` shown under `track`: its own when it has one, or a
/// new one with no points — put in place of a shown lane that has none,
/// so browsing controls leaves no empty lanes behind. `Err` when the
/// control cannot take one.
///
/// # Errors
///
/// [`Refusal::Switch`] for a stepped control, [`Refusal::Full`] at
/// [`MAX_LANES`].
pub fn show_param(track: &mut TrackState, param: Param) -> Result<usize, Refusal> {
    taper(track, param)?;
    if let Some(at) = find_live(track, param) {
        track.automation.shown = at;
        return Ok(at);
    }
    let lane = Lane::on(track, param);
    let empty_shown = track.automation.shown_lane().is_some_and(|l| l.points.is_empty());
    if empty_shown {
        let at = track.automation.shown;
        if let Some(slot) = track.automation.get_mut(at) {
            *slot = lane;
        }
        return Ok(at);
    }
    let at = track.automation.add(lane).ok_or(Refusal::Full)?;
    track.automation.shown = at;
    Ok(at)
}

/// Why a control cannot take a lane, in the player's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A selector or a stepped control: a lane draws travel.
    Switch,
    /// A bus or the master: lanes are a track's for now.
    NotATrack,
    /// The track holds [`MAX_LANES`] lanes.
    Full,
    /// The channel EQ's knobs.
    Eq,
    /// A send on a hardware synth's track, whose sound never comes in.
    Hardware,
}

impl Refusal {
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Switch => "a switch can't be drawn yet \u{00b7} pick a knob",
            Self::NotATrack => "automation lives on tracks for now",
            Self::Full => "64 lanes on one track is the most",
            Self::Eq => "no automation on the EQ yet",
            Self::Hardware => crate::midi_out::NO_SENDS,
        }
    }
}

/// Whether `track` takes lanes: an instrument, an audio track or a group —
/// not a bus or the master, as for LFOs.
#[must_use]
pub fn takes_lanes(track: &TrackState) -> bool {
    crate::lfo::takes_lfos(track)
}

/// Where the lane at `index` is now: its control, found as an LFO's is;
/// `None` while that control is nowhere, and the lane waits.
#[must_use]
pub fn resolved(track: &TrackState, index: usize) -> Option<Param> {
    let lane = track.automation.get(index)?;
    if lane.unknown_maker.is_some() {
        return None;
    }
    match lane.param {
        Param::Control(target) => {
            crate::lfo::resolve(track, target, lane.made_on, lane.param_id).map(Param::Control)
        }
        Param::Mute => Some(Param::Mute),
    }
}

/// The lane on `track` that drives `param` now — found by where each lane
/// resolves to, not by the control it was saved on, so a lane waiting for
/// another instrument, or one a plugin update moved, never stands in for
/// the live control of the same number. The first, when two resolve to
/// one control (an instrument swapped back to the one a waiting lane was
/// made on): that one is the lane drawn and played.
#[must_use]
pub fn find_live(track: &TrackState, param: Param) -> Option<usize> {
    (0..track.automation.len()).find(|&i| resolved(track, i) == Some(param))
}

/// The travel of `param` on `track`: a knob's, as an LFO would swing it, or
/// mute's, off to on.
///
/// # Errors
///
/// [`Refusal::Switch`] for anything stepped, and for a control that is not
/// there.
pub fn taper(track: &TrackState, param: Param) -> Result<Taper, Refusal> {
    match param {
        Param::Control(target) => crate::lfo::taper(track, target).map_err(|why| match why {
            crate::lfo::Refusal::Hardware => Refusal::Hardware,
            _ => Refusal::Switch,
        }),
        Param::Mute => Ok(Taper::Linear { min: 0.0, max: 1.0 }),
    }
}

/// Where the player has `param` set: the value a lane lets go to.
#[must_use]
pub fn setting(track: &TrackState, param: Param) -> Option<f32> {
    match param {
        Param::Control(target) => crate::lfo::base(track, target),
        Param::Mute => Some(f32::from(u8::from(track.muted))),
    }
}

/// `param` on `track` set to `value`, on the screen and in the engine: the
/// follow's way of landing a turn where the lane had the control (a switch
/// it never moves: it goes where it was thrown), and the knob recorder's
/// way of putting a setting back.
pub fn set_setting(track: &mut TrackState, param: Param, value: f32, out: &mut Vec<MixerCommand>) {
    let Some(track_id) = track.mixer_id else { return };
    match param {
        Param::Control(Target::Volume) => {
            track.volume = value;
            // The engine reads the fader from the track's handle.
            track.sync_to_audio();
        }
        Param::Control(Target::Pan) => {
            track.pan = value.clamp(-1.0, 1.0);
            out.push(MixerCommand::SetPan { track_id, pan: track.pan });
        }
        Param::Control(Target::Send(slot)) => {
            let gain = track.set_send(slot, value);
            out.push(MixerCommand::SetSendLevel { track_id, send: slot, gain });
        }
        Param::Control(target) => {
            if let Some(setting) = crate::lfo::setting_mut(track, target) {
                *setting = value;
            }
            out.extend(crate::lfo::setting_command(track, target, value));
        }
        Param::Mute => {
            track.muted = is_muted(value);
            // The engine reads the switch from the track's handle.
            track.sync_to_audio();
        }
    }
}

/// The setting of `param` as a place on its travel, 0 to 1: where a lane
/// with no points draws its flat line.
#[must_use]
pub fn setting_position(track: &TrackState, param: Param) -> Option<f32> {
    let taper = taper(track, param).ok()?;
    Some(taper.position(setting(track, param)?))
}

/// The value of a place on `param`'s travel, in the control's own units.
#[must_use]
pub fn value_of(track: &TrackState, param: Param, position: f32) -> Option<f32> {
    match param {
        Param::Control(_) => Some(taper(track, param).ok()?.value(position)),
        Param::Mute => Some(f32::from(u8::from(is_muted(position)))),
    }
}

/// What the player calls `param` on `track`: `cutoff`, `rvb mix`, `pan`,
/// `mute`.
#[must_use]
pub fn name(track: &TrackState, param: Param) -> String {
    match param {
        Param::Control(target) => crate::lfo::name(track, target),
        Param::Mute => "mute".into(),
    }
}

/// The lanes the engine plays for `track`: every lane that [plays](Lane::plays)
/// whose control is there, has travel and is not another lane's first,
/// and not on the instrument while the track's slot is `lent` to another
/// (a sampler's source mode) — at most [`MAX_LANES`]. The one list for the
/// live engine, an export and a freeze, so each plays what is heard,
/// overrides included.
#[must_use]
pub fn engine_lanes(track: &TrackState, lent: bool) -> Vec<EngineLane> {
    (0..track.automation.len())
        .filter_map(|index| {
            let lane = track.automation.get(index)?;
            if !lane.plays() {
                return None;
            }
            let param = resolved(track, index)?;
            if find_live(track, param) != Some(index) || (lent && matches!(param, Param::Control(Target::Instrument(_)))) {
                return None;
            }
            Some(EngineLane {
                param,
                points: Arc::from(lane.points.as_slice()),
                taper: taper(track, param).ok()?,
                base: setting(track, param)?,
            })
        })
        .take(MAX_LANES)
        .collect()
}

/// The player's settings of every lane-carried control on an instrument or
/// an effect, by lane: kept across a read of a hosted plugin's state, which
/// holds wherever the lane last set the plugin, so the setting a lane lets
/// go to stays the player's — the LFOs' guard ([`crate::lfo::bases`]).
#[must_use]
pub fn bases(track: &TrackState) -> Vec<(usize, f32)> {
    (0..track.automation.len())
        .filter_map(|i| match resolved(track, i)? {
            Param::Control(target) if !target.is_strip() => Some((i, crate::lfo::base(track, target)?)),
            _ => None,
        })
        .collect()
}

/// Put back what [`bases`] kept, each on its lane's control wherever the
/// plugin's panel now has it.
pub fn put_bases(track: &mut TrackState, kept: &[(usize, f32)]) {
    for &(index, value) in kept {
        if let Some(Param::Control(target)) = resolved(track, index) {
            if let Some(setting) = crate::lfo::setting_mut(track, target) {
                *setting = value;
            }
        }
    }
}

/// The engine's command for `lanes` on `track`: the list whole, or none.
#[must_use]
pub fn command(track: &TrackState, lanes: Vec<EngineLane>) -> Option<MixerCommand> {
    let track_id = track.mixer_id?;
    let envelopes = (!lanes.is_empty()).then(|| Arc::new(Envelopes { lanes }));
    Some(MixerCommand::SetEnvelopes { track_id, envelopes })
}

/// The command a build sends: every lane `track` plays — what a fresh
/// engine track, which holds none, needs. A track with no automation sends
/// nothing, so a song without lanes builds exactly as it always did.
pub fn commands(track: &TrackState, out: &mut Vec<MixerCommand>) {
    let lanes = engine_lanes(track, false);
    if !lanes.is_empty() {
        out.extend(command(track, lanes));
    }
}

/// The value the engine plays `target` at on `track` at song tick `tick`,
/// `seconds` into the song (a free-running LFO counts in seconds):
/// the lane's, where a lane plays on it, else the player's setting — and
/// an LFO on it swinging around that, as the engine's stages stack (see
/// `phosphor_core::mixer::envelopes`). `None` for a control that is not
/// there. For a screen that shows what is heard, not what is set.
#[must_use]
pub fn played_at(track: &TrackState, target: Target, tick: i64, seconds: f64) -> Option<f32> {
    let param = Param::Control(target);
    let laned = find_live(track, param)
        .and_then(|i| track.automation.get(i))
        .filter(|lane| lane.plays())
        .and_then(|lane| value_of(track, param, lane.position_at(tick)?));
    let value = match laned {
        Some(value) => value,
        None => setting(track, param)?,
    };
    let swung = track.lfos.slot_of(target).filter(|&slot| crate::lfo::is_live(track, slot)).and_then(|slot| {
        let spec = crate::lfo::spec(track, slot)?;
        (!spec.lfo.muted).then(|| spec.value_at(value, phosphor_core::modulation::When::Song { tick: tick as f64, seconds }))
    });
    Some(swung.unwrap_or(value))
}

#[cfg(test)]
mod tests;
