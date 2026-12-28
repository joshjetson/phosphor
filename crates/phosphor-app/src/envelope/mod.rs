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
pub mod rows;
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
#[derive(Debug, Clone, PartialEq)]
pub struct Lane {
    pub param: Param,
    pub points: Vec<Point>,
    pub made_on: Option<InstrumentType>,
    pub param_id: Option<u32>,
}

impl Lane {
    /// A lane with no points on `param`, made on `track` as it is now.
    #[must_use]
    pub fn on(track: &TrackState, param: Param) -> Self {
        let (made_on, param_id) = match param {
            Param::Control(target) => (crate::lfo::made_on(track, target), crate::lfo::plugin_param_id(track, target)),
            Param::Mute => (None, None),
        };
        Self { param, points: Vec::new(), made_on, param_id }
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

    /// The stamp of the lanes as they are.
    #[must_use]
    pub fn rev(&self) -> u64 {
        self.rev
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
    if let Some(at) = track.automation.find(param) {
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
}

impl Refusal {
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Switch => "a switch can't be drawn yet \u{00b7} pick a knob",
            Self::NotATrack => "automation lives on tracks for now",
            Self::Full => "64 lanes on one track is the most",
            Self::Eq => "no automation on the EQ yet",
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
    match lane.param {
        Param::Control(target) => {
            crate::lfo::resolve(track, target, lane.made_on, lane.param_id).map(Param::Control)
        }
        Param::Mute => Some(Param::Mute),
    }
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
        Param::Control(target) => crate::lfo::taper(track, target).map_err(|_| Refusal::Switch),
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

/// The lanes the engine plays for `track`: every lane with points whose
/// control is there and has travel, not `overridden`, and not on the
/// instrument while the track's slot is `lent` to another (a sampler's
/// source mode) — at most [`MAX_LANES`].
#[must_use]
pub fn engine_lanes(track: &TrackState, overridden: impl Fn(Param) -> bool, lent: bool) -> Vec<EngineLane> {
    (0..track.automation.len())
        .filter_map(|index| {
            let lane = track.automation.get(index)?;
            if lane.points.is_empty() {
                return None;
            }
            let param = resolved(track, index)?;
            if overridden(param) || (lent && matches!(param, Param::Control(Target::Instrument(_)))) {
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

/// The engine's command for `lanes` on `track`: the list whole, or none.
#[must_use]
pub fn command(track: &TrackState, lanes: Vec<EngineLane>) -> Option<MixerCommand> {
    let track_id = track.mixer_id?;
    let envelopes = (!lanes.is_empty()).then(|| Arc::new(Envelopes { lanes }));
    Some(MixerCommand::SetEnvelopes { track_id, envelopes })
}

/// The command a build sends: every lane `track` plays, nothing
/// overridden — what a fresh engine track, which holds none, needs. A
/// track with no automation sends nothing, so a song without lanes builds
/// exactly as it always did.
pub fn commands(track: &TrackState, out: &mut Vec<MixerCommand>) {
    let lanes = engine_lanes(track, |_| false, false);
    if !lanes.is_empty() {
        out.extend(command(track, lanes));
    }
}

#[cfg(test)]
mod tests;
